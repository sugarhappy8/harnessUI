//! The shapes the webview reads for speaking instead of typing (`src/lib/dictate/types.ts`).

use serde::Serialize;

use crate::dto::LicenceDto;

/// What `dictate_status` answers: the speech model the catalog offers, the one on this
/// computer, and the download that fetches it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DictateStatus {
    /// `None` when the catalog has no speech model this build can use.
    pub offer: Option<DictateOffer>,
    /// `None` until a speech model is on this computer.
    pub installed: Option<DictateInstalled>,
    /// The download of the offered model not finished yet (a paused or failed one too).
    pub download_group: Option<String>,
}

/// The catalog's speech model, as Voice → Get models shows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DictateOffer {
    pub catalog_id: String,
    pub name: String,
    pub why: String,
    pub languages_note: String,
    /// Both files together.
    pub size_bytes: u64,
    /// `owner/name` on Hugging Face.
    pub repo: String,
    pub licence: LicenceDto,
}

/// The speech model on this computer.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DictateInstalled {
    pub catalog_id: String,
    pub name: String,
}

/// What `dictate_transcribe` answers: the words heard, for the box.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DictateText {
    pub text: String,
}
