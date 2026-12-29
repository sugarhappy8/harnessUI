//! The PDF worker end to end: this test binary doubles as the worker (as the app binary
//! does), so extraction really runs in a separate process.

use std::time::Duration;

/// A minimal one-page PDF with a line of text, xref offsets computed.
fn tiny_pdf(text: &str) -> Vec<u8> {
    pdf_of(&[&line(text)])
}

/// What draws a line of text.
fn line(text: &str) -> String {
    format!("BT /F1 18 Tf 72 720 Td ({text}) Tj ET")
}

/// A PDF with one page for each of the content `streams`.
fn pdf_of(streams: &[&str]) -> Vec<u8> {
    let kids: String = (0..streams.len())
        .map(|i| format!("{} 0 R ", 4 + 2 * i))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", streams.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    for (i, stream) in streams.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>",
            5 + 2 * i
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}\nendstream",
            stream.len()
        ));
    }
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some(tools::pdf::WORKER_FLAG) {
        let path = args.get(2).map(String::as_str).unwrap_or("");
        if args.get(3).map(String::as_str) == Some(tools::pdf::PAGES_MODE) {
            tools::pdf::worker_pages_main(path);
        }
        tools::pdf::worker_main(path);
    }
    let rt = tokio::runtime::Runtime::new().expect("runtime");
    rt.block_on(async {
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = std::env::current_exe().expect("exe");

        let good = dir.path().join("hello.pdf");
        std::fs::write(&good, tiny_pdf("Hello PDF world")).expect("write");
        let text = tools::pdf::extract_text(&exe, &good, Duration::from_secs(20))
            .await
            .expect("extract");
        assert!(text.contains("Hello PDF world"), "got {text:?}");

        let pages = tools::pdf::extract_pages(&exe, &good, Duration::from_secs(20))
            .await
            .expect("extract pages");
        assert_eq!(pages.pages.len(), 1);
        assert!(pages.pages[0].contains("Hello PDF world"), "got {pages:?}");

        // A page the parser gives up on makes the whole file unreadable: the pages before it
        // must not pass for all of it.
        for damaged in ["BT /F1 Tf ET", "BT /None 18 Tf (x) Tj ET", "BT 5 Tj ET"] {
            let partly = dir.path().join("partly.pdf");
            let streams = [&line("First page"), damaged, &line("Third page")];
            std::fs::write(&partly, pdf_of(&streams)).expect("write");
            let err = tools::pdf::extract_pages(&exe, &partly, Duration::from_secs(20))
                .await
                .expect_err(damaged);
            assert!(matches!(err, tools::pdf::PdfError::Unreadable), "{err:?}");
        }
        let whole = dir.path().join("whole.pdf");
        let streams = [&line("First page"), "", &line("Third page")];
        std::fs::write(&whole, pdf_of(&streams)).expect("write");
        let pages = tools::pdf::extract_pages(&exe, &whole, Duration::from_secs(20))
            .await
            .expect("extract pages");
        assert_eq!(pages.pages.len(), 3, "got {pages:?}");
        assert!(pages.pages[2].contains("Third page"), "got {pages:?}");

        let bad = dir.path().join("bad.pdf");
        std::fs::write(&bad, b"%PDF-1.4\nnot really a pdf").expect("write");
        let err = tools::pdf::extract_text(&exe, &bad, Duration::from_secs(20))
            .await
            .expect_err("bad pdf");
        assert!(matches!(err, tools::pdf::PdfError::Unreadable), "{err:?}");
        println!("pdf worker: ok");
    });
}
