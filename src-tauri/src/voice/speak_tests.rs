//! Read aloud with a fake voice engine: the defaults, what is sent, what comes back, the
//! limit, cancel, and that nothing is kept.

use std::sync::Arc;

use voice::wav;

use super::*;
use crate::voice::clips::tests::{Answer, PIECE_SECONDS, RATE, Setup, reference_of, setup, soon};
use crate::voice::prefs::VoicePrefs;

fn reading(s: &Setup) -> Arc<Reading> {
    Arc::new(Reading::new(s.store.clone(), s.speaker.clone(), s.folder()))
}

/// Voice's settings with `model` and `voice` as the defaults.
async fn defaults(s: &Setup, model: Option<&str>, voice: VoiceChoice) {
    let saved = VoicePrefs {
        default_model_id: model.map(str::to_owned),
        default_voice: voice,
        ..VoicePrefs::default()
    };
    prefs::save(&s.store, &saved).await.unwrap();
}

#[tokio::test]
async fn read_aloud_speaks_with_the_defaults_and_keeps_nothing() {
    let s = setup().await;
    defaults(
        &s,
        Some("kokoro"),
        VoiceChoice::BuiltIn {
            name: "am_adam".into(),
        },
    )
    .await;
    let reading = reading(&s);

    let bytes = reading
        .speak("r1", "Hello there. How are you?", None, None)
        .await
        .unwrap();

    let asked = s.speaker.asked();
    let inputs: Vec<&str> = asked.iter().map(|(_, r)| r.input.as_str()).collect();
    assert_eq!(inputs, ["Hello there.", "How are you?"]);
    for (model, request) in &asked {
        assert_eq!(model, "kokoro");
        assert_eq!(request.voice.as_deref(), Some("am_adam"));
        assert_eq!(request.seed, asked[0].1.seed);
    }
    // Both pieces, a quarter second apart, labelled.
    let pcm = wav::parse(&bytes).unwrap();
    assert_eq!(pcm.rate, RATE);
    let seconds = pcm.samples.len() as f64 / f64::from(RATE);
    assert!(
        (seconds - (2.0 * PIECE_SECONDS + 0.25)).abs() < 0.001,
        "{seconds}"
    );
    assert_eq!(
        wav::label(&bytes),
        Some((wav::SOFTWARE.to_owned(), wav::AI_COMMENT.to_owned()))
    );
    // Nothing is kept: no clip, no file.
    assert!(s.store.voice_clips(None, 0).await.unwrap().is_empty());
    assert!(!s.folder().join("clips").exists());
    assert!(!s.folder().join(".partial").exists());
}

#[tokio::test]
async fn a_model_or_voice_given_is_used_over_the_defaults() {
    let s = setup().await;
    defaults(&s, Some("kokoro"), VoiceChoice::Default).await;
    let reading = reading(&s);

    reading
        .speak("r1", "Hello.", Some("soprano"), None)
        .await
        .unwrap();
    let mira = VoiceChoice::Own {
        voice_id: "mira".into(),
    };
    // Names are words when reading aloud: "Mira:" is read as written, in the voice asked.
    reading
        .speak("r2", "Tom: Hello.", Some("chatterbox"), Some(&mira))
        .await
        .unwrap();

    let asked = s.speaker.asked();
    assert_eq!(asked[0].0, "soprano");
    assert_eq!(asked[0].1.voice, None);
    assert_eq!(asked[1].0, "chatterbox");
    assert_eq!(asked[1].1.input, "Tom: Hello.");
    assert_eq!(asked[1].1.speaker_ref_wav, Some(reference_of("mira")));
    assert_eq!(asked[1].1.speaker_ref_text, None);
    assert_eq!(asked[1].1.lang.as_deref(), Some("en"));
    assert!(asked[1].1.n_predict.is_some());
}

/// Task RW3 (R3-15): with no default model saved, or one that is gone, Read aloud speaks with the
/// first installed model (the one Voice's list shows first). Only with none installed, or a
/// model asked for that is not installed, does it say there is no model.
#[tokio::test]
async fn read_aloud_without_a_default_speaks_with_the_first_installed_model() {
    let s = setup().await;
    // Qwen3-TTS, listed first here, has no voices of its own: a default voice needs others.
    s.store.delete_voice_model("qwen").await.unwrap();
    let reading = reading(&s);
    let first = s.store.voice_models().await.unwrap()[0].id.clone();
    reading.speak("r1", "Hello.", None, None).await.unwrap();
    // The default was deleted (by hand: a delete clears it, Task RW1).
    defaults(&s, Some("deleted-model"), VoiceChoice::Default).await;
    reading.speak("r2", "Hello.", None, None).await.unwrap();
    let asked: Vec<String> = s.speaker.asked().into_iter().map(|(m, _)| m).collect();
    assert_eq!(asked, [first.clone(), first]);

    let asked_for = reading
        .speak("r3", "Hello.", Some("deleted-model"), None)
        .await
        .unwrap_err();
    assert_eq!(asked_for.code, "voice_no_model");
    for model in s.store.voice_models().await.unwrap() {
        s.store.delete_voice_model(&model.id).await.unwrap();
    }
    let none = reading.speak("r4", "Hello.", None, None).await.unwrap_err();
    assert_eq!(none.code, "voice_no_model");
}

/// The engine as a model's delete sees it here: it holds nothing.
struct HoldsNothing;

#[async_trait::async_trait]
impl crate::voice::models::HoldsModels for HoldsNothing {
    async fn stop_if_holding(&self, _id: &str) -> bool {
        false
    }
}

/// Task RW3 (R3-15): two models are installed and A is the saved default; the person picks B in
/// Voice (which leaves the default as it is) and deletes A. The delete takes A out of the
/// preferences (Task RW1), and Read aloud, asking for no model, speaks with B, not "no voice
/// model".
#[tokio::test]
async fn deleting_the_default_model_leaves_read_aloud_speaking_with_another() {
    let s = setup().await;
    s.store.delete_voice_model("qwen").await.unwrap();
    defaults(&s, Some("kokoro"), VoiceChoice::Default).await;
    crate::voice::models::delete(&s.store, &HoldsNothing, &s.folder(), "kokoro", || {})
        .await
        .unwrap();
    assert_eq!(prefs::load(&s.store).await.default_model_id, None);

    let reading = reading(&s);
    reading.speak("r1", "Hello.", None, None).await.unwrap();
    let left = s.store.voice_models().await.unwrap();
    assert!(left.iter().all(|m| m.id != "kokoro"));
    assert_eq!(s.speaker.asked()[0].0, left[0].id);
}

#[tokio::test]
async fn read_aloud_refuses_what_it_cannot_speak() {
    let s = setup().await;
    defaults(&s, Some("kokoro"), VoiceChoice::Default).await;
    let reading = reading(&s);

    let empty = reading.speak("r1", " \n ", None, None).await.unwrap_err();
    assert_eq!(empty.code, "voice_text_empty");
    let marks = reading.speak("r1", "***", None, None).await.unwrap_err();
    assert_eq!(marks.code, "voice_text_empty");
    let mira = VoiceChoice::Own {
        voice_id: "mira".into(),
    };
    let not_cloning = reading
        .speak("r1", "Hello.", None, Some(&mira))
        .await
        .unwrap_err();
    assert_eq!(not_cloning.code, "voice_not_cloning");
    let no_voice = reading
        .speak("r1", "Hello.", Some("qwen"), Some(&VoiceChoice::Default))
        .await
        .unwrap_err();
    assert_eq!(no_voice.code, "voice_needs_voice");
    assert!(s.speaker.asked().is_empty());
}

#[tokio::test]
async fn read_aloud_takes_at_most_two_thousand_characters() {
    let s = setup().await;
    defaults(&s, Some("kokoro"), VoiceChoice::Default).await;
    let reading = reading(&s);

    let sentence = "This sentence is read. ";
    let mut text = sentence.repeat(2000 / sentence.len() + 1);
    text.truncate(2000);
    assert_eq!(text.chars().count(), MAX_READ_CHARS);
    reading.speak("r1", &text, None, None).await.unwrap();
    assert!(s.speaker.asked().len() > 1, "the text was read in pieces");

    let too_long = format!("{text}a");
    let refused = reading
        .speak("r2", &too_long, None, None)
        .await
        .unwrap_err();
    assert_eq!(refused.code, "bad_request");
    assert_eq!(
        refused.message,
        "Read aloud takes up to 2,000 characters at a time."
    );
}

#[tokio::test]
async fn cancelling_a_read_aloud_request_ends_it_as_cancelled() {
    let s = setup().await;
    defaults(&s, Some("kokoro"), VoiceChoice::Default).await;
    let reading = reading(&s);
    s.speaker
        .answer([Answer::UntilCancelled, Answer::UntilCancelled]);

    let first = tokio::spawn({
        let reading = reading.clone();
        async move { reading.speak("r1", "One. Two.", None, None).await }
    });
    let second = tokio::spawn({
        let reading = reading.clone();
        async move { reading.speak("r2", "Three.", None, None).await }
    });
    s.speaker.until_asked(2).await;

    // Another id, or none being read, changes nothing.
    reading.cancel(Some("r9"));
    reading.cancel(Some("r1"));
    let cancelled = soon(first).await.unwrap().unwrap_err();
    assert_eq!(cancelled.code, "voice_cancelled");
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
    assert!(!second.is_finished(), "only the request asked is cancelled");
    // The first's second piece is never asked.
    assert_eq!(s.speaker.asked().len(), 2);

    reading.cancel(None);
    let cancelled = soon(second).await.unwrap().unwrap_err();
    assert_eq!(cancelled.code, "voice_cancelled");

    // A cancel does not outlive the request: the same id reads again.
    reading.speak("r1", "Again.", None, None).await.unwrap();
}

/// Task X1: the engine stopping while it speaks, a second time, has read aloud's own next step:
/// a reply is not "made again", it is read again. Its message and details are the engine's.
#[tokio::test]
async fn the_engine_stopping_while_reading_aloud_says_to_try_again() {
    let s = setup().await;
    defaults(&s, Some("kokoro"), VoiceChoice::Default).await;
    let reading = reading(&s);
    let stopped = errors::engine_stopped_speaking("the engine's last lines");
    s.speaker.answer([Answer::Fail(stopped.clone())]);

    let failed = reading.speak("r1", "Hello.", None, None).await.unwrap_err();

    assert_eq!(failed.code, stopped.code);
    assert_eq!(
        failed.message,
        "The voice engine stopped while it was speaking."
    );
    assert_eq!(
        failed.next_step,
        "Try again. If it keeps happening, try a smaller model."
    );
    assert_eq!(failed.details, "the engine's last lines");
}

/// A request read by a paired computer is cancelled as any other: what it waits for is dropped,
/// which closes the connection and ends the job there.
#[tokio::test]
async fn cancelling_a_request_read_elsewhere_drops_its_work() {
    let s = setup().await;
    let reading = reading(&s);
    let (held, dropped) = tokio::sync::oneshot::channel::<()>();
    let far = {
        let reading = reading.clone();
        tokio::spawn(async move {
            reading
                .while_wanted("r1", async move {
                    let _held = held;
                    std::future::pending::<AppResult<Vec<u8>>>().await
                })
                .await
        })
    };
    while reading.live().is_empty() {
        tokio::task::yield_now().await;
    }
    reading.cancel(Some("r9"));
    tokio::task::yield_now().await;
    assert!(!far.is_finished());
    reading.cancel(Some("r1"));
    let cancelled = soon(far).await.unwrap().unwrap_err();
    assert_eq!(cancelled.code, "voice_cancelled");
    assert!(soon(dropped).await.is_err(), "the work was dropped");
    assert!(reading.live().is_empty());

    let done = reading.while_wanted("r1", async { Ok(7) }).await;
    assert_eq!(done.unwrap(), 7);
}
