//! Tests of making a voice: the recordings read, the reference made and refused, the voice
//! saved with its consent and without a path, and its name, rename and delete.

use std::f64::consts::TAU;
use std::path::Path;
use std::sync::Arc;

use serde_json::json;
use sha2::{Digest, Sha256};
use voice::decode::{MAX_FILE_BYTES, REFERENCE_RATE};
use voice::reference::{CONSENT_TEXT, CONSENT_VERSION, CONSENT_WARNING};
use voice::wav::{self, Pcm};

use super::*;
use crate::studio::test_support::Scratch;
use crate::voice::dto::VoiceChoice;
use crate::voice::errors;

/// Samples a second, as a count.
const RATE: usize = REFERENCE_RATE as usize;

/// A tone standing in for speech: `seconds` of 220 Hz at a third of full scale.
fn tone(seconds: f64) -> Vec<i16> {
    let n = (seconds * RATE as f64).round() as usize;
    (0..n)
        .map(|i| ((i as f64 * 220.0 * TAU / RATE as f64).sin() * 0.33 * 32_767.0) as i16)
        .collect()
}

/// `seconds` of silence.
fn hush(seconds: f64) -> Vec<i16> {
    vec![0; (seconds * RATE as f64).round() as usize]
}

/// Sound holding `speech` seconds of speech: bursts of up to two seconds with half a second
/// of silence before, between and after them.
fn speech(speech: f64) -> Vec<i16> {
    let mut out = hush(0.5);
    let mut left = speech;
    while left > 1e-9 {
        let burst = left.min(2.0);
        out.extend(tone(burst));
        out.extend(hush(0.5));
        left -= burst;
    }
    out
}

/// A WAV file of `samples` at 24 kHz.
fn wav_of(samples: Vec<i16>) -> Vec<u8> {
    wav::write(&Pcm {
        rate: REFERENCE_RATE,
        samples,
    })
}

/// A 16-bit PCM WAV file of `channels` channels, whose header says its sound is `claimed`
/// bytes long.
fn raw_wav(channels: u16, rate: u32, data: &[u8], claimed: u32) -> Vec<u8> {
    let block = channels * 2;
    let mut out = b"RIFF".to_vec();
    out.extend(36u32.saturating_add(claimed).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(channels.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * u32::from(block)).to_le_bytes());
    out.extend(block.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(claimed.to_le_bytes());
    out.extend_from_slice(data);
    out
}

/// Two channels, each the other upside down: mixed into one, they are silence.
fn cancelling_wav(seconds: f64) -> Vec<u8> {
    let mut data = Vec::new();
    for sample in tone(seconds) {
        data.extend(sample.to_le_bytes());
        data.extend(sample.wrapping_neg().to_le_bytes());
    }
    raw_wav(2, REFERENCE_RATE, &data, data.len() as u32)
}

/// An M4A file's first boxes: the kind of file no decoder is built in for.
fn m4a() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(20u32.to_be_bytes());
    out.extend(b"ftypM4A ");
    out.extend(0u32.to_be_bytes());
    out.extend(b"M4A ");
    out.extend(1_008u32.to_be_bytes());
    out.extend(b"mdat");
    out.extend([7u8; 1_000]);
    out
}

fn text(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

fn part(file: usize, start: f64, end: f64) -> ReferencePart {
    ReferencePart { file, start, end }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Nothing of the person's is in the error: none of `private` in its words or its details.
fn assert_private(err: &AppError, private: &[&str]) {
    for shown in [&err.message, &err.next_step, &err.details] {
        for word in private {
            assert!(!shown.contains(word), "{shown:?} holds {word:?}");
        }
    }
}

/// What a test makes voices from: a folder of recordings, the Voice folder and a store.
struct Bench {
    recordings: Scratch,
    folder: Scratch,
    store: store::Store,
}

impl Bench {
    fn new() -> Self {
        Self {
            recordings: Scratch::new(),
            folder: Scratch::new(),
            store: store::Store::open_in_memory().unwrap(),
        }
    }

    /// A new voice called `name`, from a recording of six seconds of speech, with the
    /// consent of this version.
    fn new_voice(&self, name: &str) -> NewVoice {
        let path = self.recordings.write(
            &format!("rec-{}.wav", uuid::Uuid::new_v4()),
            &wav_of(speech(6.0)),
        );
        NewVoice {
            name: name.into(),
            language: None,
            transcript: None,
            paths: vec![text(&path)],
            parts: vec![part(0, 0.5, 2.5), part(0, 3.0, 5.0), part(0, 5.5, 7.5)],
            consent_version: Some(CONSENT_VERSION),
        }
    }

    async fn make(&self, name: &str) -> AppResult<Voice> {
        create(
            &self.store,
            self.folder.path(),
            self.folder.path(),
            self.new_voice(name),
        )
        .await
    }

    /// The folders under the Voice folder's `voices`, by name.
    fn voice_folders(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.folder.path().join("voices")) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

// ---- the statement and the list --------------------------------------------------------

#[test]
fn the_statement_is_the_voice_crates_word_for_word() {
    assert_eq!(
        consent(),
        Consent {
            version: CONSENT_VERSION,
            text: CONSENT_TEXT.into(),
            warning: CONSENT_WARNING.into(),
        }
    );
    // As the brief gives it.
    assert_eq!(
        serde_json::to_value(consent()).unwrap(),
        json!({
            "version": 1,
            "text": "This is my voice, or I have the speaker's permission to clone it. I won't use it to pretend to be someone or to deceive people.",
            "warning": "Cloning a public figure, or anyone who has not agreed, is not allowed."
        })
    );
}

#[tokio::test]
async fn the_voices_are_listed_newest_first_as_they_were_made() {
    let bench = Bench::new();
    assert!(voices(&bench.store).await.unwrap().is_empty());
    let mira = bench.make("Mira").await.unwrap();
    let tom = bench.make("Tom").await.unwrap();
    assert_eq!(voices(&bench.store).await.unwrap(), [tom, mira]);
}

// ---- reading the recordings ------------------------------------------------------------

/// 0.3.0 (Task RW2, R2-07): an Ogg file that can't be read may hold Opus sound (phone and chat
/// voice notes do), which is not read: it says so and names the kinds that are, not only that
/// it may be damaged. An Opus file says Opus is not read. The kinds read are OGG (Vorbis).
#[tokio::test]
async fn an_ogg_file_that_cannot_be_read_says_it_may_be_opus() {
    let dir = Scratch::new();
    let words = b"not sound at all, only words. ".repeat(200);
    let paths = [
        dir.write("voice-note.ogg", &words),
        dir.write("voice-note.OGA", &words),
        dir.write("voice-note.opus", &words),
        dir.write("other.txt", &words),
    ];
    let paths: Vec<String> = paths.iter().map(|p| text(p)).collect();
    let analysis = analyze(&paths).await;
    let errors: Vec<Option<&str>> = analysis.files.iter().map(|f| f.error.as_deref()).collect();
    let ogg = "This file can't be read. It may be damaged, or its sound may be Opus, which isn't read. Use MP3, WAV or FLAC.";
    assert_eq!(
        errors,
        [
            Some(ogg),
            Some(ogg),
            Some("Opus files can't be read. Use MP3, WAV, FLAC or OGG (Vorbis)."),
            Some("This kind of file can't be read. Use MP3, WAV, FLAC or OGG (Vorbis)."),
        ]
    );
}

#[tokio::test]
async fn each_file_is_named_by_its_name_alone_and_one_that_cannot_be_used_says_why() {
    let dir = Scratch::new();
    let paths = [
        dir.write("memo.m4a", &m4a()),
        dir.write("mira-reading.wav", &wav_of(speech(8.0))),
        dir.write("broken.mp3", &b"not sound at all, only words. ".repeat(200)),
        dir.write("silent.wav", &wav_of(hush(3.0))),
        dir.write("cancelled.wav", &cancelling_wav(3.0)),
        dir.write("short.wav", &wav_of(tone(0.5))),
        dir.path().join("gone.wav"),
        dir.path().to_path_buf(),
    ];
    let paths: Vec<String> = paths.iter().map(|p| text(p)).collect();
    let analysis = analyze(&paths).await;

    let folder = text(dir.path());
    let names: Vec<&str> = analysis.files.iter().map(|f| f.name.as_str()).collect();
    let folder_name = dir.path().file_name().unwrap().to_str().unwrap();
    assert_eq!(
        names,
        [
            "memo.m4a",
            "mira-reading.wav",
            "broken.mp3",
            "silent.wav",
            "cancelled.wav",
            "short.wav",
            "gone.wav",
            folder_name,
        ]
    );
    for (n, file) in analysis.files.iter().enumerate() {
        assert_eq!(file.index, n);
        assert!(!file.name.contains(&folder), "{:?}", file);
    }
    let errors: Vec<Option<&str>> = analysis.files.iter().map(|f| f.error.as_deref()).collect();
    assert_eq!(
        errors,
        [
            Some("This kind of file can't be read. Use MP3, WAV, FLAC or OGG (Vorbis)."),
            None,
            Some(errors::FILE_DAMAGED),
            Some("There's no usable sound in this file."),
            Some("There's no usable sound in this file."),
            Some(errors::FILE_TOO_SHORT),
            Some(errors::FILE_MISSING),
            Some(errors::FILE_MISSING),
        ]
    );

    // The file that was read: its length and its shape.
    let read = &analysis.files[1];
    assert!((read.seconds - 10.5).abs() < 0.01, "{}", read.seconds);
    assert_eq!(read.peaks.len(), 1_000);
    assert!(read.peaks.iter().all(|p| (0.0..=1.0).contains(p)));
    let loudest = read.peaks.iter().fold(0f32, |a, b| a.max(*b));
    assert!((loudest - 0.33).abs() < 0.01, "{loudest}");
    // Those that cannot be used have no length and no shape.
    for file in analysis.files.iter().filter(|f| f.error.is_some()) {
        assert_eq!((file.seconds, file.peaks.len()), (0.0, 0), "{file:?}");
    }

    // The speech is found in the file that was read, numbered as it was given.
    assert!(!analysis.picked.is_empty());
    for p in &analysis.picked {
        assert_eq!(p.file, 1, "{p:?}");
        assert!(
            0.0 <= p.start && p.start < p.end && p.end <= read.seconds,
            "{p:?}"
        );
    }
    let picked: f64 = analysis.picked.iter().map(|p| p.end - p.start).sum();
    assert!((picked - 8.0).abs() < 0.1, "{picked}");
    assert!(
        (analysis.speech_seconds - 8.0).abs() < 0.1,
        "{}",
        analysis.speech_seconds
    );
    assert_eq!(analysis.problem, None);
}

#[tokio::test]
async fn a_file_over_a_limit_reads_that_limit() {
    let dir = Scratch::new();
    // Larger than 500 MiB (524 MB, as the app says sizes) on disk (a sparse file: it takes no
    // room).
    let big = dir.path().join("big.wav");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(MAX_FILE_BYTES + 1)
        .unwrap();
    // 30 minutes and one sample by its header; two seconds in truth.
    let data: Vec<u8> = (0..16_000)
        .flat_map(|i| (((i % 20) as i16 - 10) * 800).to_le_bytes())
        .collect();
    let long = dir.write(
        "long.wav",
        &raw_wav(1, 8_000, &data, (1_800 * 8_000 + 1) * 2),
    );
    let analysis = analyze(&[text(&big), text(&long)]).await;
    let errors: Vec<Option<&str>> = analysis.files.iter().map(|f| f.error.as_deref()).collect();
    assert_eq!(
        errors,
        [
            Some("This file is larger than 524 MB. Use a smaller one."),
            Some("This file is longer than 30 minutes. Use a shorter one."),
        ]
    );
}

#[tokio::test]
async fn files_that_together_pass_the_longest_total_are_not_all_kept() {
    let dir = Scratch::new();
    // 8 seconds and 5.5 seconds long, with a limit of 10 seconds in all.
    let first = dir.write("first.wav", &wav_of(speech(6.0)));
    let second = dir.write("second.wav", &wav_of(speech(4.0)));
    let analysis = analyze_within(&[text(&first), text(&second)], 10.0).await;
    assert_eq!(analysis.files[0].error, None);
    assert_eq!(
        analysis.files[1].error.as_deref(),
        Some(errors::FILE_OVER_TOTAL)
    );
    assert!((analysis.speech_seconds - 6.0).abs() < 0.1);
    assert!(analysis.picked.iter().all(|p| p.file == 0));
}

/// A decoder that counts the files it reads, and reads them as the app does.
fn counting_decoder() -> (
    Arc<std::sync::atomic::AtomicUsize>,
    impl Fn(&Path) -> Result<decode::Decoded, DecodeError> + Clone + Send + 'static,
) {
    let read = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = read.clone();
    let decoder = move |path: &Path| {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        decode::decode_file(path)
    };
    (read, decoder)
}

/// Review round 3 (R3-12): once the files kept reach the longest total, the files after them
/// are over the total without being read: a folder of long interviews is not decoded in full
/// to keep its first 30 minutes.
#[tokio::test]
async fn files_after_the_longest_total_is_reached_are_not_read() {
    let dir = Scratch::new();
    // Four files of 8 seconds, with a limit of 16 seconds in all.
    let paths: Vec<String> = ["a", "b", "c", "d"]
        .iter()
        .map(|name| text(&dir.write(&format!("{name}.wav"), &wav_of(speech(6.0)))))
        .collect();
    let (read, decoder) = counting_decoder();
    let analysis = analyze_with(&paths, 16.0, kept_apart(), decoder).await;
    let errors: Vec<Option<&str>> = analysis.files.iter().map(|f| f.error.as_deref()).collect();
    assert_eq!(
        errors,
        [
            None,
            None,
            Some(errors::FILE_OVER_TOTAL),
            Some(errors::FILE_OVER_TOTAL)
        ]
    );
    assert_eq!(read.load(std::sync::atomic::Ordering::SeqCst), 2);
}

/// Review round 3 (R3-12): what a file gave is kept by its path, size and modified time, so
/// the list analysed again (as *Make a voice* does when a file is added) reads only the files
/// that are new or changed, and answers the same.
#[tokio::test]
async fn analysing_the_files_again_reads_only_those_new_or_changed() {
    let dir = Scratch::new();
    let a = text(&dir.write("a.wav", &wav_of(speech(6.0))));
    let b = text(&dir.write("b.wav", &wav_of(speech(6.0))));
    let broken = text(&dir.write("broken.wav", b"RIFF not really a WAV file"));
    let (read, decoder) = counting_decoder();
    let reads = || read.load(std::sync::atomic::Ordering::SeqCst);
    let analysed = kept_apart();
    let list = vec![a.clone(), b.clone(), broken.clone()];

    let first = analyze_with(&list, MAX_TOTAL_SECONDS, analysed, decoder.clone()).await;
    assert_eq!(reads(), 3);
    let again = analyze_with(&list, MAX_TOTAL_SECONDS, analysed, decoder.clone()).await;
    assert_eq!(reads(), 3, "nothing changed, nothing is read");
    assert_eq!(again, first);
    assert_eq!(again.files[2].error.as_deref(), Some(errors::FILE_DAMAGED));

    // A file added: only it is read.
    let c = text(&dir.write("c.wav", &wav_of(speech(4.0))));
    let mut longer = list.clone();
    longer.push(c);
    let added = analyze_with(&longer, MAX_TOTAL_SECONDS, analysed, decoder.clone()).await;
    assert_eq!(reads(), 4);
    assert_eq!(added.files.len(), 4);
    assert_eq!(added.files[3].error, None);

    // A file changed on the disk: it is read again, and answers as it is now.
    dir.write("b.wav", &wav_of(speech(2.0)));
    let changed = analyze_with(&longer, MAX_TOTAL_SECONDS, analysed, decoder.clone()).await;
    assert_eq!(reads(), 5);
    assert!(
        (changed.files[1].seconds - 3.0).abs() < 0.01,
        "{}",
        changed.files[1].seconds
    );
}

/// What the analyses of one test keep, apart from the app's and the other tests'. It lives as
/// long as the test's process, as the app's does: a wait for it to go unused outlives a call.
fn kept_apart() -> &'static std::sync::Mutex<Analysed> {
    Box::leak(Box::new(std::sync::Mutex::new(Analysed::default())))
}

/// Task RW4 (S-1): once *Make a voice* closes without a voice saved, the sound its analysis
/// kept (up to 30 minutes of a person's recordings, about 170 MB) is let go at once, so the
/// files are read again the next time instead of staying in memory until the app quits.
#[tokio::test]
async fn closing_make_a_voice_lets_go_of_the_sound_its_analysis_kept() {
    let dir = Scratch::new();
    let list = vec![
        text(&dir.write("a.wav", &wav_of(speech(6.0)))),
        text(&dir.write("b.wav", &wav_of(speech(6.0)))),
    ];
    let (read, decoder) = counting_decoder();
    let reads = || read.load(std::sync::atomic::Ordering::SeqCst);
    let analysed = kept_apart();
    let first = analyze_with(&list, MAX_TOTAL_SECONDS, analysed, decoder.clone()).await;
    analyze_with(&list, MAX_TOTAL_SECONDS, analysed, decoder.clone()).await;
    assert_eq!(reads(), 2, "kept while the dialog is open");

    forget(analysed);
    let again = analyze_with(&list, MAX_TOTAL_SECONDS, analysed, decoder.clone()).await;
    assert_eq!(reads(), 4, "nothing was kept after the close");
    assert_eq!(again, first);
}

/// Task RW4 (S-1): an analysis still reading when *Make a voice* closes keeps nothing once it
/// ends, so a close in the middle of a long read does not leave its sound behind.
#[tokio::test]
async fn an_analysis_still_reading_when_make_a_voice_closes_keeps_nothing() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::time::Duration;

    let dir = Scratch::new();
    let list = vec![text(&dir.write("a.wav", &wav_of(speech(6.0))))];
    let read = Arc::new(AtomicUsize::new(0));
    let (go, wait) = mpsc::channel::<()>();
    let wait = Arc::new(std::sync::Mutex::new(wait));
    let (began, mut first_began) = tokio::sync::mpsc::unbounded_channel();
    // The first read says it began and waits for `go`; the others read at once.
    let decoder = {
        let read = read.clone();
        move |path: &Path| {
            if read.fetch_add(1, Ordering::SeqCst) == 0 {
                let _ = began.send(());
                let _ = wait.lock().unwrap().recv_timeout(Duration::from_secs(20));
            }
            decode::decode_file(path)
        }
    };
    let analysed = kept_apart();
    let running = tokio::spawn({
        let (list, decoder) = (list.clone(), decoder.clone());
        async move { analyze_with(&list, MAX_TOTAL_SECONDS, analysed, decoder).await }
    });
    tokio::time::timeout(Duration::from_secs(30), first_began.recv())
        .await
        .expect("the read began");
    // The dialog closes while the file is read.
    forget(analysed);
    go.send(()).unwrap();
    assert_eq!(running.await.unwrap().files[0].error, None);

    analyze_with(&list, MAX_TOTAL_SECONDS, analysed, decoder).await;
    assert_eq!(
        read.load(Ordering::SeqCst),
        2,
        "the closed dialog's read was kept"
    );
}

/// Task RW4 (S-1): the sound an analysis kept is let go on its own after ten minutes unused,
/// so a webview that crashed with *Make a voice* open does not keep it until the app quits.
/// Each analysis counts as a use.
#[tokio::test(start_paused = true)]
async fn the_sound_an_analysis_kept_is_let_go_after_ten_minutes_unused() {
    use std::time::Duration;

    /// Waits `minutes` on the test's clock, and lets what waited for it run.
    async fn wait(minutes: f64) {
        tokio::time::sleep(Duration::from_secs_f64(minutes * 60.0)).await;
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
    }

    let dir = Scratch::new();
    let list = vec![text(&dir.write("a.wav", &wav_of(speech(6.0))))];
    let (read, decoder) = counting_decoder();
    let reads = || read.load(std::sync::atomic::Ordering::SeqCst);
    let analysed = kept_apart();
    analyze_with(&list, MAX_TOTAL_SECONDS, analysed, decoder.clone()).await;
    assert_eq!(reads(), 1);
    // Used again within ten minutes each time: kept, 18 minutes after the first read.
    wait(9.0).await;
    analyze_with(&list, MAX_TOTAL_SECONDS, analysed, decoder.clone()).await;
    wait(9.0).await;
    analyze_with(&list, MAX_TOTAL_SECONDS, analysed, decoder.clone()).await;
    assert_eq!(reads(), 1, "let go while it was being used");
    // Then ten minutes unused: let go.
    wait(10.05).await;
    analyze_with(&list, MAX_TOTAL_SECONDS, analysed, decoder.clone()).await;
    assert_eq!(reads(), 2, "kept after ten minutes unused");
}

#[tokio::test]
async fn the_problem_is_set_only_when_the_speech_in_all_the_files_is_under_five_seconds() {
    let dir = Scratch::new();
    let four = dir.write("four.wav", &wav_of(speech(4.0)));
    let three = dir.write("three.wav", &wav_of(speech(3.0)));
    let seven = dir.write("seven.wav", &wav_of(speech(7.0)));
    let broken = dir.write("broken.flac", b"not sound");

    let analysis = analyze(&[text(&four)]).await;
    assert_eq!(analysis.problem.as_deref(), Some(errors::TOO_LITTLE_SPEECH));
    assert_eq!(
        analysis.problem.as_deref(),
        Some("The files need at least 5 seconds of speech in all.")
    );
    // Two files that hold enough together.
    assert_eq!(analyze(&[text(&four), text(&three)]).await.problem, None);
    // Under 10 seconds is not a problem: the dialog gives its own hint.
    let seven = analyze(&[text(&seven)]).await;
    assert_eq!(seven.problem, None);
    assert!((seven.speech_seconds - 7.0).abs() < 0.1);
    // No file that can be used.
    assert_eq!(
        analyze(&[text(&broken)]).await.problem.as_deref(),
        Some(errors::TOO_LITTLE_SPEECH)
    );
}

// ---- the reference ---------------------------------------------------------------------

#[tokio::test]
async fn the_preview_is_the_reference_with_its_label_at_24_khz_in_one_channel() {
    let dir = Scratch::new();
    let a = dir.write("a.wav", &wav_of(speech(6.0)));
    let b = dir.write("b.wav", &wav_of(speech(4.0)));
    let bytes = preview(
        &[text(&a), text(&b)],
        &[part(0, 0.5, 2.5), part(1, 3.0, 5.0), part(0, 5.5, 7.5)],
    )
    .await
    .unwrap();
    assert_eq!(
        wav::label(&bytes),
        Some((wav::SOFTWARE.to_owned(), wav::AI_COMMENT.to_owned()))
    );
    // One channel, 16 bits, 24 kHz (the `fmt ` chunk comes first).
    assert_eq!(&bytes[12..16], b"fmt ");
    assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 1);
    assert_eq!(
        u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]),
        24_000
    );
    assert_eq!(u16::from_le_bytes([bytes[34], bytes[35]]), 16);
    // Three parts of two seconds and two gaps.
    let pcm = wav::parse(&bytes).unwrap();
    let seconds = pcm.samples.len() as f64 / RATE as f64;
    assert!((seconds - 6.4).abs() < 0.05, "{seconds}");
}

#[tokio::test]
async fn a_reference_under_five_seconds_or_over_fifteen_is_refused_in_plain_words() {
    let dir = Scratch::new();
    let long = dir.write("long.wav", &wav_of(speech(20.0)));
    let little = dir.write("little.wav", &{
        let mut s = tone(1.0);
        s.extend(hush(10.0));
        wav_of(s)
    });
    let paths = [text(&long)];

    let short = preview(&paths, &[part(0, 0.5, 2.5), part(0, 3.0, 5.0)])
        .await
        .unwrap_err();
    assert_eq!(short.code, "voice_audio_too_short");
    assert_eq!(short.message, "Pick at least 5 seconds of speech.");
    assert!(!short.next_step.is_empty());

    let over = preview(&paths, &[part(0, 0.5, 16.5)]).await.unwrap_err();
    assert_eq!(over.message, "Pick at most 15 seconds of speech.");
    assert!(!over.next_step.is_empty());

    // Six seconds picked, but five of them silence: what the engine would hear is too short.
    let mostly_silence = preview(&[text(&little)], &[part(0, 0.0, 6.0)])
        .await
        .unwrap_err();
    assert_eq!(mostly_silence.code, "voice_audio_too_short");

    // More parts than a reference holds.
    let many: Vec<ReferencePart> = (0..16)
        .map(|n| part(0, 0.5 + n as f64, 1.0 + n as f64))
        .collect();
    let too_many = preview(&paths, &many).await.unwrap_err();
    assert_eq!(too_many.message, "Pick at most 15 parts.");

    // Exactly 5 and exactly 15 seconds are kept.
    assert!(
        preview(&paths, &[part(0, 0.5, 2.5), part(0, 3.0, 6.0)])
            .await
            .is_ok()
    );
    assert!(preview(&paths, &[part(0, 0.5, 15.5)]).await.is_ok());
}

/// 0.3.0 (Task RW3, R3-03): *Choose the clip* counts what the reference keeps, which the
/// backend tells it: the parts with the silence at the reference's two ends trimmed, without
/// the gaps between them. A pick of 5.0 seconds that starts in the quiet before the first
/// word keeps less.
#[tokio::test]
async fn the_measure_of_the_parts_is_what_the_reference_keeps_without_the_quiet_at_its_ends() {
    let dir = Scratch::new();
    // Two seconds of speech from 0.5, 3.0, 5.5, ... with half a second of silence between.
    let long = dir.write("long.wav", &wav_of(speech(20.0)));
    let paths = [text(&long)];

    // 5.0 s picked, 0.4 s of it before the first word.
    let kept = measure(&paths, &[part(0, 0.1, 2.5), part(0, 3.0, 5.6)])
        .await
        .unwrap();
    assert!((kept - 4.6).abs() < 0.03, "{kept}");
    // Parts of speech keep all of it, and the silence inside a part is kept.
    let kept = measure(&paths, &[part(0, 0.5, 7.5)]).await.unwrap();
    assert!((kept - 7.0).abs() < 0.03, "{kept}");
    // Silence alone, and no parts, keep nothing.
    assert_eq!(measure(&paths, &[part(0, 2.6, 2.9)]).await.unwrap(), 0.0);
    assert_eq!(measure(&paths, &[]).await.unwrap(), 0.0);

    // The same as the preview: too many parts, and a file that cannot be read now.
    let many: Vec<ReferencePart> = (0..16)
        .map(|n| part(0, 0.5 + n as f64, 1.0 + n as f64))
        .collect();
    assert_eq!(
        measure(&paths, &many).await.unwrap_err().message,
        "Pick at most 15 parts."
    );
    let gone = dir.path().join("mira-private.wav");
    let err = measure(&[text(&gone)], &[part(0, 0.5, 8.0)])
        .await
        .unwrap_err();
    assert_eq!(err.code, "voice_audio_unreadable");
    assert_private(&err, &["mira-private", &text(dir.path())]);

    // Read by the analysis first, it measures the same.
    let analysis = analyze(&paths).await;
    assert!(analysis.files[0].error.is_none());
    let again = measure(&paths, &[part(0, 0.1, 2.5), part(0, 3.0, 5.6)])
        .await
        .unwrap();
    assert!((again - 4.6).abs() < 0.03, "{again}");
}

/// 0.3.0 (Task RW3, R3-03): Next goes by the measure, so what it lets through, the preview
/// (and the voice) makes, and what it holds back, the preview refuses.
#[tokio::test]
async fn what_the_measure_lets_through_the_preview_makes_and_what_it_holds_back_it_refuses() {
    let dir = Scratch::new();
    let long = dir.write("long.wav", &wav_of(speech(20.0)));
    let paths = [text(&long)];
    for parts in [
        // 5.0 s picked, 4.6 s kept.
        vec![part(0, 0.1, 2.5), part(0, 3.0, 5.6)],
        // 5.5 s picked, 5.1 s kept.
        vec![part(0, 0.1, 2.5), part(0, 3.0, 6.1)],
        // Exactly 5 s.
        vec![part(0, 0.5, 2.5), part(0, 3.0, 6.0)],
        // 15.4 s picked, 14.5 s kept.
        vec![part(0, 0.0, 15.4)],
        // 16 s kept.
        vec![part(0, 0.5, 16.5)],
    ] {
        let kept = measure(&paths, &parts).await.unwrap();
        let within = (MIN_REFERENCE_SECONDS - LENGTH_SLACK..=MAX_REFERENCE_SECONDS + LENGTH_SLACK)
            .contains(&kept);
        let made = preview(&paths, &parts).await;
        assert_eq!(made.is_ok(), within, "kept {kept}: {:?}", made.err());
    }
}

#[tokio::test]
async fn a_recording_that_cannot_be_read_now_is_refused_without_its_name() {
    let dir = Scratch::new();
    let gone = dir.path().join("mira-private.wav");
    let err = preview(&[text(&gone)], &[part(0, 0.5, 8.0)])
        .await
        .unwrap_err();
    assert_eq!(err.code, "voice_audio_unreadable");
    assert_private(&err, &["mira-private", &text(dir.path())]);
}

/// 0.3.0 (Task RW2, R2-28): a recording swapped for a named pipe when the voice is made is
/// refused at once, before it is hashed: opening a pipe would wait for a writer, and every
/// later analysis, preview and voice would wait behind it.
#[cfg(unix)]
#[tokio::test]
async fn a_recording_that_became_a_pipe_is_refused_without_waiting() {
    let dir = Scratch::new();
    let pipe = dir.path().join("mira-pipe.wav");
    // Through the app's spawn helper, as every child process is (`clippy.toml`).
    let mkfifo = runtime::spawn::resolve_program("mkfifo", std::env::var_os("PATH").as_deref())
        .expect("mkfifo");
    let spec = runtime::spawn::SpawnSpec::new(mkfifo, dir.path()).arg(pipe.as_os_str());
    let made = runtime::spawn::spawn(spec).unwrap().wait().await.unwrap();
    assert!(made.success());
    let paths = [text(&pipe)];
    let parts = [part(0, 0.5, 6.5)];
    let answer = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        make_reference(&paths, &parts, true, MAX_TOTAL_SECONDS),
    )
    .await;
    let Ok(answer) = answer else {
        // Let the reader that waits go, so nothing after this test waits behind it.
        drop(std::fs::OpenOptions::new().write(true).open(&pipe));
        panic!("making the voice waited for the pipe");
    };
    let Err(err) = answer else {
        panic!("a pipe was made into a reference");
    };
    assert_eq!(err.code, "voice_audio_unreadable");
    assert_private(&err, &["mira-pipe", &text(dir.path())]);
}

#[tokio::test]
async fn parts_in_files_that_together_pass_the_longest_total_are_refused() {
    let dir = Scratch::new();
    // 8 seconds and 5.5 seconds long, with a limit of 10 seconds in all: the files may have
    // grown since they were read, or come from somewhere other than the analysis.
    let one = dir.write("mira-one.wav", &wav_of(speech(6.0)));
    let two = dir.write("mira-two.wav", &wav_of(speech(4.0)));
    let paths = [text(&one), text(&two)];
    let parts = [part(0, 0.5, 2.5), part(0, 3.0, 5.0), part(1, 0.5, 2.5)];
    let Err(err) = make_reference(&paths, &parts, false, 10.0).await else {
        panic!("the parts were made into a reference");
    };
    assert_eq!(err.code, "voice_audio_too_long");
    assert_eq!(
        err.message,
        "The recordings come to more than 30 minutes in all."
    );
    assert!(!err.next_step.is_empty());
    assert_private(&err, &["mira-one", "mira-two", &text(dir.path())]);
    // Within the limit they are.
    assert!(make_reference(&paths, &parts, false, 14.0).await.is_ok());
}

// ---- making a voice --------------------------------------------------------------------

#[tokio::test]
async fn a_voice_is_made_from_the_parts_and_its_row_holds_no_path_and_no_file_name() {
    let bench = Bench::new();
    let a_bytes = wav_of(speech(6.0));
    let b_bytes = wav_of(speech(4.0));
    let a = bench.recordings.write("mira-reading.wav", &a_bytes);
    let unused = bench
        .recordings
        .write("mira-unused.wav", &wav_of(speech(3.0)));
    let b = bench.recordings.write("mira-second.wav", &b_bytes);
    let made = create(
        &bench.store,
        bench.folder.path(),
        bench.folder.path(),
        NewVoice {
            name: "  Mira  ".into(),
            language: Some("en".into()),
            transcript: Some("what she says in it".into()),
            paths: vec![text(&a), text(&unused), text(&b)],
            parts: vec![part(0, 0.5, 2.5), part(0, 3.0, 5.0), part(2, 0.5, 2.5)],
            consent_version: Some(CONSENT_VERSION),
        },
    )
    .await
    .unwrap();
    assert_eq!(made.name, "Mira");
    assert_eq!(made.language.as_deref(), Some("en"));
    // The words are accepted and not kept.
    assert_eq!(made.transcript, None);
    // Three parts of two seconds and two gaps.
    assert!((made.seconds - 6.4).abs() < 0.05, "{}", made.seconds);

    // The reference: where the clips read it, 24 kHz in one channel, with the AI label.
    let path = reference_path(bench.folder.path(), &made.id);
    assert_eq!(
        path,
        bench
            .folder
            .path()
            .join("voices")
            .join(&made.id)
            .join("reference.wav")
    );
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(
        wav::label(&bytes),
        Some((wav::SOFTWARE.to_owned(), wav::AI_COMMENT.to_owned()))
    );
    assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 1);
    assert_eq!(u16::from_le_bytes([bytes[34], bytes[35]]), 16);
    let pcm = wav::parse(&bytes).unwrap();
    assert_eq!(pcm.rate, 24_000);
    assert_eq!(pcm.samples.len() as f64 / RATE as f64, made.seconds);
    // Nothing else is left in its folder.
    let in_folder: Vec<String> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(in_folder, ["reference.wav"]);

    // The row: the consent, the reference's hash, and the sources by hash and length.
    let row = bench.store.voice(&made.id).await.unwrap().unwrap();
    assert_eq!(row.name, "Mira");
    assert_eq!(row.kind, "reference");
    assert_eq!(row.transcript, None);
    assert_eq!(row.consent_version, 1);
    assert_eq!(row.consent_text, CONSENT_TEXT);
    assert_eq!(row.consent_at, row.created_at);
    assert_eq!(row.created_at, made.created_at);
    assert_eq!(row.seconds, made.seconds);
    assert_eq!(row.reference_sha256, sha256_hex(&bytes));
    let sources: serde_json::Value = serde_json::from_str(&row.sources_json).unwrap();
    let sources = sources.as_array().unwrap();
    // The two files the parts are in, in the order given; not the one no part is in.
    assert_eq!(sources.len(), 2, "{sources:?}");
    for (source, (bytes, seconds)) in sources.iter().zip([(&a_bytes, 8.0), (&b_bytes, 5.5)]) {
        assert_eq!(source["sha256"], json!(sha256_hex(bytes)));
        assert_eq!(source["bytes"], json!(bytes.len()));
        let read = source["seconds"].as_f64().unwrap();
        assert!((read - seconds).abs() < 0.01, "{read}");
        let mut keys: Vec<&String> = source.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["bytes", "seconds", "sha256"]);
    }
    // No path and no file name anywhere in the row. The sources are put in as what they
    // hold, so the quotes of their JSON text are not read as backslashes.
    let mut whole = serde_json::to_value(&row).unwrap();
    whole["sources_json"] = serde_json::from_str(&row.sources_json).unwrap();
    let whole = whole.to_string();
    for private in [
        "mira-reading",
        "mira-second",
        "mira-unused",
        ".wav",
        "/",
        "\\",
    ] {
        assert!(!whole.contains(private), "{private} in {whole}");
    }
}

#[tokio::test]
async fn every_rule_of_a_name_is_kept_when_a_voice_is_made() {
    let bench = Bench::new();
    bench.make("Mira").await.unwrap();
    let long = "a".repeat(41);
    for (name, code, words) in [
        ("", "voice_name_invalid", "Give the voice a name."),
        ("   ", "voice_name_invalid", "Give the voice a name."),
        (
            long.as_str(),
            "voice_name_invalid",
            "A name can have at most 40 characters.",
        ),
        (
            "Mira: hello",
            "voice_name_invalid",
            "A name can't have a colon in it.",
        ),
        // The full-width colon ends a name in a "Name:" line too.
        (
            "Mi\u{ff1a}ra",
            "voice_name_invalid",
            "A name can't have a colon in it.",
        ),
        (
            "mira",
            "voice_name_taken",
            "You already have a voice with that name.",
        ),
        (
            " MIRA ",
            "voice_name_taken",
            "You already have a voice with that name.",
        ),
    ] {
        let err = bench.make(name).await.unwrap_err();
        assert_eq!(
            (err.code.as_str(), err.message.as_str()),
            (code, words),
            "{name:?}"
        );
        if !name.trim().is_empty() {
            assert_private(&err, &[name.trim()]);
        }
    }
    // Nothing was made by a refusal.
    assert_eq!(bench.store.voices().await.unwrap().len(), 1);
    assert_eq!(bench.voice_folders().len(), 1);

    // Forty characters, however many bytes they take, and spaces around them trimmed.
    let forty = "é".repeat(40);
    let made = bench.make(&format!("  {forty} ")).await.unwrap();
    assert_eq!(made.name, forty);
}

#[tokio::test]
async fn a_voice_is_made_only_with_the_statement_of_this_version() {
    let bench = Bench::new();
    for version in [None, Some(CONSENT_VERSION - 1), Some(CONSENT_VERSION + 1)] {
        let mut new = bench.new_voice("Mira");
        new.consent_version = version;
        let err = create(&bench.store, bench.folder.path(), bench.folder.path(), new)
            .await
            .unwrap_err();
        assert_eq!(err.code, "voice_consent_missing", "{version:?}");
        assert_eq!(
            err.message,
            "Confirm that you have the right to clone this voice."
        );
    }
    assert!(bench.store.voices().await.unwrap().is_empty());
    assert_eq!(bench.voice_folders(), Vec::<String>::new());
    assert!(bench.make("Mira").await.is_ok());
}

#[tokio::test]
async fn a_voice_whose_reference_is_refused_leaves_nothing_behind() {
    let bench = Bench::new();
    let mut short = bench.new_voice("Mira");
    short.parts.truncate(2);
    let err = create(
        &bench.store,
        bench.folder.path(),
        bench.folder.path(),
        short,
    )
    .await
    .unwrap_err();
    assert_eq!(err.code, "voice_audio_too_short");
    let mut gone = bench.new_voice("Mira");
    gone.paths = vec![text(&bench.recordings.path().join("gone.wav"))];
    let err = create(&bench.store, bench.folder.path(), bench.folder.path(), gone)
        .await
        .unwrap_err();
    assert_eq!(err.code, "voice_audio_unreadable");
    assert!(bench.store.voices().await.unwrap().is_empty());
    assert_eq!(bench.voice_folders(), Vec::<String>::new());
}

/// Review round 3 (R3-17): a Voice folder the person chose on a drive that is not connected
/// now is not made again on the disk the app runs from. The voice is refused with words that
/// say the Voice folder is not there, and nothing is saved or made.
#[tokio::test]
async fn a_voice_is_refused_when_the_chosen_voice_folder_is_not_there() {
    let bench = Bench::new();
    let drive = bench.folder.path().join("usb-stick-7");
    let chosen = drive.join("voice");
    let default = bench.folder.path().join("default");
    let err = create(&bench.store, &chosen, &default, bench.new_voice("Mira"))
        .await
        .unwrap_err();
    assert_eq!(err.code, errors::FOLDER_MISSING);
    assert_eq!(err.message, "The Voice folder is not there.");
    assert_private(&err, &["usb-stick-7", "Mira"]);
    assert!(bench.store.voices().await.unwrap().is_empty());
    assert!(!drive.exists() && !default.exists(), "nothing is made");
}

/// Review round 3 (R3-17): the default Voice folder is the app's own, so a voice made when it
/// is not there makes it.
#[tokio::test]
async fn a_voice_makes_the_default_voice_folder_when_it_is_not_there() {
    let bench = Bench::new();
    let default = bench.folder.path().join("default");
    let made = create(&bench.store, &default, &default, bench.new_voice("Mira"))
        .await
        .unwrap();
    assert!(
        default
            .join("voices")
            .join(&made.id)
            .join("reference.wav")
            .is_file()
    );
}

// ---- rename, delete and the reference ---------------------------------------------------

/// Review round 3 (R3-08): a name is kept in one Unicode form (NFC), so one typed with an
/// accent apart from its letter (as a macOS file name has it) is the same name: it is taken by
/// the same name typed the other way, and counts its characters as a person sees them.
#[tokio::test]
async fn a_name_is_kept_in_one_unicode_form_and_taken_however_its_accents_are_typed() {
    let bench = Bench::new();
    let made = bench.make("Jose\u{301}").await.unwrap();
    assert_eq!(made.name, "Jos\u{E9}");
    assert_eq!(
        bench.make("JOS\u{C9}").await.unwrap_err().code,
        "voice_name_taken"
    );
    // Forty letters with their accents typed apart are eighty characters, and forty once kept.
    let forty = "e\u{301}".repeat(40);
    let made = bench.make(&forty).await.unwrap();
    assert_eq!(made.name, "\u{E9}".repeat(40));
    let renamed = rename(&bench.store, &made.id, "Rene\u{301}e")
        .await
        .unwrap();
    assert_eq!(renamed.name, "Ren\u{E9}e");
}

#[tokio::test]
async fn a_rename_keeps_the_rules_of_a_name() {
    let bench = Bench::new();
    let mira = bench.make("Mira").await.unwrap();
    let tom = bench.make("Tom").await.unwrap();
    let long = "t".repeat(41);
    for (name, code) in [
        ("mira", "voice_name_taken"),
        ("To:m", "voice_name_invalid"),
        ("To\u{ff1a}m", "voice_name_invalid"),
        ("  ", "voice_name_invalid"),
        (long.as_str(), "voice_name_invalid"),
    ] {
        let err = rename(&bench.store, &tom.id, name).await.unwrap_err();
        assert_eq!(err.code, code, "{name:?}");
    }
    assert_eq!(
        bench.store.voice(&tom.id).await.unwrap().unwrap().name,
        "Tom"
    );

    // Its own name typed another way, and a new name trimmed.
    assert_eq!(
        rename(&bench.store, &mira.id, "MIRA").await.unwrap().name,
        "MIRA"
    );
    let renamed = rename(&bench.store, &tom.id, "  Tomas ").await.unwrap();
    assert_eq!(renamed.name, "Tomas");
    assert_eq!(
        (
            renamed.id.as_str(),
            renamed.seconds,
            renamed.created_at.as_str()
        ),
        (tom.id.as_str(), tom.seconds, tom.created_at.as_str())
    );
    assert_eq!(
        bench.store.voice(&tom.id).await.unwrap().unwrap().name,
        "Tomas"
    );
    // Its recording stays where it was.
    assert!(reference_path(bench.folder.path(), &tom.id).is_file());

    assert_eq!(
        rename(&bench.store, "no-such-voice", "Ann")
            .await
            .unwrap_err()
            .code,
        "not_found"
    );
}

#[tokio::test]
async fn delete_removes_the_voices_folder_and_row_and_a_clip_in_that_voice_keeps_its_sound() {
    let bench = Bench::new();
    let mira = bench.make("Mira").await.unwrap();
    let tom = bench.make("Tom").await.unwrap();
    // A clip spoken in Mira's voice, with its sound.
    let clip_file = "clips/2026-12/c1.wav";
    let clip_path = bench.folder.path().join(clip_file);
    std::fs::create_dir_all(clip_path.parent().unwrap()).unwrap();
    std::fs::write(&clip_path, wav_of(tone(1.0))).unwrap();
    bench
        .store
        .insert_voice_clip(store::VoiceClipRow {
            id: "c1".into(),
            text: "Mira: Where were you?".into(),
            model_id: None,
            model_name: "Chatterbox Turbo".into(),
            voice_label: "Mira".into(),
            voice_ids_json: json!([mira.id]).to_string(),
            seed: 7,
            rate: 24_000,
            seconds: 1.0,
            state: store::ClipState::Done,
            pieces_done: 1,
            pieces_total: 1,
            error_json: None,
            notes_json: "[]".into(),
            file: Some(clip_file.into()),
            created_at: "2026-12-03T10:00:00.000Z".into(),
        })
        .await
        .unwrap();

    delete(&bench.store, bench.folder.path(), &mira.id, || {})
        .await
        .unwrap();
    assert_eq!(bench.store.voice(&mira.id).await.unwrap(), None);
    assert!(!bench.folder.path().join("voices").join(&mira.id).exists());
    assert!(reference_path(bench.folder.path(), &tom.id).is_file());
    assert_eq!(voices(&bench.store).await.unwrap(), [tom]);
    // The clip is still listed, with its sound and the voice as it was recorded.
    let clip = bench.store.voice_clip("c1").await.unwrap().unwrap();
    assert_eq!(clip.voice_label, "Mira");
    assert_eq!(clip.file.as_deref(), Some(clip_file));
    assert!(clip_path.is_file());

    // A voice already gone is gone: nothing to do.
    delete(&bench.store, bench.folder.path(), &mira.id, || {})
        .await
        .unwrap();
    assert_eq!(
        reference(&bench.store, bench.folder.path(), &mira.id)
            .await
            .unwrap_err()
            .code,
        "not_found"
    );
}

/// Task RW1: a voice deleted while it is the saved default voice gives way to the model's own
/// default voice, so Read aloud, which speaks in the saved default, does not fail with "That
/// voice is no longer on this computer" for every reply. The webview is told (`changed`), so it
/// reads the preferences again. Deleting another voice leaves them as they are.
#[tokio::test]
async fn deleting_the_default_voice_puts_the_models_default_voice_in_its_place() {
    let bench = Bench::new();
    let mira = bench.make("Mira").await.unwrap();
    let tom = bench.make("Tom").await.unwrap();
    let mut saved = prefs::load(&bench.store).await;
    saved.default_model_id = Some("catalog:qwen".into());
    saved.default_voice = VoiceChoice::Own {
        voice_id: mira.id.clone(),
    };
    prefs::save(&bench.store, &saved).await.unwrap();
    let told = std::sync::atomic::AtomicUsize::new(0);
    let changed = || {
        told.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    };

    delete(&bench.store, bench.folder.path(), &tom.id, changed)
        .await
        .unwrap();
    assert_eq!(
        prefs::load(&bench.store).await,
        saved,
        "another voice: as they were"
    );
    assert_eq!(told.load(std::sync::atomic::Ordering::SeqCst), 0);

    delete(&bench.store, bench.folder.path(), &mira.id, changed)
        .await
        .unwrap();
    let now = prefs::load(&bench.store).await;
    assert_eq!(now.default_voice, VoiceChoice::Default);
    assert_eq!(
        now.default_model_id.as_deref(),
        Some("catalog:qwen"),
        "the model stays the default"
    );
    assert_eq!(told.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(bench.store.voice(&mira.id).await.unwrap(), None);
}

#[tokio::test]
async fn delete_leaves_a_file_the_person_put_in_a_voices_folder() {
    let bench = Bench::new();
    let mira = bench.make("Mira").await.unwrap();
    let own = bench
        .folder
        .path()
        .join("voices")
        .join(&mira.id)
        .join("notes.txt");
    std::fs::write(&own, "mine").unwrap();
    delete(&bench.store, bench.folder.path(), &mira.id, || {})
        .await
        .unwrap();
    assert_eq!(bench.store.voice(&mira.id).await.unwrap(), None);
    assert!(!reference_path(bench.folder.path(), &mira.id).exists());
    assert_eq!(std::fs::read_to_string(&own).unwrap(), "mine");
}

#[tokio::test]
async fn a_voices_reference_is_the_wav_that_was_saved() {
    let bench = Bench::new();
    let mira = bench.make("Mira").await.unwrap();
    let path = reference_path(bench.folder.path(), &mira.id);
    assert_eq!(
        reference(&bench.store, bench.folder.path(), &mira.id)
            .await
            .unwrap(),
        std::fs::read(&path).unwrap()
    );
    for id in ["no-such-voice", "../voices", ""] {
        let err = reference(&bench.store, bench.folder.path(), id)
            .await
            .unwrap_err();
        assert_eq!(err.code, "not_found", "{id:?}");
    }
    // Its file gone (the Voice folder changed, say): said in plain words.
    std::fs::remove_file(&path).unwrap();
    let err = reference(&bench.store, bench.folder.path(), &mira.id)
        .await
        .unwrap_err();
    assert_eq!(err.message, "This voice's recording can't be found.");
    assert_private(&err, &["Mira", &text(bench.folder.path())]);
}

// ---- Task FW1: a Voice folder that cannot sync a folder ------------------------------------

/// A Voice folder on a network share or a FUSE drive refuses to sync a folder. The reference
/// was synced and renamed by then, so the voice is saved all the same: the reference is
/// whole, under its own name, and nothing half written is left.
#[test]
fn a_folder_that_cannot_be_synced_still_keeps_the_written_reference() {
    let dir = Scratch::new();
    let home = dir
        .path()
        .join("voices")
        .join(uuid::Uuid::new_v4().to_string());
    let bytes = wav_of(speech(6.0));
    let written = write_reference_with(dir.path(), &home, &bytes, |_| {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "this folder cannot be synced",
        ))
    });
    assert!(written.is_ok(), "{written:?}");
    assert_eq!(std::fs::read(home.join(REFERENCE_FILE)).unwrap(), bytes);
    let names: Vec<String> = std::fs::read_dir(&home)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, [REFERENCE_FILE]);
}

/// The file's own sync is still required: a reference that could not be written whole is a
/// failure, and nothing of it is left.
#[test]
fn a_reference_that_cannot_be_written_is_a_failure_and_leaves_nothing() {
    let dir = Scratch::new();
    let home = dir
        .path()
        .join("voices")
        .join(uuid::Uuid::new_v4().to_string());
    // Something that is not a folder where the voice's folder goes.
    std::fs::create_dir_all(home.parent().unwrap()).unwrap();
    std::fs::write(&home, b"not a folder").unwrap();
    let written = write_reference_with(dir.path(), &home, &wav_of(speech(6.0)), |_| Ok(()));
    assert!(written.is_err());
    assert_eq!(std::fs::read(&home).unwrap(), b"not a folder");
}

// ---- Task M1: the decode turn and folders no voice owns ------------------------------------

/// A read dropped while its file is decoded (the dialog closed) keeps its turn until the
/// decode ends: the next read waits for it, and two decodes never run at once.
#[tokio::test]
async fn a_read_dropped_while_its_file_is_decoded_keeps_the_next_from_starting_beside_it() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    let at_once = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    // A decode that counts how many run at once, says it began, and waits for `go`.
    let decoder = |go: mpsc::Receiver<()>, began: tokio::sync::mpsc::UnboundedSender<()>| {
        let (at_once, most) = (at_once.clone(), most.clone());
        move |_: &Path| {
            let now = at_once.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            let _ = began.send(());
            let _ = go.recv_timeout(Duration::from_secs(20));
            at_once.fetch_sub(1, Ordering::SeqCst);
            Err(DecodeError::Unreadable)
        }
    };

    let (go_first, wait_first) = mpsc::channel();
    let (began_first, mut first_began) = tokio::sync::mpsc::unbounded_channel();
    let first = tokio::spawn(hear_with(
        "first.wav".into(),
        decoder(wait_first, began_first),
    ));
    tokio::time::timeout(Duration::from_secs(30), first_began.recv())
        .await
        .expect("the first decode began");
    // The call is dropped while its file is decoded.
    first.abort();
    let _ = first.await;

    let (go_second, wait_second) = mpsc::channel();
    go_second.send(()).unwrap();
    let (began_second, mut second_began) = tokio::sync::mpsc::unbounded_channel();
    let second = tokio::spawn(hear_with(
        "second.wav".into(),
        decoder(wait_second, began_second),
    ));
    let early = tokio::time::timeout(Duration::from_millis(300), second_began.recv()).await;
    assert!(early.is_err(), "the second decode began beside the first");
    go_first.send(()).unwrap();
    assert_eq!(second.await.unwrap().err(), Some(errors::FILE_MISSING));
    assert_eq!(most.load(Ordering::SeqCst), 1);
}

/// Review round 3 (R3-31): a recording that is there but cannot be opened says so, and what to
/// do, instead of calling a good recording damaged.
#[tokio::test]
async fn a_recording_that_cannot_be_opened_says_to_close_the_program_using_it() {
    let dir = Scratch::new();
    let held = dir.write("held-by-the-recorder.wav", &wav_of(speech(6.0)));
    let answer = hear_with(held, |_| Err(DecodeError::Unopenable)).await;
    assert_eq!(answer.err(), Some(errors::FILE_UNOPENABLE));
    assert_eq!(
        errors::FILE_UNOPENABLE,
        "This file can't be opened. Close the program using it, or copy it to this computer."
    );
    // One that went meanwhile is still called missing: the decoder says unreadable for a file
    // that is not found.
    let gone = dir.path().join("gone.wav");
    let answer = hear_with(gone.clone(), |_| Err(DecodeError::Unreadable)).await;
    assert_eq!(answer.err(), Some(errors::FILE_MISSING));
    // Task RW4 (S-2): one the decoder could not open is never called moved or deleted, even
    // when the app cannot see it either (a folder it may not enter looks the same).
    let answer = hear_with(gone, |_| Err(DecodeError::Unopenable)).await;
    assert_eq!(answer.err(), Some(errors::FILE_UNOPENABLE));
}

/// Task RW4 (S-2): a recording in a folder the app may not enter is there, so it is said to be
/// one that can't be opened, with what to do, not one that was moved or deleted. Skipped where
/// the folder's mode does not keep this process out (it runs as root).
#[cfg(unix)]
#[tokio::test]
async fn a_recording_in_a_folder_the_app_may_not_enter_is_called_not_openable() {
    use std::os::unix::fs::PermissionsExt;

    let dir = Scratch::new();
    let shut = dir.path().join("shut");
    std::fs::create_dir(&shut).unwrap();
    let path = shut.join("mira.wav");
    std::fs::write(&path, wav_of(speech(6.0))).unwrap();
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o000)).unwrap();
    let kept_out = std::fs::metadata(&path).is_err();
    let answer = if kept_out {
        Some(hear_with(path, decode::decode_file).await)
    } else {
        None
    };
    // Opened again before anything is checked, so the scratch folder can be removed.
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).unwrap();
    let Some(answer) = answer else {
        eprintln!("skipped: a folder of mode 000 does not keep this process out");
        return;
    };
    assert_eq!(answer.err(), Some(errors::FILE_UNOPENABLE));
}

/// At start-up a folder of `voices` that no voice owns (the app closed between writing a
/// reference and saving its row) is swept; a voice's folder, a folder whose name is no
/// voice's id and a file stay.
#[tokio::test]
async fn a_folder_no_voice_owns_is_swept_at_start_up_and_nothing_else() {
    let bench = Bench::new();
    let mira = bench.make("Mira").await.unwrap();
    let voices = bench.folder.path().join("voices");
    let orphan = voices.join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&orphan).unwrap();
    std::fs::write(orphan.join("reference.wav"), wav_of(speech(6.0))).unwrap();
    std::fs::write(orphan.join(".reference.wav.0123abcd.part"), b"half").unwrap();
    // Left by an app that closed a while ago.
    age(&orphan.join("reference.wav"), 11);
    age(&orphan.join(".reference.wav.0123abcd.part"), 11);
    std::fs::create_dir_all(voices.join("my notes")).unwrap();
    std::fs::write(voices.join("notes.txt"), "mine").unwrap();
    std::fs::write(voices.join(uuid::Uuid::new_v4().to_string()), "a file").unwrap();

    let swept = sweep_orphans(&bench.store, bench.folder.path()).await;
    assert_eq!(swept, 1);
    assert!(!orphan.exists());
    assert!(reference_path(bench.folder.path(), &mira.id).is_file());
    assert_eq!(
        bench.voice_folders().len(),
        4,
        "{:?}",
        bench.voice_folders()
    );
    assert_eq!(
        std::fs::read_to_string(voices.join("notes.txt")).unwrap(),
        "mine"
    );
    // Nothing to sweep, and no Voice folder at all: nothing happens.
    assert_eq!(sweep_orphans(&bench.store, bench.folder.path()).await, 0);
    let none = Scratch::new();
    assert_eq!(
        sweep_orphans(&bench.store, &none.path().join("voice")).await,
        0
    );
}

/// Marks the file at `path` as last changed `minutes` ago.
fn age(path: &Path, minutes: u64) {
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(minutes * 60);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(then)
        .unwrap();
}

/// Task FW1: a Voice folder may be shared by another install of the app (a synced or network
/// folder), which may be writing a voice's reference just now, before its own row is saved.
/// So at start-up a folder no voice owns is kept while its reference, or one half written,
/// changed in the last ten minutes; once older, it is swept.
#[tokio::test]
async fn a_folder_no_voice_owns_is_kept_while_its_reference_is_fresh() {
    let bench = Bench::new();
    let voices = bench.folder.path().join("voices");
    let folder = |files: &[&str]| {
        let home = voices.join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&home).unwrap();
        for file in files {
            std::fs::write(home.join(file), b"sound").unwrap();
        }
        home
    };
    let part = ".reference.wav.0123abcd.part";
    let written = folder(&["reference.wav"]);
    let writing = folder(&[part]);
    let both = folder(&["reference.wav", part]);
    age(&both.join("reference.wav"), 30);
    let old = folder(&["reference.wav", part]);
    age(&old.join("reference.wav"), 11);
    age(&old.join(part), 11);

    assert_eq!(sweep_orphans(&bench.store, bench.folder.path()).await, 1);
    assert!(!old.exists(), "ten minutes old: swept");
    assert!(
        written.join("reference.wav").is_file(),
        "a fresh reference stays"
    );
    assert!(
        writing.join(part).is_file(),
        "a reference being written stays"
    );
    assert!(
        both.join(part).is_file(),
        "a fresh part keeps an older reference"
    );

    // Ten minutes on, nothing changed: they are swept.
    age(&written.join("reference.wav"), 11);
    age(&writing.join(part), 11);
    age(&both.join(part), 11);
    assert_eq!(sweep_orphans(&bench.store, bench.folder.path()).await, 3);
    assert!(
        bench.voice_folders().is_empty(),
        "{:?}",
        bench.voice_folders()
    );
}

#[tokio::test]
async fn unowned_voice_folders_are_moved_aside_after_a_replacement() {
    let bench = Bench::new();
    let orphan_id = uuid::Uuid::new_v4().to_string();
    let home = bench.folder.path().join(VOICES_FOLDER).join(&orphan_id);
    std::fs::create_dir_all(&home).unwrap();
    let reference = home.join("reference.wav");
    std::fs::write(&reference, b"sound").unwrap();
    age(&reference, 15);

    let mode = crate::set_aside::SweepMode::SetAside("set-aside-20261216-091500".into());
    assert_eq!(
        sweep_orphans_with_mode(&bench.store, bench.folder.path(), &mode).await,
        1
    );
    assert!(!home.exists());
    assert!(
        bench
            .folder
            .path()
            .join("set-aside-20261216-091500")
            .join(VOICES_FOLDER)
            .join(&orphan_id)
            .join("reference.wav")
            .is_file()
    );
}
