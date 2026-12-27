//! The output of a running command, read piece by piece: no character is cut in two, and
//! what Windows PowerShell writes to its error stream as CLIXML becomes the text in it.

/// The line that starts the CLIXML in PowerShell's error stream.
const MARK: &[u8] = b"#< CLIXML";
const OPEN: &[u8] = b"<Objs ";
const CLOSE: &[u8] = b"</Objs>";
const RECORD: &[u8] = b"<S S=\"";
const RECORD_END: &[u8] = b"</S>";
/// Bytes of one unfinished record kept at most.
const MAX_RECORD: usize = 1024 * 1024;

/// One output stream of a command.
#[derive(Debug, Default)]
pub(super) struct Stream {
    /// PowerShell's error stream.
    clixml: Option<Clixml>,
    /// The start of a character whose other bytes have not come yet.
    carry: Vec<u8>,
}

impl Stream {
    pub(super) fn new(powershell_errors: bool) -> Self {
        Self {
            clixml: powershell_errors.then(Clixml::default),
            carry: Vec::new(),
        }
    }

    /// The text that is complete once `bytes` have come.
    pub(super) fn push(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut text = std::mem::take(&mut self.carry);
        match &mut self.clixml {
            Some(xml) => text.extend(xml.push(bytes)),
            None => text.extend_from_slice(bytes),
        }
        self.carry = text.split_off(whole_characters(&text));
        text
    }

    /// What was held back, at the end of the stream.
    pub(super) fn finish(&mut self) -> Vec<u8> {
        let mut text = std::mem::take(&mut self.carry);
        if let Some(xml) = &mut self.clixml {
            text.extend(xml.finish());
        }
        text
    }
}

/// Length of `text` without a last character that is not complete.
fn whole_characters(text: &[u8]) -> usize {
    let n = text.len();
    for back in 1..=n.min(3) {
        let needed = match text[n - back] {
            0x80..=0xBF => continue,
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            _ => 1,
        };
        return if needed > back { n - back } else { n };
    }
    n
}

/// Windows PowerShell started with `-EncodedCommand` writes its error, warning and progress
/// streams to stderr as CLIXML (`#< CLIXML` and `<Objs …>` blocks) when stderr is not a
/// console. Left as it is, that buries a command's real output and error messages under XML
/// (seen by the owner in 0.0.4: commands looked as if they did not run). This keeps the text
/// of the error, warning, verbose, debug and information records and drops the rest
/// (progress). Text before the first `#< CLIXML` is never touched.
#[derive(Debug, Default)]
struct Clixml {
    pending: Vec<u8>,
    marked: bool,
    in_block: bool,
    /// The line break after `#< CLIXML` goes with it.
    skip_break: bool,
}

impl Clixml {
    fn push(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.pending.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            if self.skip_break {
                match self.pending.as_slice() {
                    [] | [b'\r'] => return out,
                    [b'\r', b'\n', ..] => self.take(2),
                    [b'\n', ..] => self.take(1),
                    _ => Vec::new(),
                };
                self.skip_break = false;
            }
            if self.in_block {
                let close = position(&self.pending, CLOSE);
                match position(&self.pending, RECORD) {
                    Some(start) if close.is_none_or(|close| start < close) => {
                        self.take(start);
                        match position(&self.pending, RECORD_END) {
                            Some(end) => {
                                let record = self.take(end + RECORD_END.len());
                                out.extend(records(&record));
                            }
                            None if self.pending.len() > MAX_RECORD => {
                                let record = self.take(MAX_RECORD);
                                out.extend(records(&record));
                            }
                            None => return out,
                        }
                    }
                    _ => match close {
                        Some(close) => {
                            self.take(close + CLOSE.len());
                            self.in_block = false;
                        }
                        None => {
                            let held = held_back(&self.pending, &[RECORD, CLOSE]);
                            self.take(self.pending.len() - held);
                            return out;
                        }
                    },
                }
                continue;
            }
            let mark = position(&self.pending, MARK);
            let open = position(&self.pending, OPEN).filter(|_| self.marked);
            match (mark, open) {
                (Some(mark), open) if open.is_none_or(|open| mark < open) => {
                    out.extend(self.take(mark));
                    self.take(MARK.len());
                    self.marked = true;
                    self.skip_break = true;
                }
                (_, Some(open)) => {
                    out.extend(self.take(open));
                    self.in_block = true;
                }
                _ => {
                    let marks: &[&[u8]] = if self.marked { &[MARK, OPEN] } else { &[MARK] };
                    let held = held_back(&self.pending, marks);
                    out.extend(self.take(self.pending.len() - held));
                    return out;
                }
            }
        }
    }

    /// The rest of a stream that may have ended inside a block.
    fn finish(&mut self) -> Vec<u8> {
        let rest = std::mem::take(&mut self.pending);
        if self.in_block { records(&rest) } else { rest }
    }

    fn take(&mut self, n: usize) -> Vec<u8> {
        self.pending.drain(..n).collect()
    }
}

fn position(text: &[u8], what: &[u8]) -> Option<usize> {
    text.windows(what.len()).position(|w| w == what)
}

/// How many of the last bytes could be the start of one of `marks`.
fn held_back(text: &[u8], marks: &[&[u8]]) -> usize {
    marks
        .iter()
        .flat_map(|mark| (1..mark.len()).filter(|&n| text.ends_with(&mark[..n])))
        .max()
        .unwrap_or(0)
}

/// The text of the stream records (`<S S="Error">…</S>` and the like) in a CLIXML block.
fn records(block: &[u8]) -> Vec<u8> {
    const KEPT: &[&str] = &["error", "warning", "verbose", "debug", "information"];
    let block = String::from_utf8_lossy(block);
    let mut out = String::new();
    let mut rest = block.as_ref();
    while let Some(i) = rest.find("<S S=\"") {
        let after = &rest[i + "<S S=\"".len()..];
        let Some(q) = after.find('"') else { break };
        let kind = after[..q].to_ascii_lowercase();
        let Some(gt) = after[q..].find('>') else {
            break;
        };
        let body = &after[q + gt + 1..];
        let Some(end) = body.find("</S>") else {
            if KEPT.contains(&kind.as_str()) {
                out.push_str(&unescaped(body));
            }
            break;
        };
        if KEPT.contains(&kind.as_str()) {
            out.push_str(&unescaped(&body[..end]));
        }
        rest = &body[end + "</S>".len()..];
    }
    out.into_bytes()
}

/// Undoes CLIXML's escapes: XML entities and `_xHHHH_` characters (`_x000D__x000A_` is a
/// line break).
fn unescaped(t: &str) -> String {
    let t = t
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    let mut out = String::with_capacity(t.len());
    let mut rest = t.as_str();
    while let Some(i) = rest.find("_x") {
        out.push_str(&rest[..i]);
        let code = rest.get(i + 2..i + 6);
        let closes = rest.get(i + 6..i + 7) == Some("_");
        match code
            .filter(|_| closes)
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .and_then(char::from_u32)
        {
            Some('\r') => rest = &rest[i + 7..],
            Some(c) => {
                out.push(c);
                rest = &rest[i + 7..];
            }
            None => {
                out.push_str("_x");
                rest = &rest[i + 2..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `raw` read in pieces of `size` bytes; every piece given out is whole characters.
    fn read(raw: &str, powershell_errors: bool, size: usize) -> String {
        let mut stream = Stream::new(powershell_errors);
        let mut out = String::new();
        for piece in raw.as_bytes().chunks(size) {
            out.push_str(std::str::from_utf8(&stream.push(piece)).unwrap());
        }
        out.push_str(std::str::from_utf8(&stream.finish()).unwrap());
        out
    }

    /// What Windows PowerShell writes to a redirected stderr (seen on the owner's computer):
    /// the error text survives, the progress records and the XML go.
    #[test]
    fn powershell_clixml_on_stderr_becomes_plain_text() {
        let raw = "Building...\r\n#< CLIXML\r\n<Objs Version=\"1.1.0.1\" xmlns=\"http://schemas.microsoft.com/powershell/2004/04\"><Obj S=\"progress\" RefId=\"0\"><TN RefId=\"0\"><T>System.Management.Automation.PSCustomObject</T><T>System.Object</T></TN><MS><I64 N=\"SourceId\">1</I64><PR N=\"Record\"><AV>Preparing modules for first use.</AV><AI>0</AI><Nil /><PI>-1</PI><PC>-1</PC><T>Completed</T><SR>-1</SR><SD> </SD></PR></MS></Obj><S S=\"Error\">npm ERR! Missing script: &quot;build:cached&quot;_x000D__x000A_</S><S S=\"Error\">npm ERR! é &lt;b&gt; &amp; c_x000D__x000A_</S></Objs>\r\ndone\r\n";
        let plain = "Building...\r\nnpm ERR! Missing script: \"build:cached\"\nnpm ERR! é <b> & c\n\r\ndone\r\n";
        for size in [1, 2, 3, 7, 64, raw.len()] {
            assert_eq!(read(raw, true, size), plain, "pieces of {size}");
        }
        // Ended in the middle of a block.
        let cut = "#< CLIXML\n<Objs V=\"1\"><S S=\"Error\">the last error_x000D__x000A_";
        assert_eq!(read(cut, true, 5), "the last error\n");
        // Ordinary output is left alone, also text that merely mentions _x.
        assert_eq!(read("plain _x01 text\n", true, 4), "plain _x01 text\n");
    }

    #[test]
    fn text_that_only_looks_like_clixml_stays() {
        let file = "#< CLIXML\n<Objs V=\"1\"><S N=\"a\">kept</S></Objs>\n";
        assert_eq!(read(file, false, 5), file);
        // In PowerShell's error stream too, when nothing marks it as CLIXML.
        let log = "a <Objs b=\"1\"> c </Objs> # d #< e";
        assert_eq!(read(log, true, 5), log);
    }

    #[test]
    fn a_character_is_never_cut_in_two() {
        let text = "aé€😀 مرحبا ─┐";
        for size in 1..8 {
            assert_eq!(read(text, false, size), text);
        }
        // Bytes that are no UTF-8 are not held back for long.
        let mut stream = Stream::new(false);
        assert_eq!(stream.push(b"caf\xE9 x"), b"caf\xE9 x");
        assert_eq!(stream.push(b"caf\xE9"), b"caf");
        assert_eq!(stream.finish(), b"\xE9");
    }
}
