//! A model card's summary, as a searched repository's page shows it under its verdict
//! (`local_cmd::repo_dto`): the first paragraph of the card a person would read, in plain
//! words.
//!
//! A card is Markdown its uploader wrote, and the page shows text, never markup. So what is
//! not a sentence is passed over: the front matter (the repository's tags), headings,
//! pictures and badges, HTML and its comments, code, tables, quotes, lists, link
//! definitions and rules. And what marks a sentence up is taken off it: a link keeps its
//! words and loses its address; pictures, emphasis marks, code marks and HTML tags go.
//! Known item D15: a page read `[![Try the Playground](https://img.shields.io/badge/…` as
//! its summary.

use std::sync::LazyLock;

use models::hf::uploader_text;
use regex::Regex;

/// The longest summary, in characters.
const SUMMARY_CHARS: usize = 400;

/// How much of a paragraph is read for its summary, in characters: room for a row of badges
/// before the first words, and no more work for a paragraph of many kilobytes.
const PARAGRAPH_CHARS: usize = 16_000;

/// What a card writes where it has nothing to say (Hugging Face's card template).
const PLACEHOLDERS: [&str; 2] = ["[More Information Needed]", "More information needed"];

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid pattern")
}

/// An HTML comment, on one line or several; one never closed runs to the end.
static COMMENT: LazyLock<Regex> = LazyLock::new(|| regex(r"(?s)<!--.*?(?:-->|\z)"));
/// A picture: `![alt](address)` or `![alt][name]`. An address may hold one pair of brackets.
static PICTURE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"!\[[^\[\]]*\](?:\((?:[^()]|\([^()]*\))*\)|\[[^\[\]]*\])"));
/// A link: `[words](address)` or `[words][name]`.
static LINK: LazyLock<Regex> =
    LazyLock::new(|| regex(r"\[([^\[\]]*)\](?:\((?:[^()]|\([^()]*\))*\)|\[[^\[\]]*\])"));
/// A footnote's mark: `[^1]`.
static FOOTNOTE: LazyLock<Regex> = LazyLock::new(|| regex(r"\[\^[^\[\]]*\]"));
/// An address in angle brackets: `<https://example.com>`.
static BARE_LINK: LazyLock<Regex> = LazyLock::new(|| regex(r"<(https?://[^<>\s]+)>"));
/// A line break inside a sentence: `<br>`.
static BREAK: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)<br\s*/?>"));
/// An HTML tag inside a sentence: `<b>`, `</a>`.
static TAG: LazyLock<Regex> = LazyLock::new(|| regex(r"</?[A-Za-z][^<>]*>"));
/// A non-breaking space as HTML writes it (cards often leave the `;` out).
static NBSP: LazyLock<Regex> = LazyLock::new(|| regex(r"&nbsp;?"));
/// A link's definition, on a line of its own: `[name]: address`.
static LINK_DEFINITION: LazyLock<Regex> = LazyLock::new(|| regex(r"^\[[^\[\]]+\]:\s"));
/// A numbered list's item: `1. ` or `2) `.
static NUMBERED: LazyLock<Regex> = LazyLock::new(|| regex(r"^[0-9]{1,9}[.)](?:\s|$)"));

/// HTML whose inside is never text to read, by how its line starts and what ends it.
const RAW_HTML: [(&str, &str); 4] = [
    ("<style", "</style>"),
    ("<script", "</script>"),
    ("<pre", "</pre>"),
    ("<svg", "</svg>"),
];

/// What a line of a card is, for finding its first paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Blank,
    /// Part of a paragraph, as far as its start says.
    Prose,
    /// A row of `=` or of `-`: the paragraph right above it is a heading.
    Underline,
    /// A table's rule (`|---|---|`): the paragraph right above it is the table's first row,
    /// and its other rows run to the next blank line.
    TableRule,
    /// A code block's first line, with the mark that ends it.
    Fence(&'static str),
    /// HTML that runs to the next blank line.
    Html,
    /// HTML that runs to the line with this closing tag.
    RawHtml(&'static str),
    /// A heading, a table's row, a quote, a list's item, a rule, a link's definition, a line
    /// of code.
    Other,
}

/// What `line` (trimmed) is.
fn kind(line: &str) -> Line {
    if line.is_empty() {
        return Line::Blank;
    }
    for mark in ["```", "~~~"] {
        if let Some(rest) = line.strip_prefix(mark) {
            // Opened and closed on one line: only that line is code.
            return if rest.contains(mark) {
                Line::Other
            } else {
                Line::Fence(mark)
            };
        }
    }
    // An address in angle brackets starts a sentence, not HTML.
    if line.starts_with('<') && !line.starts_with("<http") {
        let lower = line.to_ascii_lowercase();
        return match RAW_HTML.iter().find(|(start, _)| lower.starts_with(start)) {
            Some((_, end)) if !lower.contains(end) => Line::RawHtml(end),
            Some(_) => Line::Other,
            None => Line::Html,
        };
    }
    let only = |allowed: &str| line.chars().all(|c| allowed.contains(c));
    if line.contains('-') && line.contains('|') && only("-|: \t") {
        return Line::TableRule;
    }
    if only("=") || only("-") {
        return Line::Underline;
    }
    let rule = only("-*_ \t");
    let list = NUMBERED.is_match(line)
        || line == "+"
        || ["- ", "* ", "+ ", "-\t", "*\t", "+\t"]
            .iter()
            .any(|mark| line.starts_with(mark));
    if rule
        || list
        || line.starts_with('#')
        || line.starts_with('|')
        || line.starts_with('>')
        || LINK_DEFINITION.is_match(line)
    {
        return Line::Other;
    }
    Line::Prose
}

/// `card` after its front matter: the block between two `---` lines it starts with (the
/// repository's tags and licence, never text to read). A block never closed is all of it.
fn after_front_matter(card: &str) -> &str {
    let card = card.trim_start_matches('\u{feff}');
    let mut lines = card.split_inclusive('\n');
    let mut at = 0;
    // Blank lines before it are passed over.
    let first = loop {
        let Some(line) = lines.next() else {
            return card;
        };
        at += line.len();
        if !line.trim().is_empty() {
            break line;
        }
    };
    if first.trim() != "---" {
        return card;
    }
    for line in lines {
        at += line.len();
        if matches!(line.trim(), "---" | "...") {
            return &card[at..];
        }
    }
    ""
}

/// A run of `*` or `_`, or of two or more `~`, that may open or close emphasis.
#[derive(Debug, Clone, Copy)]
struct Mark {
    /// Where the run starts and ends in the sentence's characters.
    from: usize,
    to: usize,
    /// It is at the start of a word.
    opens: bool,
    /// It is at the end of a word.
    closes: bool,
}

/// Whether the word around the characters `from..to` is a path or a file's name: it has a
/// slash, or a dot with a letter or digit after it.
fn in_a_file_name(chars: &[char], from: usize, to: usize) -> bool {
    let start = chars[..from]
        .iter()
        .rposition(|c| c.is_whitespace())
        .map_or(0, |i| i + 1);
    let end = chars[to..]
        .iter()
        .position(|c| c.is_whitespace())
        .map_or(chars.len(), |i| to + i);
    let word = &chars[start..end];
    word.iter().enumerate().any(|(i, &c)| {
        matches!(c, '/' | '\\')
            || (c == '.' && word.get(i + 1).is_some_and(|n| n.is_alphanumeric()))
    })
}

/// Underscores around one word of letters, digits and underscores are part of a name, not
/// emphasis, when the word has an underscore inside it or the underscores are doubled and the
/// word is not capitalised (`_my_var_`, `__init__`, `__important__` and `__VERSION__` stay;
/// `__Note__` and `__not at all__` are bold).
fn is_a_name(word: &[char], run: usize) -> bool {
    let capitalised = word.first().is_some_and(|c| c.is_uppercase())
        && word.get(1).is_some_and(|c| c.is_lowercase());
    !word.is_empty()
        && word.iter().all(|c| c.is_alphanumeric() || *c == '_')
        && (word.contains(&'_') || (run >= 2 && !capitalised))
}

/// `text` without its emphasis marks (`**bold**`, `_italic words_`, `~~struck~~`): a run of
/// `*` or `_`, or of two or more `~`, at the start of a word, with the same run at the end of
/// a word after it. The pair goes and what is between stays. A run with no partner stays
/// (`*.safetensors`, `5*`), and so does one inside a word (`snake_case`, `a*b`), one with a
/// space on each side (`2 * 3`) and one after a backslash, the backslash going. An
/// underscore that is part of a name stays too: in a path or a file's name
/// (`_vae.safetensors`, `models/_base_`), and around one word that is a name
/// ([`is_a_name`]: `__init__`, `_my_var_`).
fn without_emphasis(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    // The runs that may be marks, and the characters a backslash makes plain.
    let mut marks: Vec<Mark> = Vec::new();
    let mut escaped: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && chars.get(i + 1).is_some_and(char::is_ascii_punctuation) {
            escaped.push(i);
            i += 2;
            continue;
        }
        if !matches!(c, '*' | '_' | '~') {
            i += 1;
            continue;
        }
        let to = (i..chars.len())
            .find(|&j| chars[j] != c)
            .unwrap_or(chars.len());
        let before = i.checked_sub(1).map(|j| chars[j]);
        let after = chars.get(to).copied();
        let outside = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        let inside = |c: Option<char>| c.is_some_and(|c| !c.is_whitespace());
        let mark = Mark {
            from: i,
            to,
            opens: outside(before) && inside(after),
            closes: inside(before) && outside(after),
        };
        let long_enough = c != '~' || to - i >= 2;
        let in_a_name = c == '_' && in_a_file_name(&chars, i, to);
        if long_enough && !in_a_name && (mark.opens || mark.closes) {
            marks.push(mark);
        }
        i = to;
    }
    // Each closing run goes with the nearest run before it that opens with the same mark.
    let mut gone = vec![false; chars.len()];
    let mut open: Vec<Mark> = Vec::new();
    for mark in marks {
        let same =
            |m: &Mark| chars[m.from] == chars[mark.from] && m.to - m.from == mark.to - mark.from;
        match open.iter().rposition(same).filter(|_| mark.closes) {
            Some(at) => {
                let opener = open[at];
                open.truncate(at);
                let between = &chars[opener.to..mark.from];
                let one_word = !between.iter().any(|c| c.is_whitespace());
                let name =
                    chars[mark.from] == '_' && one_word && is_a_name(between, mark.to - mark.from);
                if !name {
                    gone[opener.from..opener.to].fill(true);
                    gone[mark.from..mark.to].fill(true);
                }
            }
            None if mark.opens => open.push(mark),
            None => {}
        }
    }
    for at in escaped {
        gone[at] = true;
    }
    chars
        .iter()
        .zip(gone)
        .filter(|(_, gone)| !gone)
        .map(|(c, _)| c)
        .collect()
}

/// The paragraph `lines` in plain words, made safe and cut at [`SUMMARY_CHARS`]
/// (`hf::uploader_text`); `None` when nothing to read is left of it (a row of badges), or it
/// is the card template's placeholder.
fn plain(lines: &[&str]) -> Option<String> {
    let joined: String = lines.join(" ").chars().take(PARAGRAPH_CHARS).collect();
    let text = PICTURE.replace_all(&joined, "");
    // Twice: a badge is a picture inside a link, and a link's words may hold another's.
    let text = LINK.replace_all(&text, "$1");
    let text = LINK.replace_all(&text, "$1");
    let text = FOOTNOTE.replace_all(&text, "");
    let text = BARE_LINK.replace_all(&text, "$1");
    let text = BREAK.replace_all(&text, " ");
    let text = TAG.replace_all(&text, "");
    let text = NBSP.replace_all(&text, " ");
    let text = text
        .replace('`', "")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    let text = uploader_text(&without_emphasis(&text), SUMMARY_CHARS);
    let says_something = text.chars().any(char::is_alphanumeric)
        && !PLACEHOLDERS.iter().any(|p| text.eq_ignore_ascii_case(p));
    says_something.then_some(text)
}

/// The summary of the model card `card`: its first paragraph in plain words (see the module
/// documentation), made safe and cut at 400 characters. `None` when it has none.
pub(crate) fn summary(card: &str) -> Option<String> {
    let body = COMMENT.replace_all(after_front_matter(card), "");
    let mut lines = body.lines().map(str::trim);
    let mut paragraph: Vec<&str> = Vec::new();
    while let Some(line) = lines.next() {
        let kind = kind(line);
        if kind == Line::Prose {
            paragraph.push(line);
            continue;
        }
        // The paragraph ends here. One right above a row of = or -, or a table's rule, was a
        // heading or the table's first row.
        let ended = std::mem::take(&mut paragraph);
        if !matches!(kind, Line::Underline | Line::TableRule)
            && let Some(text) = plain(&ended)
        {
            return Some(text);
        }
        match kind {
            Line::Fence(mark) => drop(lines.find(|l| l.starts_with(mark))),
            Line::Html | Line::TableRule => drop(lines.find(|l| l.is_empty())),
            Line::RawHtml(end) => drop(lines.find(|l| l.to_ascii_lowercase().contains(end))),
            Line::Blank | Line::Prose | Line::Underline | Line::Other => {}
        }
    }
    plain(&paragraph)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(card: &str) -> Option<String> {
        summary(card)
    }

    #[test]
    fn the_first_paragraph_after_the_front_matter_headings_and_pictures() {
        let card = "---\nlicense: other\ntags:\n- flux\n---\n\n# FLUX.1 Kontext GGUF\n\n![grid](grid.png)\n\nQuantised FLUX.1 Kontext [dev]\nfor\tstable-diffusion.cpp.\n\nMore below.\n";
        assert_eq!(
            says(card).as_deref(),
            Some("Quantised FLUX.1 Kontext [dev] for stable-diffusion.cpp.")
        );
        assert_eq!(says("Plain text."), Some("Plain text.".to_owned()));
        assert_eq!(says("---\na: b\n---\n# Only a heading\n"), None);
        assert_eq!(says(""), None);
        assert_eq!(
            says(&"word ".repeat(200)).unwrap().chars().count(),
            SUMMARY_CHARS
        );
    }

    /// The owner's page (chatrlabs/Qwen-Image-2.1-Uncensored-Omni-Quantized): its card opens
    /// with a row of badges, each a picture inside a link, and the page showed them as text.
    #[test]
    fn a_row_of_badges_is_never_the_summary() {
        let card = "---\nlicense: other\n---\n\n[![Try the Playground](https://img.shields.io/badge/Playground-Try_it_live-2563eb?style=for-the-badge)](https://thechatr.ai/playground)\n[![Base model](https://img.shields.io/badge/Hugging_Face-Base_model-ffcc4d?style=for-the-badge)](https://huggingface.co/Qwen/Qwen-Image-2.1)\n[![Chatr AI](https://img.shields.io/static/v1?label=CHATR%20AI&message=SUPPORT%20OUR%20RESEARCH&color=8B5CF6)](https://thechatr.ai)\n\n# Qwen-Image 2.1, quantized\n\nEvery quantization of the model in one place.\n";
        assert_eq!(
            says(card).as_deref(),
            Some("Every quantization of the model in one place.")
        );
        // Badges and words in one paragraph: the words.
        assert_eq!(
            says("[![a](https://img.shields.io/a.svg)](https://a.example) ![b](b.png)\nA picture model.").as_deref(),
            Some("A picture model.")
        );
        // Only badges: no summary.
        assert_eq!(
            says("[![a](https://img.shields.io/a.svg)](https://a.example)\n"),
            None
        );
        assert_eq!(
            says("![logo][logo-ref]\n\n[logo-ref]: https://a.example/logo.png\n"),
            None
        );
    }

    #[test]
    fn links_keep_their_words_and_lose_their_addresses() {
        assert_eq!(
            says("This model card focuses on the LTX-Video model, codebase available [here](https://github.com/Lightricks/LTX-Video).").as_deref(),
            Some("This model card focuses on the LTX-Video model, codebase available here.")
        );
        assert_eq!(
            says("A GGUF conversion of [black-forest-labs/FLUX.1-dev](https://huggingface.co/black-forest-labs/FLUX.1-dev \"the model\"), see [the notes][notes] and <https://example.com/a>.[^1]").as_deref(),
            Some("A GGUF conversion of black-forest-labs/FLUX.1-dev, see the notes and https://example.com/a.")
        );
        // An address with brackets of its own.
        assert_eq!(
            says("See [Flux](https://en.wikipedia.org/wiki/Flux_(text-to-image_model)) for more.")
                .as_deref(),
            Some("See Flux for more.")
        );
        // Square brackets that are no link stay.
        assert_eq!(
            says("FLUX.1 [dev] (12B) and FLUX.1 [schnell].").as_deref(),
            Some("FLUX.1 [dev] (12B) and FLUX.1 [schnell].")
        );
    }

    #[test]
    fn emphasis_code_marks_and_tags_are_taken_off() {
        assert_eq!(
            says("A pre-merged, quantized build of **Qwen-Image-Edit-2511** with two fine-tunes baked into the weights:").as_deref(),
            Some("A pre-merged, quantized build of Qwen-Image-Edit-2511 with two fine-tunes baked into the weights:")
        );
        assert_eq!(
            says("Run `sd-cli` with *this* file, __not at all__ the _other_ one (~~old~~ **new**).<br>Needs ~8&nbsp;GB &amp; a <b>card</b>.").as_deref(),
            Some("Run sd-cli with this file, not at all the other one (old new). Needs ~8 GB & a card.")
        );
        // Marks that are not emphasis stay.
        assert_eq!(
            says("The file qwen_image_vae.safetensors is 2 * 127 MB; a*b and \\*stars\\* too.")
                .as_deref(),
            Some("The file qwen_image_vae.safetensors is 2 * 127 MB; a*b and *stars* too.")
        );
    }

    /// Fix round 1: an underscore that is part of a name is no emphasis mark. `__init__`
    /// read `init` and `_vae.safetensors` read `vae.safetensors`.
    #[test]
    fn underscores_that_are_part_of_a_name_stay() {
        for name in [
            "__init__",
            "_vae.safetensors",
            "snake_case_name",
            "_my_var_",
            "__VERSION__",
            "models/_base_",
            "weights/__init__.py",
            "v1_.safetensors",
        ] {
            let card = format!("Edit {name} first, then {name}.");
            assert_eq!(says(&card), Some(card.clone()), "{name}");
        }
        // Emphasis written with underscores still goes: around several words, around one
        // plain word, and around a capitalised word in a double underscore.
        assert_eq!(
            says("_Note: read the card._ It is __really important__, _new_ and __Fast__.")
                .as_deref(),
            Some("Note: read the card. It is really important, new and Fast.")
        );
        // A mark with no partner stays, an asterisk too.
        let lone = "Rated 5* by _many users; files are *.safetensors or __init.";
        assert_eq!(says(lone).as_deref(), Some(lone));
        // A name beside real emphasis: each is read for what it is.
        assert_eq!(
            says("**Run** `__init__` from the _same_ folder as _vae.safetensors.").as_deref(),
            Some("Run __init__ from the same folder as _vae.safetensors.")
        );
    }

    /// Task M1: the rule as it stands, pinned. One lowercase word between double
    /// underscores is a name (`__important__` stays as written, like `__init__`); words with
    /// spaces between them are bold; a capitalised word between double underscores is bold.
    #[test]
    fn double_underscores_follow_the_name_rule() {
        for name in ["__init__", "__important__", "_my_var_"] {
            let card = format!("Read {name} here.");
            assert_eq!(says(&card), Some(card.clone()), "{name}");
        }
        assert_eq!(
            says("It is __not at all__ hard.").as_deref(),
            Some("It is not at all hard.")
        );
        assert_eq!(
            says("__Note__ read the card.").as_deref(),
            Some("Note read the card.")
        );
    }

    #[test]
    fn what_is_not_a_sentence_is_passed_over() {
        // A comment over several lines (Hugging Face's own card template).
        assert_eq!(
            says("# Model\n\n<!-- This model card has been generated automatically. You\nshould probably proofread and complete it, then remove this comment. -->\n\nA picture model.").as_deref(),
            Some("A picture model.")
        );
        // A sentence may start with an address in angle brackets.
        assert_eq!(
            says("<https://example.com/model> has the full model.").as_deref(),
            Some("https://example.com/model has the full model.")
        );
        // HTML runs to the next blank line, its links and all.
        assert_eq!(
            says("<p align=\"center\">\n  💜 <a href=\"https://example.com\"><b>Wan</b></a> &nbsp&nbsp ｜ &nbsp&nbsp 🖥️ <a href=\"https://github.com/x\">GitHub</a>\n<p>\n\nWan 2.2 makes video.").as_deref(),
            Some("Wan 2.2 makes video.")
        );
        assert_eq!(
            says("<style>\n.card { color: red; }\n\n.other { color: blue; }\n</style>\n\nAfter the style.").as_deref(),
            Some("After the style.")
        );
        // Code, in a fence of either kind.
        assert_eq!(
            says("```python\nfrom diffusers import Pipeline\n\npipe = Pipeline()\n```\n~~~\nsd-cli -m model.gguf\n~~~\nAfter the code.").as_deref(),
            Some("After the code.")
        );
        // A table (with and without its outer bars), a quote, lists, rules, a link's
        // definition.
        assert_eq!(
            says("| File | Size |\n|---|---|\n| a.gguf | 4 GB |\n\nFile | Size\n--- | ---\na.gguf | 4 GB\n\n> [!NOTE]\n> Read the licence.\n\n- one\n* two\n+ three\n1. four\n2) five\n\n***\n- - -\n\n[notes]: https://example.com/notes\n\nAfter all that.").as_deref(),
            Some("After all that.")
        );
        // A heading written with a row of = or - under it.
        assert_eq!(
            says("Model name\n==========\n\nSmaller heading\n---\n\nThe words.").as_deref(),
            Some("The words.")
        );
        // The card template's placeholder, and a paragraph of signs only.
        assert_eq!(
            says("## Model description\n\n[More Information Needed]\n\nMore information needed\n\n· · ·\n\nReal words.").as_deref(),
            Some("Real words.")
        );
    }

    #[test]
    fn the_front_matter_never_shows_however_the_card_starts() {
        let tags = "license: mit\ntags:\n- text-to-image\n- gguf\nbase_model: a/b\n";
        for card in [
            format!("---\n{tags}---\nThe words."),
            // A byte-order mark, blank lines and Windows line ends before it.
            format!("\u{feff}---\n{tags}---\nThe words."),
            format!("\n\n---\n{tags}---\nThe words."),
            format!("---\r\n{}---\r\nThe words.", tags.replace('\n', "\r\n")),
            format!("---\n{tags}...\nThe words."),
        ] {
            assert_eq!(says(&card).as_deref(), Some("The words."), "{card:?}");
        }
        // Never closed: all of it is front matter.
        assert_eq!(says(&format!("---\n{tags}\nThe words.")), None);
    }

    #[test]
    fn what_stays_is_made_safe() {
        assert_eq!(
            says("Quantised\u{202E} model").as_deref(),
            Some("Quantised[U+202E] model")
        );
        // A paragraph of many kilobytes costs no more than its start.
        let long = format!("{} end", "[a](b) ".repeat(60_000));
        let said = says(&long).unwrap();
        assert!(said.starts_with("a a a a"), "{said}");
        assert_eq!(said.chars().count(), SUMMARY_CHARS);
    }
}
