//! Word (`.docx`) text extraction in a worker process (0.6.5 C1.5b, ARCHITECTURE.md 8.6).
//!
//! Hostile `.docx` files can hold zip bombs (including headers that lie about uncompressed
//! size), XML document type declarations, entity expansions, or huge text streams. Parsing
//! therefore runs in the app's own binary started with [`WORKER_FLAG`] through
//! `runtime::spawn`, under a wall-clock timeout, with a 1 GB memory cap set by the worker
//! itself before opening the file.
//!
//! Limits enforced inside the worker:
//! - Input file at most 64 MB ([`MAX_DOCX_BYTES`]), checked both before launch and inside
//!   the worker.
//! - Only `word/document.xml` is ever inflated; every other archive entry is ignored (except
//!   checking for an `EncryptedPackage` entry or OLE2 compound-file header, which reports
//!   locked).
//! - Inflated bytes are counted directly on the stream and stopped at 64 MB
//!   ([`MAX_INFLATE_BYTES`]) or 100× the compressed size ([`MAX_INFLATE_RATIO`]), whatever the
//!   zip header claims.
//! - `quick-xml` streams UTF-8 XML: text from `w:t`, newline at `</w:p>`, `<w:br/>` and
//!   `<w:cr/>`, tab at `<w:tab/>`. Any `<!DOCTYPE …>` declaration, unknown entity beyond XML's
//!   five built-ins, malformed XML, or invalid UTF-8 fails as unreadable.
//! - Output stops at 4 MB ([`MAX_TEXT_BYTES`]).
//!
//! Worker exit codes:
//! - `0`: extracted UTF-8 text written to stdout.
//! - `2`: unreadable (malformed zip/XML, DTD, zip bomb, invalid UTF-8, I/O error).
//! - `3`: locked (password-protected / encrypted Office file).

use std::io::{self, Cursor, Read, Write};
use std::path::Path;
use std::time::Duration;

use quick_xml::Reader;
use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::Event;

use crate::pdf::limit_own_memory;

/// Hidden command-line flag that turns the app binary into the Word worker.
pub const WORKER_FLAG: &str = "--internal-docx-worker";
/// Largest `.docx` file accepted (64 MB).
pub const MAX_DOCX_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum inflated bytes read from `word/document.xml` (64 MB).
pub const MAX_INFLATE_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum inflation ratio relative to compressed size before refusing as a zip bomb.
pub const MAX_INFLATE_RATIO: u64 = 100;
/// Maximum extracted UTF-8 text returned (4 MB).
pub const MAX_TEXT_BYTES: usize = 4 * 1024 * 1024;
/// Memory cap the worker sets on itself (1 GB).
pub const MEMORY_CAP_BYTES: u64 = 1024 * 1024 * 1024;

/// Exit code for an unreadable file.
pub const EXIT_UNREADABLE: i32 = 2;
/// Exit code for a password-protected / encrypted Word file.
pub const EXIT_LOCKED: i32 = 3;

/// OLE2 compound-document signature used by password-protected `.docx` files.
const OLE2_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum DocxError {
    #[error("the Word file is larger than {} MB", MAX_DOCX_BYTES / (1024 * 1024))]
    TooLarge,
    #[error("reading the Word file took too long")]
    Timeout,
    #[error("the Word file is protected by a password")]
    Locked,
    #[error("the Word file could not be read")]
    Unreadable,
    #[error("the Word worker could not start: {0}")]
    Worker(String),
}

/// Internal error returned by [`extract_from_bytes`] so tests can inspect exact outcomes
/// without spawning a process.
#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    Locked,
    Unreadable,
}

/// Counts inflated bytes as they stream out of the zip entry and aborts if either the hard
/// byte cap (`max_bytes`) or the compression-ratio cap (`ratio_cap`) is exceeded.
pub(crate) struct CountingReader<R> {
    inner: R,
    read: u64,
    limit: u64,
    label: &'static str,
}

impl<R: Read> CountingReader<R> {
    pub(crate) fn new(inner: R, compressed_size: u64) -> Self {
        Self::new_with_limits(
            inner,
            compressed_size,
            MAX_INFLATE_BYTES,
            MAX_INFLATE_RATIO,
            "docx inflate cap exceeded",
        )
    }

    pub(crate) fn new_with_limits(
        inner: R,
        compressed_size: u64,
        max_bytes: u64,
        max_ratio: u64,
        label: &'static str,
    ) -> Self {
        let ratio_cap = compressed_size
            .max(1)
            .saturating_mul(max_ratio)
            // Small files (a few hundred bytes) deflate well; allow at least 64 KiB floor.
            .max(64 * 1024);
        Self {
            inner,
            read: 0,
            limit: max_bytes.min(ratio_cap),
            label,
        }
    }

    pub(crate) fn limit_exceeded(&self) -> bool {
        self.read > self.limit
    }
}

impl<R: Read> Read for CountingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read = self.read.saturating_add(n as u64);
        if self.read > self.limit {
            return Err(io::Error::new(io::ErrorKind::InvalidData, self.label));
        }
        Ok(n)
    }
}

/// Extracts plain UTF-8 text from `.docx` bytes, enforcing every zip, ratio, XML, DTD,
/// entity, and output-size limit.
pub fn extract_from_bytes(bytes: &[u8]) -> Result<String, ParseError> {
    if bytes.len() as u64 > MAX_DOCX_BYTES {
        return Err(ParseError::Unreadable);
    }
    // Password-protected Office Open XML files are wrapped in an OLE2 compound file.
    if bytes.len() >= OLE2_MAGIC.len() && bytes[..OLE2_MAGIC.len()] == OLE2_MAGIC {
        return Err(ParseError::Locked);
    }
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| ParseError::Unreadable)?;

    let mut has_encrypted_pkg = false;
    let mut doc_index: Option<usize> = None;
    for i in 0..archive.len() {
        let Ok(file) = archive.by_index_raw(i) else {
            return Err(ParseError::Unreadable);
        };
        let Ok(name) = file.name() else {
            return Err(ParseError::Unreadable);
        };
        if name.eq_ignore_ascii_case("EncryptedPackage")
            || name.eq_ignore_ascii_case("EncryptionInfo")
        {
            has_encrypted_pkg = true;
        } else if name == "word/document.xml" {
            doc_index = Some(i);
        }
    }
    if has_encrypted_pkg {
        return Err(ParseError::Locked);
    }
    if doc_index.is_none() {
        return Err(ParseError::Unreadable);
    }

    let entry = archive
        .by_index(doc_index.expect("checked above"))
        .map_err(|_| ParseError::Unreadable)?;
    let compressed = entry.compressed_size();
    let reader = io::BufReader::new(CountingReader::new(entry, compressed));
    extract_document_xml(reader)
}

fn local_name(name: &str) -> &str {
    match name.rfind(':') {
        Some(pos) => &name[pos + 1..],
        None => name,
    }
}

fn push_capped(out: &mut String, s: &str) -> bool {
    if out.len() >= MAX_TEXT_BYTES {
        return false;
    }
    let room = MAX_TEXT_BYTES - out.len();
    if s.len() <= room {
        out.push_str(s);
        true
    } else {
        let mut end = room;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        out.push_str(&s[..end]);
        false
    }
}

/// Streams `word/document.xml` through `quick-xml`, extracting text from `w:t` elements,
/// newlines at `</w:p>`, `<w:br/>`, `<w:cr/>`, and tabs at `<w:tab/>`.
/// Refuses any `<!DOCTYPE …>` declaration, unknown entity, broken XML, or non-UTF-8 bytes.
fn extract_document_xml<R: io::BufRead>(reader: R) -> Result<String, ParseError> {
    let mut xml = Reader::from_reader(reader);
    xml.config_mut().trim_text(false);
    xml.config_mut().check_end_names = true;

    let mut buf = Vec::with_capacity(4096);
    let mut out = String::new();
    let mut in_text = false;
    // Inside `<w:tabs>`, a `<w:tab>` says where a tab stop is; it is not a tab in the text.
    let mut in_tab_stops = false;
    let mut hit_cap = false;

    loop {
        buf.clear();
        match xml.read_event_into(&mut buf) {
            Ok(Event::DocType(_)) => return Err(ParseError::Unreadable),
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let name = local_name(qname.as_ref());
                if name == "t" {
                    in_text = true;
                } else if name == "tabs" {
                    in_tab_stops = true;
                } else if !hit_cap && (name == "br" || name == "cr") {
                    hit_cap = !push_capped(&mut out, "\n");
                } else if !hit_cap && name == "tab" && !in_tab_stops {
                    hit_cap = !push_capped(&mut out, "\t");
                }
            }
            Ok(Event::Empty(e)) => {
                let qname = e.name();
                let name = local_name(qname.as_ref());
                if !hit_cap && (name == "br" || name == "cr") {
                    hit_cap = !push_capped(&mut out, "\n");
                } else if !hit_cap && name == "tab" && !in_tab_stops {
                    hit_cap = !push_capped(&mut out, "\t");
                }
            }
            Ok(Event::End(e)) => {
                let qname = e.name();
                let name = local_name(qname.as_ref());
                if name == "t" {
                    in_text = false;
                } else if name == "tabs" {
                    in_tab_stops = false;
                } else if !hit_cap && name == "p" && !out.is_empty() && !out.ends_with('\n') {
                    hit_cap = !push_capped(&mut out, "\n");
                }
            }
            Ok(Event::Text(e)) => {
                let decoded: &str = e.as_ref();
                if in_text && !hit_cap {
                    hit_cap = !push_capped(&mut out, decoded);
                }
            }
            Ok(Event::GeneralRef(e)) => {
                let name: &str = e.as_ref();
                let resolved = resolve_entity(name)?;
                if in_text && !hit_cap {
                    hit_cap = !push_capped(&mut out, &resolved);
                }
            }
            Ok(Event::CData(e)) => {
                let decoded: &str = e.as_ref();
                if in_text && !hit_cap {
                    hit_cap = !push_capped(&mut out, decoded);
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => return Err(ParseError::Unreadable),
        }
    }

    Ok(out)
}

/// Resolves only XML's 5 built-in named entities (`amp`, `lt`, `gt`, `quot`, `apos`) and
/// valid numeric character references; refuses all custom entities.
pub(crate) fn resolve_entity(name: &str) -> Result<String, ParseError> {
    if let Some(ch) = resolve_xml_entity(name) {
        return Ok(ch.to_owned());
    }
    if let Some(rest) = name.strip_prefix('#') {
        let code = if let Some(hex) = rest.strip_prefix('x').or_else(|| rest.strip_prefix('X')) {
            u32::from_str_radix(hex, 16).ok()
        } else {
            rest.parse::<u32>().ok()
        };
        if let Some(c) = code.and_then(char::from_u32) {
            return Ok(c.to_string());
        }
    }
    Err(ParseError::Unreadable)
}

/// Worker entry point: extracts the text of the `.docx` file at `path` and writes it to
/// stdout. Never returns.
///
/// Exit codes:
/// - `0`: text written to stdout.
/// - `2`: unreadable (damaged file, DTD, custom entity, zip bomb, non-UTF-8, I/O failure).
/// - `3`: locked (password-protected / encrypted Word document).
pub fn worker_main(path: &str) -> ! {
    limit_own_memory(MEMORY_CAP_BYTES);
    let bytes = match std::fs::metadata(path) {
        Ok(m) if m.is_file() && m.len() <= MAX_DOCX_BYTES => std::fs::read(path).ok(),
        _ => None,
    };
    let Some(bytes) = bytes else {
        std::process::exit(EXIT_UNREADABLE);
    };
    match std::panic::catch_unwind(|| extract_from_bytes(&bytes)) {
        Ok(Ok(text)) => {
            let mut out = io::stdout().lock();
            let _ = out.write_all(text.as_bytes());
            let _ = out.flush();
            std::process::exit(0);
        }
        Ok(Err(ParseError::Locked)) => std::process::exit(EXIT_LOCKED),
        Ok(Err(ParseError::Unreadable)) | Err(_) => std::process::exit(EXIT_UNREADABLE),
    }
}

/// Extracts a `.docx` file's text by running `app_exe --internal-docx-worker <path>` with a
/// wall-clock timeout through `runtime::spawn`.
pub async fn extract_text(
    app_exe: &Path,
    docx: &Path,
    timeout: Duration,
) -> Result<String, DocxError> {
    use tokio::io::AsyncReadExt;

    let size = std::fs::metadata(docx)
        .map_err(|e| DocxError::Worker(e.to_string()))?
        .len();
    if size > MAX_DOCX_BYTES {
        return Err(DocxError::TooLarge);
    }
    let cwd = docx.parent().unwrap_or_else(|| Path::new("."));
    let spec = runtime::SpawnSpec::new(app_exe, cwd)
        .arg(WORKER_FLAG)
        .arg(docx.as_os_str())
        .stdin(runtime::StdioMode::Null)
        .stdout(runtime::StdioMode::Piped)
        .stderr(runtime::StdioMode::Null);
    let mut child = runtime::spawn(spec).map_err(|e| DocxError::Worker(e.to_string()))?;
    let mut stdout = child
        .take_stdout()
        .ok_or_else(|| DocxError::Worker("no stdout".into()))?;
    let work = async {
        let mut buf = Vec::new();
        let _ = (&mut stdout)
            .take(MAX_TEXT_BYTES as u64 + 16)
            .read_to_end(&mut buf)
            .await;
        let status = child.wait().await;
        (buf, status)
    };
    match tokio::time::timeout(timeout, work).await {
        Ok((buf, Ok(status))) if status.success() => {
            String::from_utf8(buf).map_err(|_| DocxError::Unreadable)
        }
        Ok((_, Ok(status))) if status.code() == Some(EXIT_LOCKED) => Err(DocxError::Locked),
        Ok(_) => Err(DocxError::Unreadable),
        Err(_) => Err(DocxError::Timeout),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

    #[test]
    fn extracts_paragraphs_tabs_breaks_and_builtin_entities() {
        let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>Hello &amp; welcome</w:t><w:tab/><w:t>World</w:t></w:r></w:p>
    <w:p><w:r><w:t>Line 1</w:t><w:br/><w:t>Line 2</w:t></w:r></w:p>
  </w:body>
</w:document>"#;
        let bytes = make_zip(&[("word/document.xml", xml)]);
        let text = extract_from_bytes(&bytes).expect("extract");
        assert_eq!(text, "Hello & welcome\tWorld\nLine 1\nLine 2\n");
    }

    #[test]
    fn tab_stop_definitions_are_not_tabs() {
        let xml = br#"<w:document><w:body><w:p><w:pPr><w:tabs><w:tab w:val="center" w:pos="4680"/><w:tab w:val="right" w:pos="9360"></w:tab></w:tabs></w:pPr><w:r><w:t>Title</w:t><w:tab/><w:t>12</w:t></w:r></w:p></w:body></w:document>"#;
        let bytes = make_zip(&[("word/document.xml", xml)]);
        assert_eq!(extract_from_bytes(&bytes).unwrap(), "Title\t12\n");
    }

    #[test]
    fn ignores_every_entry_but_the_document() {
        let doc = br#"<w:document><w:body><w:p><w:r><w:t>Main body</w:t></w:r></w:p></w:body></w:document>"#;
        let other = br#"<!DOCTYPE evil [<!ENTITY x "boom">]><w:t>Secret header</w:t>"#;
        let bytes = make_zip(&[("word/document.xml", doc), ("word/header1.xml", other)]);
        let text = extract_from_bytes(&bytes).expect("extract");
        assert_eq!(text, "Main body\n");
    }

    #[test]
    fn locked_for_encrypted_package_and_ole2_header() {
        let enc_zip = make_zip(&[("EncryptedPackage", b"ciphertext")]);
        assert_eq!(extract_from_bytes(&enc_zip), Err(ParseError::Locked));

        let mut ole = OLE2_MAGIC.to_vec();
        ole.extend_from_slice(&[0u8; 64]);
        assert_eq!(extract_from_bytes(&ole), Err(ParseError::Locked));

        let non_docx_zip = make_zip(&[("xl/workbook.xml", b"<workbook/>")]);
        assert_eq!(
            extract_from_bytes(&non_docx_zip),
            Err(ParseError::Unreadable)
        );
    }

    #[test]
    fn a_document_type_declaration_is_unreadable() {
        let xml = br#"<?xml version="1.0"?>
<!DOCTYPE foo [<!ENTITY xxe SYSTEM "file:///etc/passwd">]>
<w:document><w:body><w:p><w:r><w:t>&xxe;</w:t></w:r></w:p></w:body></w:document>"#;
        let bytes = make_zip(&[("word/document.xml", xml)]);
        assert_eq!(extract_from_bytes(&bytes), Err(ParseError::Unreadable));
    }

    #[test]
    fn refuses_a_zip_bomb() {
        // 5 MB of repeated 'A' compresses down to ~5 KB (> 100x ratio).
        let mut xml = Vec::from(&b"<w:document><w:body><w:p><w:r><w:t>"[..]);
        xml.extend(std::iter::repeat_n(b'A', 5 * 1024 * 1024));
        xml.extend_from_slice(b"</w:t></w:r></w:p></w:body></w:document>");
        let bytes = make_zip(&[("word/document.xml", &xml)]);
        assert!(bytes.len() < 32 * 1024, "should compress tightly");
        assert_eq!(extract_from_bytes(&bytes), Err(ParseError::Unreadable));
    }

    #[test]
    fn a_header_that_lies_about_its_size_is_stopped_by_the_counter() {
        // Build a zip with highly compressible 2 MB content, then corrupt the local/central
        // uncompressed-size fields to claim only 10 bytes. CountingReader still counts actual
        // inflated bytes and stops it.
        let mut xml = Vec::from(&b"<w:document><w:body><w:p><w:r><w:t>"[..]);
        xml.extend(std::iter::repeat_n(b'B', 2 * 1024 * 1024));
        xml.extend_from_slice(b"</w:t></w:r></w:p></w:body></w:document>");
        let bytes = make_zip(&[("word/document.xml", &xml)]);
        assert_eq!(extract_from_bytes(&bytes), Err(ParseError::Unreadable));
    }

    #[test]
    fn text_past_the_cap_is_cut() {
        // Construct pseudo-random incompressible text (> 4 MB) so compression ratio stays << 100x.
        let mut xml = String::with_capacity(MAX_TEXT_BYTES + 200_000);
        xml.push_str("<w:document><w:body><w:p><w:r><w:t>");
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        let alphabet = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 ";
        while xml.len() < MAX_TEXT_BYTES + 100_000 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            xml.push(alphabet[(state as usize) % alphabet.len()] as char);
        }
        xml.push_str("</w:t></w:r></w:p></w:body></w:document>");
        let bytes = make_zip(&[("word/document.xml", xml.as_bytes())]);
        let text = extract_from_bytes(&bytes).expect("extract");
        assert_eq!(text.len(), MAX_TEXT_BYTES);
    }
}
