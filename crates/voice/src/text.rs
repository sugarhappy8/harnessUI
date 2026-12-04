//! A clip's text cut into pieces, each spoken in one request (design 6.5).
//!
//! [`split`] reads the text line by line:
//!
//! - **Sentences.** A sentence ends at `.`, `!`, `?` or `…` when whitespace or the end of
//!   the line follows the mark, and at every line break. So "3.14" and "example.com" stay
//!   whole, and so does a sentence whose mark is inside quotes. The Arabic question mark
//!   and the Hindi full stop end a sentence the same way. Chinese and Japanese put no space
//!   after `。`, `！` and `？`, so those end a sentence wherever they are; another mark or a
//!   closing quote right after one stays with its sentence. Short sentences are not merged:
//!   each is its own piece.
//! - **Abbreviations.** The full stop of a title or a short form does not end a sentence:
//!   "Dr. Smith is here." is one piece. The list is `ABBREVIATIONS`. "No." and "Fig." are
//!   ones only before a number ("No. 5", "Fig. 3"), and "etc." only before a small letter.
//!   An initial is one too ("J. K. Rowling"): a single capital letter, but "I" and "A" only
//!   beside another initial ("A. A. Milne"), as "So did I." is a whole sentence. So is any
//!   word of single letters joined by full stops ("the U.S. Army", "e.g. a saw", "10 a.m.
//!   sharp"), whatever follows it. "We met at 10 a.m. Then we left." is therefore one piece,
//!   on purpose: a piece that is too long costs a listener nothing, while a cut inside "the
//!   U.S. Army" puts a gap in the middle of a phrase.
//! - **Paragraphs.** An empty line ends a paragraph: the piece before it has
//!   [`Piece::ends_paragraph`] set.
//! - **Long sentences.** A piece holds at most [`MAX_PIECE_CHARS`] characters. A longer
//!   sentence is cut after its last comma or semicolon that fits, else at its last space
//!   that fits, else at the limit.
//! - **Nothing to say.** A piece with no letter and no digit ("***", "...") is left out.
//! - **Voices.** A line that starts with one of the person's voice names and a colon
//!   ("Mira: Where were you?") is spoken in that voice, without the name, to the end of
//!   that line. The case of the name does not matter. A name anywhere else, such as after
//!   a sentence on the same line ("She turned. Mira: Where were you?"), is only words and
//!   is spoken as written.
//! - **Unknown names.** A line shaped like `Name: words` whose name is no voice is spoken
//!   as written, name included. The name is listed in [`Split::unknown_names`], so the
//!   card can say "No voice called 'Bob'", but only when the text has a voice name too.

use std::collections::HashSet;

use unicode_normalization::UnicodeNormalization;

/// The most characters (`char`s) one piece holds.
pub const MAX_PIECE_CHARS: usize = 300;

/// The most unknown names [`split`] lists: the first fifty. The card shows a handful at
/// most, and a text of thousands of "word: words" lines must not be slow to cut.
pub const MAX_UNKNOWN_NAMES: usize = 50;

/// Words whose full stop does not end a sentence, in small letters and without that full
/// stop: titles and short forms that another word always follows. Three more are
/// abbreviations only some of the time and are in [`abbreviates`]: "no." and "fig." before a
/// number, and "etc." before a small letter. Words of single letters joined by full stops ("e.g", "i.e",
/// "U.S", "a.m") need no place here: [`dotted_letters`] finds them all.
const ABBREVIATIONS: [&str; 10] = [
    "mr", "mrs", "ms", "dr", "prof", "sr", "jr", "st", "vs", "mt",
];

/// The most characters a voice name holds (design 6.4).
const MAX_NAME_CHARS: usize = 40;

/// The full-width colon Chinese and Japanese use.
const WIDE_COLON: char = '\u{ff1a}';

/// The colons that may follow a name.
const COLONS: [char; 2] = [':', WIDE_COLON];

/// One piece of text, spoken in one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// What is spoken.
    pub text: String,
    /// The voice of a "Name:" line, as an index into the names given to [`split`]. `None`
    /// is the voice the person selected.
    pub voice: Option<usize>,
    /// An empty line follows this piece, so a paragraph ends here. The last piece of a text
    /// has it set only when an empty line ends the text.
    pub ends_paragraph: bool,
}

/// A text cut into pieces.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Split {
    /// The pieces, in the order they are spoken. There are none when the text has nothing
    /// to say.
    pub pieces: Vec<Piece>,
    /// The names of lines shaped like `Name: words` that match no voice, once each, as
    /// first written and in the order they appear, [`MAX_UNKNOWN_NAMES`] at most. Empty
    /// unless the text has a voice name.
    pub unknown_names: Vec<String>,
}

/// Cuts `text` into the pieces to speak (the module's notes give the rules).
///
/// `names` are the person's voice names. It is empty when the model does not clone: "Name:"
/// lines are then plain text and no name is unknown.
pub fn split(text: &str, names: &[&str]) -> Split {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut unknown_names: Vec<String> = Vec::new();
    // The unknown names so far, in small letters: a name written again is found at once.
    let mut seen: HashSet<String> = HashSet::new();
    let mut any_voice = false;
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            if let Some(last) = pieces.last_mut() {
                last.ends_paragraph = true;
            }
            continue;
        }
        // A name opens a line. What follows it is not searched for another name.
        let (voice, said) = match named(line, names) {
            Some((index, said)) => (Some(index), said),
            None => (None, line),
        };
        // An unknown name is not looked for when there are no voice names (none can be
        // unknown then), nor once the list is full.
        if voice.is_some() {
            any_voice = true;
        } else if !names.is_empty()
            && unknown_names.len() < MAX_UNKNOWN_NAMES
            && let Some(name) = line_name(line)
            && seen.insert(name_key(name))
        {
            unknown_names.push(name.to_owned());
        }
        speak(said, voice, &mut pieces);
    }
    if !any_voice {
        unknown_names.clear();
    }
    Split {
        pieces,
        unknown_names,
    }
}

/// Adds the pieces of `said`, which is a line or what follows a line's name, each in `voice`.
fn speak(said: &str, voice: Option<usize>, pieces: &mut Vec<Piece>) {
    let mut rest = said;
    while !rest.is_empty() {
        let (sentence, after) = first_sentence(rest);
        cut(sentence, voice, pieces);
        rest = after.trim_start();
    }
}

/// The voice `text` starts with and what it says: the index of the first of `names` that
/// `text` starts with, followed by a colon, and the text after the colon.
fn named<'a>(text: &'a str, names: &[&str]) -> Option<(usize, &'a str)> {
    names.iter().enumerate().find_map(|(index, name)| {
        let said = after_name(text, name.trim())?;
        Some((index, said.trim_start()))
    })
}

/// What follows `name` and a colon at the start of `text`. The case of the name does not
/// matter, nor how its accents are written, and whitespace may come before the colon (as
/// French writes it). A name has no colon, so what comes before the first colon is compared
/// with it, both as [`name_key`] gives them (Task RW3).
fn after_name<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let wanted = name_key(name);
    if wanted.is_empty() {
        return None;
    }
    let colon = text.find(COLONS)?;
    (name_key(text[..colon].trim_end()) == wanted)
        .then(|| &text[colon..])?
        .strip_prefix(COLONS)
}

/// A name as names are compared: in one Unicode form (NFC, so an accent typed apart from its
/// letter is the same name) and in small letters as a whole (so a Greek name in capitals ends
/// in a final sigma, as it is typed).
pub fn name_key(name: &str) -> String {
    name.nfc().collect::<String>().to_lowercase()
}

/// The name of a line shaped like `Name: words`: 1 to 40 characters that start with a
/// letter, then a colon in the line's first sentence, then whitespace and words. The
/// whitespace keeps "https://…" and "C:\…" from being names; a wide colon needs none.
fn line_name(line: &str) -> Option<&str> {
    let (sentence, _) = first_sentence(line);
    let (name, said) = line.split_at(sentence.find(COLONS)?);
    let name = name.trim_end();
    let words = said.strip_prefix(WIDE_COLON).or_else(|| {
        said.strip_prefix(':')
            .filter(|words| words.starts_with(char::is_whitespace))
    })?;
    let shaped = name.chars().next()?.is_alphabetic()
        && name.chars().count() <= MAX_NAME_CHARS
        && !words.trim().is_empty();
    shaped.then_some(name)
}

/// The first sentence of `text`, and what follows it.
fn first_sentence(text: &str) -> (&str, &str) {
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let next = chars.peek().map(|&(_, next)| next);
        let ends = if is_wide_stop(c) {
            next.is_none_or(|next| !(is_stop(next) || is_wide_stop(next) || closes(next)))
        } else {
            is_stop(c)
                && next.is_none_or(char::is_whitespace)
                && !(c == '.' && abbreviates(&text[..at], &text[at + 1..]))
        };
        if ends {
            return text.split_at(at + c.len_utf8());
        }
    }
    (text, "")
}

/// Whether the full stop between `before` and `after` belongs to an abbreviation or an
/// initial, and so does not end a sentence. The word it ends is what follows the last
/// whitespace, opening bracket or opening quote of `before`; its case does not matter.
fn abbreviates(before: &str, after: &str) -> bool {
    let word = before
        .rsplit(|c: char| c.is_whitespace() || opens(c))
        .next()
        .unwrap_or_default();
    let earlier = &before[..before.len() - word.len()];
    let next_word = after.split_whitespace().next().unwrap_or_default();
    if word.eq_ignore_ascii_case("no") || word.eq_ignore_ascii_case("fig") {
        // "No. 5" and "Fig. 3" are numbers. "No." before anything else is an answer, and
        // "a fig." is a fruit.
        next_word.starts_with(char::is_numeric)
    } else if word.eq_ignore_ascii_case("etc") {
        // "pens, etc. and paper" goes on. "pens, etc. Then we left" does not.
        next_word.starts_with(char::is_lowercase)
    } else {
        ABBREVIATIONS
            .iter()
            .any(|known| word.eq_ignore_ascii_case(known))
            || dotted_letters(word)
            || is_initial(word, earlier, next_word)
    }
}

/// Whether `word` is single letters joined by full stops, such as "U.S", "a.m", "e.g" or
/// "J.K". "Ph.D" is not: one of its parts is two letters.
fn dotted_letters(word: &str) -> bool {
    let one_letter = |part: &str| {
        let mut chars = part.chars();
        matches!((chars.next(), chars.next()), (Some(letter), None) if letter.is_alphabetic())
    };
    word.contains('.') && word.split('.').all(one_letter)
}

/// Whether `word`, which a full stop follows, is an initial as in "J. K. Rowling": one
/// capital letter. "I" and "A" are words of their own ("So did I."), so they are initials
/// only beside another initial ("A. A. Milne"): when the word before (the last of
/// `earlier`) or the word after (`next_word`) is one capital letter and a full stop.
fn is_initial(word: &str, earlier: &str, next_word: &str) -> bool {
    let mut letters = word.chars();
    let (Some(letter), None) = (letters.next(), letters.next()) else {
        return false;
    };
    if !letter.is_uppercase() {
        return false;
    }
    if !matches!(letter, 'I' | 'A') {
        return true;
    }
    let previous_word = earlier.split_whitespace().next_back().unwrap_or_default();
    capital_and_stop(next_word) || capital_and_stop(previous_word.trim_start_matches(opens))
}

/// Whether `word` is one capital letter and a full stop, such as "K.".
fn capital_and_stop(word: &str) -> bool {
    let mut chars = word.chars();
    matches!(
        (chars.next(), chars.next(), chars.next()),
        (Some(letter), Some('.'), None) if letter.is_uppercase()
    )
}

/// An opening bracket or quote, which a word may come right after: `(`, `[`, `"`, `'`, the
/// curly `“` and `‘`, and the German `„` and French `«`.
fn opens(c: char) -> bool {
    matches!(
        c,
        '(' | '[' | '"' | '\'' | '\u{201c}' | '\u{2018}' | '\u{201e}' | '\u{ab}'
    )
}

/// A mark that ends a sentence when whitespace or the end of the line follows it. The last
/// two are the Arabic question mark and the Hindi full stop.
fn is_stop(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…' | '\u{61f}' | '\u{964}')
}

/// A mark that ends a sentence in Chinese and Japanese, which put no space after it: the
/// ideographic full stop, its half-width form, and the full-width `!` and `?`.
fn is_wide_stop(c: char) -> bool {
    matches!(c, '\u{3002}' | '\u{ff61}' | '\u{ff01}' | '\u{ff1f}')
}

/// A closing quote or bracket, which stays with the sentence that a wide mark before it
/// ends: `"`, `'`, `)`, the curly `”` and `’`, and the East Asian `」`, `』`, `）` and `》`.
fn closes(c: char) -> bool {
    matches!(
        c,
        '"' | '\''
            | ')'
            | '\u{201d}'
            | '\u{2019}'
            | '\u{300d}'
            | '\u{300f}'
            | '\u{ff09}'
            | '\u{300b}'
    )
}

/// Adds `sentence` as pieces of at most [`MAX_PIECE_CHARS`] characters, each in `voice`.
fn cut(sentence: &str, voice: Option<usize>, pieces: &mut Vec<Piece>) {
    let mut rest = sentence.trim();
    while let Some(at) = cut_point(rest) {
        let (head, tail) = rest.split_at(at);
        push(head.trim_end(), voice, pieces);
        rest = tail.trim_start();
    }
    push(rest, voice, pieces);
}

/// Adds one piece, unless it has no letter and no digit: there is nothing to say then.
fn push(text: &str, voice: Option<usize>, pieces: &mut Vec<Piece>) {
    if text.chars().any(char::is_alphanumeric) {
        pieces.push(Piece {
            text: text.to_owned(),
            voice,
            ends_paragraph: false,
        });
    }
}

/// Where to cut `text`, which is trimmed, when it is longer than a piece may be: after its
/// last comma or semicolon that leaves a piece that fits, else at its last whitespace that
/// does, else at the limit. `None` when all of it fits.
fn cut_point(text: &str) -> Option<usize> {
    // Where the first character past the limit starts.
    let (limit, _) = text.char_indices().nth(MAX_PIECE_CHARS)?;
    let (mut pause, mut space) = (None, None);
    let mut chars = text.char_indices().take(MAX_PIECE_CHARS + 1).peekable();
    while let Some((at, c)) = chars.next() {
        if c.is_whitespace() {
            // Also the character right past the limit: the piece before it just fits.
            space = Some(at);
        } else if at < limit && pauses(c, chars.peek().map(|&(_, next)| next)) {
            pause = Some(at + c.len_utf8());
        }
    }
    Some(pause.or(space).unwrap_or(limit))
}

/// Whether a long sentence may be cut after `c`: a comma or a semicolon with whitespace
/// after it (so not inside "1,000"), or a wide one, which has none after it.
fn pauses(c: char, next: Option<char>) -> bool {
    match c {
        // The last two are the Arabic comma and semicolon.
        ',' | ';' | '\u{60c}' | '\u{61b}' => next.is_some_and(char::is_whitespace),
        // The ideographic comma, and the full-width comma and semicolon.
        '\u{3001}' | '\u{ff0c}' | '\u{ff1b}' => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(text: &str, voice: Option<usize>, ends_paragraph: bool) -> Piece {
        Piece {
            text: text.to_owned(),
            voice,
            ends_paragraph,
        }
    }

    /// The pieces' texts, for the tests where the voice and the paragraph are not the point.
    fn texts(text: &str) -> Vec<String> {
        split(text, &[])
            .pieces
            .into_iter()
            .map(|p| p.text)
            .collect()
    }

    /// `count` times `word`, with one space between them.
    fn words(word: &str, count: usize) -> String {
        vec![word; count].join(" ")
    }

    fn lengths(pieces: &[String]) -> Vec<usize> {
        pieces.iter().map(|p| p.chars().count()).collect()
    }

    #[test]
    fn the_plans_example() {
        // As the plan wrote it, "Mira:" does not start its line, so the line is in the
        // selected voice. No line starts with a voice name, so no name is unknown.
        let as_written = split("Hi. Mira: Where were you?\nBob: Here.", &["Mira"]);
        assert_eq!(
            as_written.pieces,
            [
                piece("Hi.", None, false),
                piece("Mira: Where were you?", None, false),
                piece("Bob: Here.", None, false),
            ]
        );
        assert_eq!(as_written.unknown_names, [""; 0]);
        // With each speaker on a line of their own.
        let by_line = split("Hi.\nMira: Where were you?\nBob: Here.", &["Mira"]);
        assert_eq!(
            by_line.pieces,
            [
                piece("Hi.", None, false),
                piece("Where were you?", Some(0), false),
                piece("Bob: Here.", None, false),
            ]
        );
        assert_eq!(by_line.unknown_names, ["Bob"]);
    }

    // ---- Sentences and paragraphs -------------------------------------------------------------

    #[test]
    fn a_sentence_ends_at_its_mark_before_whitespace_or_the_end() {
        assert_eq!(
            texts("One. Two! Three? Four… Five"),
            ["One.", "Two!", "Three?", "Four…", "Five"]
        );
        // A mark with no whitespace after it is inside a number, a name or an address.
        assert_eq!(
            texts("It is 3.14 now.Really? See example.com/a?b=1!"),
            ["It is 3.14 now.Really?", "See example.com/a?b=1!"]
        );
        // Marks in a row end one sentence, at the last of them.
        assert_eq!(texts("Wait... what?! Yes."), ["Wait...", "what?!", "Yes."]);
        // A mark inside quotes is followed by the quote, so the sentence goes on.
        assert_eq!(
            texts("\"Where were you?\" she asked. \"Here.\""),
            ["\"Where were you?\" she asked.", "\"Here.\""]
        );
        // Tabs and other whitespace count.
        assert_eq!(texts("One.\tTwo.\u{a0}Three."), ["One.", "Two.", "Three."]);
    }

    #[test]
    fn short_neighbouring_sentences_are_not_merged() {
        assert_eq!(texts("Hi. Yes. No."), ["Hi.", "Yes.", "No."]);
    }

    // ---- Abbreviations ------------------------------------------------------------------------

    #[test]
    fn an_abbreviation_does_not_end_a_sentence() {
        assert_eq!(
            texts("Dr. Smith is here. He waits."),
            ["Dr. Smith is here.", "He waits."]
        );
        for whole in [
            "Mr. and Mrs. Hale left.",
            "It was Prof. Lee vs. the board.",
            "Use a tool, e.g. a saw, i.e. something sharp.",
            "Ms. Day, Sr. Paz and Tom Hale Jr. went up Mt. Fuji from St. Ives.",
            // Whatever its case, and right after an opening bracket or quote.
            "DR. SMITH met (Dr. Jones), \"mr. Hale\" and 'Prof. Lee' there.",
        ] {
            assert_eq!(texts(whole), [whole], "{whole}");
        }
        // A word that only ends like one is not one.
        assert_eq!(
            texts("It was the worst. Most agree."),
            ["It was the worst.", "Most agree."]
        );
    }

    #[test]
    fn single_letters_joined_by_full_stops_do_not_end_a_sentence() {
        assert_eq!(
            texts("The U.S. Army is big. It grows."),
            ["The U.S. Army is big.", "It grows."]
        );
        for whole in [
            "J.K. Rowling wrote it.",
            "Come at 10 a.m. sharp.",
            // On purpose, though a sentence does end at "a.m." here. A piece that is too long
            // costs a listener nothing (300 characters is the most either way), while a cut
            // inside "the U.S. Army" puts a quarter-second gap in the middle of a phrase. So
            // the full stop of such a word never ends a sentence, whatever follows it.
            "We met at 10 a.m. Then we left.",
            // "e.g." and "i.e." are such words, in any case and after a bracket.
            "Use a tool, e.g. a saw, i.e. something sharp.",
            "Use a tool (E.G. a saw) or a knife, I.E. something sharp.",
            // So are the short forms of other alphabets ("and so on" in Russian).
            "Книги, газеты и т.д. лежали там.",
        ] {
            assert_eq!(texts(whole), [whole], "{whole}");
        }
        // Parts of more than one letter are not such a word: "Ph.D" is as it was.
        assert_eq!(
            texts("She has a Ph.D. Then she left."),
            ["She has a Ph.D.", "Then she left."]
        );
        // Nor are numbers, or full stops in a row.
        assert_eq!(
            texts("It was version 1.2. Then came 1.3. Wait... Go."),
            ["It was version 1.2.", "Then came 1.3.", "Wait...", "Go."]
        );
    }

    #[test]
    fn etc_ends_a_sentence_unless_a_small_letter_follows() {
        assert_eq!(
            texts("We sold pens, paper, etc. and left."),
            ["We sold pens, paper, etc. and left."]
        );
        assert_eq!(
            texts("We sold pens, etc. Then we left."),
            ["We sold pens, etc.", "Then we left."]
        );
    }

    #[test]
    fn no_is_an_abbreviation_only_before_a_number() {
        assert_eq!(
            texts("See No. 5 for more. No. That is wrong."),
            ["See No. 5 for more.", "No.", "That is wrong."]
        );
    }

    #[test]
    fn fig_is_an_abbreviation_before_a_number() {
        // Task WW1: as the webview cuts a reply read aloud (src/lib/speech.ts).
        assert_eq!(
            texts("See Fig. 3 for the route. It is short."),
            ["See Fig. 3 for the route.", "It is short."]
        );
        assert_eq!(
            texts("A tree, a fig. Then rain."),
            ["A tree, a fig.", "Then rain."]
        );
    }

    #[test]
    fn an_initial_does_not_end_a_sentence() {
        assert_eq!(
            texts("J. K. Rowling wrote it. I read it."),
            ["J. K. Rowling wrote it.", "I read it."]
        );
        // The letters of other alphabets are initials too.
        assert_eq!(
            texts("\u{410}. \u{421}. Пушкин писал. Я читал."),
            ["\u{410}. \u{421}. Пушкин писал.", "Я читал."]
        );
        // A small letter is not an initial.
        assert_eq!(texts("Pick a or b. Then go."), ["Pick a or b.", "Then go."]);
    }

    #[test]
    fn i_and_a_are_initials_only_beside_another_initial() {
        assert_eq!(
            texts("So did I. Then we left."),
            ["So did I.", "Then we left."]
        );
        assert_eq!(
            texts("It was plan A. Then we left."),
            ["It was plan A.", "Then we left."]
        );
        assert_eq!(
            texts("A. A. Milne wrote it. I read it."),
            ["A. A. Milne wrote it.", "I read it."]
        );
        assert_eq!(
            texts("Ask I. A. Richards or (J. A. Baker). I did."),
            ["Ask I. A. Richards or (J. A. Baker).", "I did."]
        );
    }

    #[test]
    fn a_line_break_ends_a_sentence() {
        assert_eq!(
            texts("One\nTwo\r\nThree,\n  four  \n"),
            ["One", "Two", "Three,", "four"]
        );
    }

    #[test]
    fn an_empty_line_ends_a_paragraph() {
        assert_eq!(
            split("One. Two.\n\nThree.\n \t \n\nFour.\nFive.", &[]).pieces,
            [
                piece("One.", None, false),
                piece("Two.", None, true),
                piece("Three.", None, true),
                piece("Four.", None, false),
                piece("Five.", None, false),
            ]
        );
        // Windows line endings.
        assert_eq!(
            split("One.\r\n\r\nTwo.\r\n", &[]).pieces,
            [piece("One.", None, true), piece("Two.", None, false)]
        );
        // Empty lines before the first piece and after the last.
        assert_eq!(
            split("\n\nOne.\n\n", &[]).pieces,
            [piece("One.", None, true)]
        );
    }

    #[test]
    fn whitespace_only_text_gives_no_pieces() {
        for text in ["", " ", "\n", " \t\r\n\n \u{a0} "] {
            assert_eq!(split(text, &[]), Split::default(), "{text:?}");
            assert_eq!(split(text, &["Mira"]), Split::default(), "{text:?}");
        }
    }

    #[test]
    fn a_piece_with_nothing_to_say_is_left_out() {
        assert_eq!(texts("One.\n***\nTwo. ... — !\n---"), ["One.", "Two."]);
        assert_eq!(texts("..."), [""; 0]);
        // The paragraph still ends at the last piece that is spoken.
        assert_eq!(
            split("One.\n* * *\n\nTwo.", &[]).pieces,
            [piece("One.", None, true), piece("Two.", None, false)]
        );
        // Digits are spoken.
        assert_eq!(texts("1. Stir.\n100%"), ["1.", "Stir.", "100%"]);
    }

    // ---- Long sentences -----------------------------------------------------------------------

    #[test]
    fn a_long_sentence_without_commas_is_cut_at_spaces() {
        // 140 words of four letters: 700 characters with the full stop.
        let sentence = format!("{}.", words("abcd", 140));
        assert_eq!(sentence.chars().count(), 700);
        let pieces = texts(&sentence);
        assert_eq!(
            pieces,
            [
                words("abcd", 60),
                words("abcd", 60),
                format!("{}.", words("abcd", 20)),
            ]
        );
        assert_eq!(lengths(&pieces), [299, 299, 100]);
    }

    #[test]
    fn a_piece_may_be_exactly_as_long_as_the_limit() {
        // 43 words of six letters are 300 characters, and a space follows them.
        let sentence = format!("{} and then some more.", words("abcdef", 43));
        assert_eq!(
            texts(&sentence),
            [words("abcdef", 43), "and then some more.".to_owned()]
        );
        // A sentence of exactly the limit is one piece.
        let sentence = format!("{}.", "a".repeat(MAX_PIECE_CHARS - 1));
        assert_eq!(texts(&sentence), [sentence]);
    }

    #[test]
    fn a_long_sentence_is_cut_at_its_last_comma_or_semicolon_before_the_limit() {
        let (a, b, c, d) = (
            "a".repeat(100),
            "b".repeat(150),
            "c".repeat(40),
            "d".repeat(100),
        );
        // The comma is at 100, the semicolon at 252 and a space at 294: the semicolon wins,
        // and stays with the words before it.
        assert_eq!(
            texts(&format!("{a}, {b}; {c} {d}.")),
            [format!("{a}, {b};"), format!("{c} {d}.")]
        );
        // With the semicolon past the limit, the comma is where it is cut.
        let b = "b".repeat(250);
        assert_eq!(
            texts(&format!("{a}, {b}; {c}.")),
            [format!("{a},"), format!("{b}; {c}.")]
        );
    }

    #[test]
    fn a_comma_inside_a_number_is_not_a_place_to_cut() {
        // 97 words of two letters are 290 characters; the number ends at 300.
        let head = words("ab", 97);
        let sentence = format!("{head} 1,000,000 and more words to pass the limit.");
        assert_eq!(
            texts(&sentence),
            [
                format!("{head} 1,000,000"),
                "and more words to pass the limit.".to_owned()
            ]
        );
    }

    #[test]
    fn a_word_longer_than_the_limit_is_cut_at_the_limit() {
        assert_eq!(lengths(&texts(&"x".repeat(700))), [300, 300, 100]);
        // Characters are counted, not bytes: each of these is three bytes.
        let pieces = texts(&"语".repeat(700));
        assert_eq!(lengths(&pieces), [300, 300, 100]);
        assert_eq!(pieces.concat(), "语".repeat(700));
        // A long word after short ones: the space before it is where it is cut.
        let long = "y".repeat(400);
        assert_eq!(
            texts(&format!("See {long} now.")),
            [
                "See".to_owned(),
                "y".repeat(300),
                format!("{} now.", "y".repeat(100))
            ]
        );
    }

    #[test]
    fn characters_are_counted_not_bytes() {
        // One character each, two bytes each.
        let exact = "\u{e9}".repeat(MAX_PIECE_CHARS);
        assert_eq!(exact.len(), 600);
        assert_eq!(texts(&exact), [exact.as_str()]);
        assert_eq!(lengths(&texts(&format!("{exact}\u{e9}"))), [300, 1]);
    }

    #[test]
    fn no_piece_is_longer_than_the_limit_or_empty() {
        let text = format!(
            "{}\n\nMira: {} {}\n{}",
            "A short one. And, well, another; then more, ".repeat(40),
            "word ".repeat(200),
            "x".repeat(1000),
            "Слово, ещё слово; и ещё. ".repeat(60),
        );
        let split = split(&text, &["Mira"]);
        assert!(split.pieces.len() > 10);
        for piece in &split.pieces {
            let length = piece.text.chars().count();
            assert!((1..=MAX_PIECE_CHARS).contains(&length), "{piece:?}");
            assert_eq!(piece.text, piece.text.trim(), "{piece:?}");
        }
    }

    // ---- Other writing systems ----------------------------------------------------------------

    #[test]
    fn text_in_other_alphabets_is_cut_the_same_way() {
        assert_eq!(
            texts("Привет. Как дела? Хорошо!"),
            ["Привет.", "Как дела?", "Хорошо!"]
        );
        assert_eq!(
            texts("Ça va ? Très bien… Et toi ?"),
            ["Ça va ?", "Très bien…", "Et toi ?"]
        );
        // The Arabic question mark and the Hindi full stop.
        assert_eq!(
            texts("مرحبا. كيف حالك؟ بخير!"),
            ["مرحبا.", "كيف حالك؟", "بخير!"]
        );
        assert_eq!(texts("नमस्ते। आप कैसे हैं?"), ["नमस्ते।", "आप कैसे हैं?"]);
    }

    #[test]
    fn chinese_and_japanese_marks_end_a_sentence_with_no_space_after_them() {
        assert_eq!(
            texts("你好。你去哪儿了？我在这里！"),
            ["你好。", "你去哪儿了？", "我在这里！"]
        );
        // Marks in a row, and a closing quote, stay with their sentence.
        assert_eq!(texts("什么？！真的。"), ["什么？！", "真的。"]);
        assert_eq!(
            texts("彼は言った。「どこにいたの？」と。"),
            ["彼は言った。", "「どこにいたの？」と。"]
        );
        // A long sentence is cut at the wide comma.
        let (a, b) = ("语".repeat(200), "言".repeat(150));
        assert_eq!(
            texts(&format!("{a}，{b}。")),
            [format!("{a}，"), format!("{b}。")]
        );
        // But not at one right past the limit: the piece would be 301 characters.
        let a = "语".repeat(MAX_PIECE_CHARS);
        assert_eq!(
            texts(&format!("{a}，{b}。")),
            [a.clone(), format!("，{b}。")]
        );
    }

    // ---- Voices -------------------------------------------------------------------------------

    #[test]
    fn a_name_line_is_spoken_in_that_voice_without_the_name() {
        let split = split("Bob: Hi.\nMira: Where were you?", &["Mira", "Bob"]);
        assert_eq!(
            split.pieces,
            [
                piece("Hi.", Some(1), false),
                piece("Where were you?", Some(0), false),
            ]
        );
        assert_eq!(split.unknown_names, [""; 0]);
    }

    #[test]
    fn a_name_is_matched_whatever_its_case_and_the_space_around_it() {
        for line in [
            "mira: Hello there.",
            "MIRA:Hello there.",
            "   mIrA :   Hello there.  ",
            "\tMira:\tHello there.\r",
        ] {
            assert_eq!(
                split(line, &[" Mira "]).pieces,
                [piece("Hello there.", Some(0), false)],
                "{line:?}"
            );
        }
    }

    /// Review round 3 (R3-08): a name is matched as a whole word in small letters (a Greek
    /// name in capitals ends in a final sigma, as the person types it) and in one Unicode form,
    /// so a name typed with a separate accent (as a macOS file name has it) is still the name.
    #[test]
    fn a_name_is_matched_in_one_unicode_form_and_whole_word_small_letters() {
        for (name, line) in [
            (
                "\u{039F}\u{0394}\u{03A5}\u{03A3}\u{03A3}\u{0395}\u{0391}\u{03A3}",
                "\u{039F}\u{03B4}\u{03C5}\u{03C3}\u{03C3}\u{03B5}\u{03B1}\u{03C2}: Hello there.",
            ),
            ("Jos\u{E9}", "Jose\u{301}: Hello there."),
            ("Jose\u{301}", "JOS\u{C9}: Hello there."),
        ] {
            assert_eq!(
                split(line, &[name]).pieces,
                [piece("Hello there.", Some(0), false)],
                "{line:?}"
            );
        }
        // An unknown name written in both forms is listed once.
        let split = split("Mira: Hi.\nRen\u{E9}e: One.\nRene\u{301}e: Two.", &["Mira"]);
        assert_eq!(split.unknown_names, ["Ren\u{E9}e"]);
    }

    #[test]
    fn a_voice_holds_to_the_end_of_its_line_only() {
        assert_eq!(
            split("Mira: One. Two.\nThree.\n\nMira: Four.", &["Mira"]).pieces,
            [
                piece("One.", Some(0), false),
                piece("Two.", Some(0), false),
                piece("Three.", None, true),
                piece("Four.", Some(0), false),
            ]
        );
        // Every piece of a long line keeps the line's voice.
        let line = format!("Mira: {}.", words("abcd", 140));
        let split = split(&line, &["Mira"]);
        assert_eq!(split.pieces.len(), 3);
        assert!(split.pieces.iter().all(|p| p.voice == Some(0)));
        assert_eq!(split.pieces[0].text, words("abcd", 60));
    }

    #[test]
    fn a_name_line_with_nothing_after_the_colon_says_nothing() {
        let split = split("Mira:\nHello.\nMira:   ", &["Mira"]);
        assert_eq!(split.pieces, [piece("Hello.", None, false)]);
        assert_eq!(split.unknown_names, [""; 0]);
    }

    #[test]
    fn a_name_opens_a_line_and_nothing_else() {
        // After a sentence on the same line, the name is spoken as written.
        assert_eq!(
            split(
                "She turned. Mira: Where were you? I waited.\nGone.",
                &["Mira"]
            )
            .pieces,
            [
                piece("She turned.", None, false),
                piece("Mira: Where were you?", None, false),
                piece("I waited.", None, false),
                piece("Gone.", None, false),
            ]
        );
        // A second name on a line does not take the line over.
        assert_eq!(
            split("Mira: Hi. Bob: Hello.", &["Mira", "Bob"]).pieces,
            [
                piece("Hi.", Some(0), false),
                piece("Bob: Hello.", Some(0), false)
            ]
        );
        // Inside a sentence the name is only a word.
        assert_eq!(
            split("I told Mira: go home.", &["Mira"]).pieces,
            [piece("I told Mira: go home.", None, false)]
        );
        // What a voice says may itself start with a name.
        assert_eq!(
            split("Mira: Bob: that is what he wrote.", &["Mira", "Bob"]).pieces,
            [piece("Bob: that is what he wrote.", Some(0), false)]
        );
    }

    #[test]
    fn a_name_needs_its_colon() {
        let split = split(
            "Mira went home.\nMiranda: Hi.\nMira B: Yo.\nMira: Hey.",
            &["Mira", "Mira B"],
        );
        assert_eq!(
            split.pieces,
            [
                piece("Mira went home.", None, false),
                piece("Miranda: Hi.", None, false),
                piece("Yo.", Some(1), false),
                piece("Hey.", Some(0), false),
            ]
        );
        assert_eq!(split.unknown_names, ["Miranda"]);
    }

    #[test]
    fn a_name_may_hold_a_full_stop_or_letters_of_any_alphabet() {
        assert_eq!(
            split("Dr. Who: Run!", &["Dr. Who"]).pieces,
            [piece("Run!", Some(0), false)]
        );
        assert_eq!(
            split(
                "\u{c9}LODIE : Bonjour.\nмира: Привет.\n米拉：你好。",
                &["\u{c9}lodie", "Мира", "米拉"]
            )
            .pieces,
            [
                piece("Bonjour.", Some(0), false),
                piece("Привет.", Some(1), false),
                piece("你好。", Some(2), false),
            ]
        );
    }

    #[test]
    fn without_names_a_name_line_is_plain_text() {
        let split = split("Mira: Hi.\nBob: Yo.", &[]);
        assert_eq!(
            split.pieces,
            [
                piece("Mira: Hi.", None, false),
                piece("Bob: Yo.", None, false)
            ]
        );
        assert_eq!(split.unknown_names, [""; 0]);
        // An empty name is no name.
        assert_eq!(
            super::split(": Hi.", &["", "  "]).pieces,
            [piece(": Hi.", None, false)]
        );
    }

    // ---- Unknown names ------------------------------------------------------------------------

    #[test]
    fn unknown_names_are_listed_once_each_in_the_order_they_appear() {
        let split = split(
            "Mira: Hi.\nBob: Yo.\nAnna: Hey.\nBOB: Again.\nbob : And again.",
            &["Mira"],
        );
        assert_eq!(split.unknown_names, ["Bob", "Anna"]);
        // The line is spoken as written, name included, in the selected voice.
        assert_eq!(
            split.pieces,
            [
                piece("Hi.", Some(0), false),
                piece("Bob: Yo.", None, false),
                piece("Anna: Hey.", None, false),
                piece("BOB: Again.", None, false),
                piece("bob : And again.", None, false),
            ]
        );
    }

    #[test]
    fn unknown_names_are_listed_only_when_a_line_matched_a_voice() {
        assert_eq!(
            split("Bob: Yo.\nAnna: Hey.", &["Mira"]).unknown_names,
            [""; 0]
        );
        assert_eq!(
            split("Bob: Yo.\nAnna: Hey.\nMira: Hi.", &["Mira"]).unknown_names,
            ["Bob", "Anna"]
        );
        // A name line that says nothing still shows the person uses name lines.
        assert_eq!(split("Bob: Yo.\nMira:", &["Mira"]).unknown_names, ["Bob"]);
    }

    #[test]
    fn only_a_line_shaped_like_a_name_and_words_gives_an_unknown_name() {
        let forty = "a".repeat(40);
        let text = [
            "Mira: Hi.",
            // Not names: a digit first, an address, a drive, no words, no space, too long,
            // a colon in a later sentence, no name at all.
            "12: noon",
            "https://example.com is a site",
            "C:\\Users\\me is a folder",
            "Bob:",
            "Bob:Here",
            &format!("{forty}a: too long"),
            "It is late. Carl: go home.",
            ": nobody",
            // Names: forty characters, more than one word, a wide colon.
            &format!("{forty}: just fits"),
            "Old Bob : hi",
            "鲍勃：你好",
        ]
        .join("\n");
        assert_eq!(
            split(&text, &["Mira"]).unknown_names,
            [forty.as_str(), "Old Bob", "鲍勃"]
        );
    }

    #[test]
    fn an_unknown_name_may_hold_an_abbreviation() {
        let split = split("Mira: Hi.\nDr. Who: Run, you J. Doe!", &["Mira"]);
        assert_eq!(split.unknown_names, ["Dr. Who"]);
        assert_eq!(
            split.pieces,
            [
                piece("Hi.", Some(0), false),
                piece("Dr. Who: Run, you J. Doe!", None, false),
            ]
        );
    }

    #[test]
    fn at_most_fifty_unknown_names_are_listed() {
        // 20,000 lines, each with a name of its own, and the one voice on the last line.
        let mut text: String = (0..20_000).map(|n| format!("name{n}: hi\n")).collect();
        text.push_str("Mira: hi");
        let many = split(&text, &["Mira"]);
        let first_fifty: Vec<String> = (0..50).map(|n| format!("name{n}")).collect();
        assert_eq!(many.unknown_names, first_fifty);
        assert_eq!(many.pieces.len(), 20_001);
        // A name written again does not take a second place in the list.
        let mut text = "Mira: hi\n".to_owned();
        text.push_str(&"Bob: hi\nBOB: hi\n".repeat(100));
        text.extend((0..60).map(|n| format!("name{n}: hi\n")));
        let repeated = split(&text, &["Mira"]);
        assert_eq!(repeated.unknown_names.len(), MAX_UNKNOWN_NAMES);
        assert_eq!(repeated.unknown_names[0], "Bob");
        assert_eq!(repeated.unknown_names[49], "name48");
    }
}
