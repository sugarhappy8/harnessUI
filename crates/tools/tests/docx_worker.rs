//! The Word (`.docx`) worker end to end: this test binary doubles as the worker (as the app
//! binary does), so extraction really runs in a separate process with its own memory cap and
//! exit codes (0 = text, 2 = unreadable, 3 = locked).

use std::io::{Cursor, Write};
use std::time::{Duration, Instant};

use zip::write::SimpleFileOptions;

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut cursor);
        let opts =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in entries {
            zw.start_file(*name, opts).expect("start");
            zw.write_all(data).expect("write");
        }
        zw.finish().expect("finish");
    }
    cursor.into_inner()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some(tools::docx::WORKER_FLAG) {
        tools::docx::worker_main(args.get(2).map(String::as_str).unwrap_or(""));
    }

    let rt = tokio::runtime::Runtime::new().expect("runtime");
    rt.block_on(async {
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = std::env::current_exe().expect("exe");

        // 1. Small real .docx extracts its text.
        let good = dir.path().join("hello.docx");
        let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>Notice period is thirty days.</w:t></w:r></w:p>
  </w:body>
</w:document>"#;
        std::fs::write(&good, make_zip(&[("word/document.xml", xml)])).expect("write");
        let text = tools::docx::extract_text(&exe, &good, Duration::from_secs(20))
            .await
            .expect("extract");
        assert!(
            text.contains("Notice period is thirty days."),
            "got {text:?}"
        );

        // 2. Encrypted package exits 3 -> DocxError::Locked.
        let locked = dir.path().join("locked.docx");
        std::fs::write(&locked, make_zip(&[("EncryptedPackage", b"encrypted")])).expect("write");
        let err = tools::docx::extract_text(&exe, &locked, Duration::from_secs(20))
            .await
            .expect_err("locked");
        assert_eq!(err, tools::docx::DocxError::Locked);

        // 3. Zip bomb (highly compressed XML) ends as Unreadable well inside timeout.
        let bomb = dir.path().join("bomb.docx");
        let mut huge = Vec::from(&b"<w:document><w:body><w:p><w:r><w:t>"[..]);
        huge.extend(std::iter::repeat_n(b'X', 4 * 1024 * 1024));
        huge.extend_from_slice(b"</w:t></w:r></w:p></w:body></w:document>");
        std::fs::write(&bomb, make_zip(&[("word/document.xml", &huge)])).expect("write");
        let started = Instant::now();
        let err = tools::docx::extract_text(&exe, &bomb, Duration::from_secs(20))
            .await
            .expect_err("bomb");
        assert_eq!(err, tools::docx::DocxError::Unreadable);
        assert!(started.elapsed() < Duration::from_secs(10));

        // 4. Document type declaration gives Unreadable.
        let dtd = dir.path().join("dtd.docx");
        let dtd_xml = br#"<?xml version="1.0"?>
<!DOCTYPE foo [<!ENTITY xxe SYSTEM "file:///etc/passwd">]>
<w:document><w:body><w:p><w:r><w:t>&xxe;</w:t></w:r></w:p></w:body></w:document>"#;
        std::fs::write(&dtd, make_zip(&[("word/document.xml", dtd_xml)])).expect("write");
        let err = tools::docx::extract_text(&exe, &dtd, Duration::from_secs(20))
            .await
            .expect_err("dtd");
        assert_eq!(err, tools::docx::DocxError::Unreadable);

        println!("docx worker: ok");
    });
}
