//! What is done with the audio, before and after the engine.

use super::*;

#[test]
fn kinds_are_read_from_their_header() {
    assert_eq!(Kind::parse("pcm16k"), Some(Kind::Pcm16k));
    assert_eq!(Kind::parse("file"), Some(Kind::File));
    assert_eq!(Kind::parse("PCM16K"), None);
    assert_eq!(Kind::parse(""), None);
}

#[test]
fn bodies_too_large_or_empty_are_refused_before_any_work() {
    let most = max_bytes(Kind::Pcm16k) as usize;
    assert!(check_size(Kind::Pcm16k, most).is_ok());
    assert_eq!(
        check_size(Kind::Pcm16k, most + 1).unwrap_err().code,
        "dictate_too_long"
    );
    assert_eq!(
        check_size(Kind::File, MAX_FILE_BYTES as usize + 1)
            .unwrap_err()
            .code,
        "dictate_too_big"
    );
    assert!(check_size(Kind::File, MAX_FILE_BYTES as usize).is_ok());
    assert_eq!(
        check_size(Kind::Pcm16k, 0).unwrap_err().code,
        "dictate_nothing_heard"
    );
    // Five minutes of 16-bit sound at 16 kHz, and a second more.
    assert_eq!(max_bytes(Kind::Pcm16k), 301 * 16_000 * 2);
}

#[test]
fn a_recording_reads_as_samples() {
    let bytes = [0x00, 0x00, 0xff, 0x7f, 0x00, 0x80, 0x01];
    let samples = pcm_samples(&bytes);
    assert_eq!(samples.len(), 3, "the odd byte is left out");
    assert_eq!(samples[0], 0.0);
    assert!((samples[1] - 32767.0 / 32768.0).abs() < 1e-6);
    assert_eq!(samples[2], -1.0);
}

fn tone(seconds: f64, loudness: f32) -> Vec<f32> {
    let n = (seconds * f64::from(PCM_RATE)) as usize;
    (0..n)
        .map(|i| loudness * (i as f32 * 440.0 * std::f32::consts::TAU / PCM_RATE as f32).sin())
        .collect()
}

#[test]
fn silence_holds_no_words() {
    assert!(is_silent(&[]));
    assert!(is_silent(&vec![0.0; 16_000]));
    assert!(is_silent(&tone(1.0, 0.002)), "a hum");
    assert!(!is_silent(&tone(1.0, 0.2)), "a voice");
    let mut click = vec![0.0; 16_000];
    click[100] = 0.5;
    assert!(!is_silent(&click), "a loud moment counts");
}

#[test]
fn short_sound_is_one_piece() {
    let samples = tone(10.0, 0.2);
    assert_eq!(split(&samples, PCM_RATE), vec![0..samples.len()]);
    let breath = tone(0.1, 0.2);
    assert_eq!(
        split(&breath, PCM_RATE),
        vec![0..breath.len()],
        "the only piece is kept"
    );
    assert!(split(&[], PCM_RATE).is_empty());
}

#[test]
fn long_sound_is_cut_at_its_pauses_into_pieces_of_at_most_thirty_seconds() {
    let rate = PCM_RATE as usize;
    // 70 s of voice with a pause from 27.0 s to 27.5 s and from 55.0 s to 55.5 s.
    let mut samples = tone(70.0, 0.2);
    for pause in [
        27 * rate..27 * rate + rate / 2,
        55 * rate..55 * rate + rate / 2,
    ] {
        samples[pause].fill(0.0);
    }
    let pieces = split(&samples, PCM_RATE);
    assert_eq!(pieces.len(), 3, "{pieces:?}");
    let most = (PIECE_SECONDS * rate as f64) as usize;
    let mut next = 0;
    for piece in &pieces {
        assert_eq!(piece.start, next, "no gap and no overlap");
        assert!(piece.len() <= most);
        next = piece.end;
    }
    assert_eq!(next, samples.len());
    let first_cut = pieces[0].end as f64 / rate as f64;
    assert!(
        (27.0..=27.5).contains(&first_cut),
        "cut in the pause: {first_cut}"
    );
}

#[test]
fn sound_with_no_pause_is_still_cut_and_a_last_breath_is_dropped() {
    let rate = PCM_RATE as usize;
    let samples = tone(60.1, 0.2);
    let pieces = split(&samples, PCM_RATE);
    assert!(pieces.iter().all(|p| p.len() <= 30 * rate));
    assert!(pieces.len() >= 2);
    let covered: usize = pieces.iter().map(|p| p.len()).sum();
    assert!(covered <= samples.len());
    assert!(samples.len() - covered < (MIN_PIECE_SECONDS * rate as f64) as usize);
}

#[test]
fn a_piece_is_a_plain_wav() {
    let wav = wav16(&[0.0, 1.0, -1.0, 2.0], 16_000);
    assert_eq!(wav.len(), 44 + 8);
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 36 + 8);
    assert_eq!(&wav[8..16], b"WAVEfmt ");
    assert_eq!(u16::from_le_bytes([wav[20], wav[21]]), 1, "PCM");
    assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 1, "one channel");
    assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
    assert_eq!(u16::from_le_bytes([wav[34], wav[35]]), 16, "16-bit");
    assert_eq!(&wav[36..40], b"data");
    assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 8);
    let values: Vec<i16> = wav[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| i16::from_le_bytes(*p))
        .collect();
    assert_eq!(values, [0, 32767, -32767, 32767], "clamped");
    // The decoder reads it back.
    let back = voice::decode::decode_bytes(wav16(&tone(1.0, 0.2), 16_000), 1 << 20, 10.0);
    assert!(back.is_ok());
}

#[test]
fn a_piece_may_take_a_while_but_not_forever() {
    assert_eq!(piece_timeout(0.0), Duration::from_secs(60));
    assert_eq!(piece_timeout(30.0), Duration::from_secs(180));
    assert_eq!(piece_timeout(10_000.0), Duration::from_secs(600));
}

#[test]
fn the_texts_are_cleaned_and_joined() {
    let texts = [
        "language English<asr_text>Hello there.".to_owned(),
        "   ".to_owned(),
        "How  are\nyou?".to_owned(),
    ];
    assert_eq!(join(&texts), "Hello there. How are you?");
    assert_eq!(join(&[]), "");
}

#[test]
fn request_ids_are_short_and_plain() {
    assert!(valid_request_id("3f2a-77"));
    assert!(valid_request_id(&"a".repeat(64)));
    assert!(!valid_request_id(""));
    assert!(!valid_request_id(&"a".repeat(65)));
    assert!(!valid_request_id("a b"));
    assert!(!valid_request_id("../x"));
}

#[test]
fn a_cancel_reaches_its_request_and_is_forgotten_after() {
    let cancels = Cancels::default();
    let guard = cancels.register("one");
    let other = cancels.register("two");
    cancels.cancel("one");
    cancels.cancel("nobody");
    assert!(guard.token.is_cancelled());
    assert!(!other.token.is_cancelled());
    drop(guard);
    assert!(!cancels.0.lock().unwrap().contains_key("one"));
    assert!(cancels.0.lock().unwrap().contains_key("two"));
}

#[tokio::test]
async fn silence_and_odd_files_start_no_engine() {
    let (engine, servers) =
        super::super::engine::tests::engine_with(super::super::engine::tests::no_card());
    let model = super::super::engine::tests::model();
    let cancel = CancellationToken::new();
    let quiet = vec![0_u8; 16_000 * 2];
    let err = run(&engine, &model, Kind::Pcm16k, quiet, &cancel)
        .await
        .unwrap_err();
    assert_eq!(err.code, "dictate_nothing_heard");
    let err = run(&engine, &model, Kind::File, b"not audio".to_vec(), &cancel)
        .await
        .unwrap_err();
    assert_eq!(err.code, "dictate_bad_audio");
    assert!(servers.script.lock().unwrap().starts.is_empty());
}

#[tokio::test]
async fn a_recording_becomes_text() {
    let (engine, servers) =
        super::super::engine::tests::engine_with(super::super::engine::tests::no_card());
    let model = super::super::engine::tests::model();
    servers
        .script
        .lock()
        .unwrap()
        .answers
        .push_back(Ok("language English<asr_text>Hello  world".into()));
    let body: Vec<u8> = tone(2.0, 0.3)
        .iter()
        .flat_map(|s| ((s * 32767.0) as i16).to_le_bytes())
        .collect();
    let text = run(
        &engine,
        &model,
        Kind::Pcm16k,
        body,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(text, "Hello world");
}

/// The product code of the dictation module writes no file and logs no words.
#[test]
fn the_audio_and_the_words_never_reach_a_file_or_a_log() {
    let sources = [
        ("transcribe.rs", include_str!("transcribe.rs")),
        ("engine.rs", include_str!("engine.rs")),
        ("commands.rs", include_str!("commands.rs")),
        ("errors.rs", include_str!("errors.rs")),
    ];
    for (name, source) in sources {
        let product = &source[..source.find("#[cfg(test)]").unwrap_or(source.len())];
        for banned in [
            "fs::write",
            "File::create",
            "OpenOptions",
            "tempfile",
            "temp_dir",
        ] {
            assert!(!product.contains(banned), "{name} holds {banned}");
        }
        for line in product.lines().filter(|l| l.contains("tracing::")) {
            assert!(
                !line.contains("text") || line.contains('"'),
                "{name} may log words: {line}"
            );
        }
    }
}
