//! Read aloud (design 6.6, the backend half): a text spoken and handed back as one WAV file,
//! with nothing kept.
//!
//! - **At most [`MAX_READ_CHARS`] characters a call.** The webview reads a long reply in
//!   parts, the next asked for while the one before plays. A text is cut into pieces as a
//!   clip's is (`voice::text::split`, without voice names: "Name:" lines are read as
//!   written), each piece is one request with one seed, and the pieces are joined with the
//!   clip's gaps and the AI label.
//! - **The defaults.** A model or a voice left out is the one in Voice's settings.
//! - **Cancel** ([`Reading::cancel`]) drops the requests of one read-aloud request id, or of
//!   all of them; each ends with `voice_cancelled`. A cancel that comes while the request is
//!   still being checked is not lost: the request is known from its first moment.
//! - Requests wait their turn at the voice engine behind a clip's pieces and each other. One
//!   for another model than the clip being made waits until the clip's last piece (Task RW1),
//!   and holds the engine for its own model until its own last piece ([`Speaker::hold`]).

use std::path::PathBuf;
use std::sync::{Arc, Mutex as StdMutex, MutexGuard, PoisonError};

use store::{Store, VoiceModelRow};
use tokio_util::sync::CancellationToken;
use voice::wav::Pcm;

use super::clips::{
    self, Speaker, SpokenIn, joined_wav, new_seed, read_reference_of, sound_of, speak_piece,
    voice_of,
};
use super::dto::VoiceChoice;
use super::engine::RunKind;
use super::errors::{self, why};
use super::prefs;
use crate::error::AppResult;

/// The most characters (`char`s) one read-aloud call speaks.
pub const MAX_READ_CHARS: usize = 2000;

/// Read aloud: texts spoken and given back, and the requests that can still be cancelled.
pub struct Reading {
    store: Store,
    speaker: Arc<dyn Speaker>,
    /// The Voice folder when Voice's settings name none.
    default_folder: PathBuf,
    /// The requests being spoken: each one's id and its cancel.
    live: StdMutex<Vec<(u64, String, CancellationToken)>>,
    /// The number the next request is known by here, so two with the same id are told apart.
    next: StdMutex<u64>,
}

/// A request known to [`Reading`] while it lasts.
struct Live<'a> {
    reading: &'a Reading,
    key: u64,
    cancel: CancellationToken,
}

impl Drop for Live<'_> {
    fn drop(&mut self) {
        self.reading.live().retain(|(key, _, _)| *key != self.key);
    }
}

impl Reading {
    /// Nothing is being read.
    pub fn new(store: Store, speaker: Arc<dyn Speaker>, default_folder: PathBuf) -> Self {
        Self {
            store,
            speaker,
            default_folder,
            live: StdMutex::new(Vec::new()),
            next: StdMutex::new(0),
        }
    }

    fn live(&self) -> MutexGuard<'_, Vec<(u64, String, CancellationToken)>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn known(&self, request_id: &str) -> Live<'_> {
        let key = {
            let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
            *next += 1;
            *next
        };
        let cancel = CancellationToken::new();
        self.live()
            .push((key, request_id.to_owned(), cancel.clone()));
        Live {
            reading: self,
            key,
            cancel,
        }
    }

    /// Runs `work` as the read-aloud request `request_id`, for one spoken elsewhere (a paired
    /// computer): [`Reading::cancel`] drops it, and it ends with `voice_cancelled`.
    pub async fn while_wanted<T>(
        &self,
        request_id: &str,
        work: impl Future<Output = AppResult<T>>,
    ) -> AppResult<T> {
        let live = self.known(request_id);
        tokio::select! {
            biased;
            () = live.cancel.cancelled() => Err(errors::cancelled(why::BY_REQUEST)),
            done = work => done,
        }
    }

    /// The model Read aloud speaks with when none is asked for (Task RW3): the saved default
    /// (`saved`), else, with none saved or one no longer installed, the first installed model,
    /// the one Voice's list shows first. `None` with none installed.
    async fn default_model(&self, saved: Option<&str>) -> AppResult<Option<VoiceModelRow>> {
        if let Some(id) = saved
            && let Some(model) = self.store.voice_model(id).await?
        {
            return Ok(Some(model));
        }
        Ok(self.store.voice_models().await?.into_iter().next())
    }

    /// Speaks `text` with the model `model_id` in the voice `voice` (each `None` is the one in
    /// Voice's settings; with no default model saved, the first installed one) and returns the
    /// WAV file. Nothing is kept.
    ///
    /// Refused: more than [`MAX_READ_CHARS`] characters; a text with nothing to speak
    /// (`voice_text_empty`); no model, or one that is not installed (`voice_no_model`); a
    /// voice the model cannot speak in, as for a clip. Cancelled: `voice_cancelled`.
    pub async fn speak(
        &self,
        request_id: &str,
        text: &str,
        model_id: Option<&str>,
        voice: Option<&VoiceChoice>,
    ) -> AppResult<Vec<u8>> {
        let live = self.known(request_id);
        if text.chars().count() > MAX_READ_CHARS {
            return Err(errors::too_long_to_read());
        }
        if text.trim().is_empty() {
            return Err(errors::text_empty());
        }
        let saved = prefs::load(&self.store).await;
        let model = match model_id {
            Some(id) => self.store.voice_model(id).await?,
            None => {
                self.default_model(saved.default_model_id.as_deref())
                    .await?
            }
        }
        .ok_or_else(errors::no_model)?;
        let choice = voice
            .cloned()
            .unwrap_or_else(|| saved.default_voice.clone());
        let spoken = voice_of(&self.store, &model, &choice).await?;
        let pieces = voice::text::split(text, &[]).pieces;
        if pieces.is_empty() {
            return Err(errors::text_empty());
        }
        let reference = match &spoken {
            SpokenIn::Own { id, .. } => {
                let folder = match saved.folder {
                    Some(folder) => PathBuf::from(folder),
                    None => self.default_folder.clone(),
                };
                Some(read_reference_of(&self.store, &folder, id).await?)
            }
            _ => None,
        };

        // The engine held for this model until the last piece (Task RW1).
        let held = tokio::select! {
            biased;
            () = live.cancel.cancelled() => Err(errors::cancelled(why::BY_REQUEST)),
            held = self.speaker.hold(&model.id, RunKind::ReadAloud) => held,
        }
        .map_err(errors::for_read_aloud)?;

        let seed = new_seed();
        let mut made: Vec<(Pcm, bool)> = Vec::with_capacity(pieces.len());
        for piece in &pieces {
            if live.cancel.is_cancelled() {
                return Err(errors::cancelled(why::BY_REQUEST));
            }
            let request = clips::request(&model, &spoken, reference.as_deref(), &piece.text, seed);
            let bytes = speak_piece(self.speaker.as_ref(), &model, &request, &live.cancel)
                .await
                .map_err(errors::for_read_aloud)?;
            let pcm = sound_of(&bytes)?;
            if made
                .first()
                .is_some_and(|(first, _)| first.rate != pcm.rate)
            {
                return Err(errors::sound_unreadable(
                    "the pieces have different sample rates",
                ));
            }
            made.push((pcm, piece.ends_paragraph));
        }
        drop(held);
        let (bytes, _) = joined_wav(&made)?;
        Ok(bytes)
    }

    /// Cancels the read-aloud requests with the id `request_id`, or every one for `None`.
    /// A request that has ended, or an id no request has, changes nothing.
    pub fn cancel(&self, request_id: Option<&str>) {
        let live = self.live();
        let mut cancelled = 0;
        for (_, id, cancel) in live.iter() {
            if request_id.is_none_or(|wanted| wanted == id) {
                cancel.cancel();
                cancelled += 1;
            }
        }
        if cancelled > 0 {
            tracing::info!(requests = cancelled, "read-aloud requests were cancelled");
        }
    }
}

#[cfg(test)]
#[path = "speak_tests.rs"]
mod tests;
