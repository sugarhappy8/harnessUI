//! Pictures, and video and sound clips, dropped on the main window from the file manager, for
//! the prompt's added pictures and clips (0.1.0). On Windows the webview's own HTML5 drop never
//! carries a file while the window keeps Tauri's drag-and-drop (which the app needs for its
//! native drop events), so Studio reads the files of Tauri's native drop instead.
//!
//! Each native drop on the main window is recorded here with when it happened
//! ([`DroppedFiles::record`]); [`add_dropped`] (the `studio_add_dropped` command) adds one of
//! those files by its place in the drop, and only within [`DROP_KEPT_FOR`] of it. The webview
//! never sends a path: it can add only a file the user has just dropped. The file passes the
//! checks a picture added any other way passes (`Gallery::add_ref`: at most 20 MB, a PNG,
//! JPEG, GIF or WebP by its own bytes), and only so many bytes are read; for a role that takes
//! a video or sound clip ([`clip_kind`]) it passes a clip's checks instead
//! (`Gallery::add_media_ref_bytes`).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use agent::media::RefRole;
use base64::Engine;
use tauri::Manager;

use super::actions::ref_dto;
use super::errors;
use super::gallery::{MAX_MEDIA_REF_BYTES, io_error, sniff_media};
use super::manager::StudioManager;
use crate::attachments::{ImageInput, MAX_IMAGE_BYTES, PICTURE_TYPES, PictureWorker};
use crate::dto::RefDto;
use crate::error::{AppError, AppResult};

/// How long the files of a native drop can be added after it: the webview asks at once, file
/// by file, and a large WebP picture takes a moment to convert.
pub const DROP_KEPT_FOR: Duration = Duration::from_secs(30);

/// How many drops the webview may be adding files of at once: each keeps its own files.
const DROPS_BEING_ADDED: usize = 8;

/// The files of the last native drops on the main window.
#[derive(Default)]
pub struct DroppedFiles(Mutex<Drops>);

/// See [`DroppedFiles`].
#[derive(Default)]
struct Drops {
    /// The last drop.
    last: Option<Dropped>,
    /// The drops being added, by the name the webview gave each: a later drop does not take
    /// their place.
    named: Vec<(String, Dropped)>,
}

/// One native drop: when it happened, and its files.
#[derive(Clone)]
struct Dropped {
    at: Instant,
    paths: Vec<PathBuf>,
}

impl Dropped {
    fn is_kept(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.at) <= DROP_KEPT_FOR
    }
}

impl DroppedFiles {
    /// Records the files of a native drop at `at` as the last one.
    pub fn record(&self, paths: Vec<PathBuf>, at: Instant) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).last = Some(Dropped { at, paths });
    }

    /// File `index` of the drop the webview calls `drop` (the last drop, when it has no name),
    /// when that happened at most [`DROP_KEPT_FOR`] before `now`. A name stands for the drop
    /// that was the last when the name was first used, so the files of a drop still being
    /// added are never taken from a later one.
    pub fn file_at(&self, drop: Option<&str>, index: usize, now: Instant) -> Option<PathBuf> {
        let mut drops = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        drops.named.retain(|(_, dropped)| dropped.is_kept(now));
        let known = drop.and_then(|name| drops.named.iter().find(|(n, _)| n == name));
        let dropped = match known {
            Some((_, dropped)) => dropped,
            None => {
                let last = drops.last.clone().filter(|dropped| dropped.is_kept(now))?;
                if let Some(name) = drop {
                    if drops.named.len() >= DROPS_BEING_ADDED {
                        drops.named.remove(0);
                    }
                    drops.named.push((name.to_owned(), last.clone()));
                }
                return last.paths.get(index).cloned();
            }
        };
        dropped.paths.get(index).cloned()
    }
}

/// Records a native drop of files on the main window's webview (Tauri's drag-and-drop event),
/// for [`add_dropped`]. Other windows' drops, and the other drag events, are left alone.
pub fn on_webview_event<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    event: &tauri::WebviewEvent,
) {
    if let tauri::WebviewEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event
        && webview.label() == crate::MAIN_WINDOW
        && let Some(dropped) = webview.try_state::<DroppedFiles>()
    {
        dropped.record(paths.clone(), Instant::now());
    }
}

/// Dropped file `path` as a picture to add: at most one byte more than the cap is read (a
/// larger file is then refused for its size), its type is what its own bytes say, and its name
/// is the file's own, for the refusal's words.
fn dropped_picture(path: &Path) -> AppResult<ImageInput> {
    let file_name = path.file_name().map_or_else(
        || "The dropped file".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    let unreadable = |e: std::io::Error| errors::from_gallery(&io_error(e));
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(unreadable)?
        .take(MAX_IMAGE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    // Anything else is refused by the picture check, by name.
    let mime = sniff_media(&bytes)
        .filter(|mime| PICTURE_TYPES.contains(mime))
        .unwrap_or("application/octet-stream")
        .to_owned();
    Ok(ImageInput {
        mime,
        file_name,
        data: base64::engine::general_purpose::STANDARD.encode(bytes),
    })
}

/// The kind of clip a file added for `role` must be, as the start of its type: `None` for a
/// role that takes a picture.
fn clip_kind(role: RefRole) -> Option<&'static str> {
    match role {
        RefRole::RefVideo | RefRole::ControlVideo => Some("video/"),
        RefRole::RefAudio | RefRole::DrivingAudio => Some("audio/"),
        RefRole::Reference
        | RefRole::StartFrame
        | RefRole::EndFrame
        | RefRole::Source
        | RefRole::Mask
        | RefRole::Control => None,
    }
}

/// The bytes of dropped file `path`, to add as a clip: at most one byte more than the cap (a
/// larger file is then refused for its size).
fn dropped_clip(path: &Path) -> AppResult<Vec<u8>> {
    let unreadable = |e: std::io::Error| errors::from_gallery(&io_error(e));
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(unreadable)?
        .take(MAX_MEDIA_REF_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    Ok(bytes)
}

/// Adds file `index` of the native drop on the main window the webview calls `drop` (the last
/// one, without a name: [`DroppedFiles::file_at`]) to the prompt, for `role`: kept in the
/// gallery's `refs/` as any added picture is ([`StudioManager::add_ref`], with its checks), or
/// as a clip for a role that takes one ([`StudioManager::add_media_ref_bytes`]), and given back
/// with `role`. A drop older than [`DROP_KEPT_FOR`] at `now`, or no file at `index`, is refused
/// (`studio_drop_gone`); so is a folder.
pub async fn add_dropped(
    studio: &StudioManager,
    worker: &PictureWorker,
    dropped: &DroppedFiles,
    drop: Option<&str>,
    index: usize,
    role: Option<RefRole>,
    now: Instant,
) -> AppResult<RefDto> {
    let path = dropped
        .file_at(drop, index, now)
        .filter(|path| !path.is_dir())
        .ok_or_else(errors::drop_gone)?;
    let stored = if let Some(kind) = role.and_then(clip_kind) {
        let bytes = tokio::task::spawn_blocking(move || dropped_clip(&path))
            .await
            .map_err(AppError::internal)??;
        studio.add_media_ref_bytes(bytes, Some(kind)).await?
    } else {
        let image = tokio::task::spawn_blocking(move || dropped_picture(&path))
            .await
            .map_err(AppError::internal)??;
        studio.add_ref(worker, &image).await?
    };
    Ok(RefDto {
        role,
        ..ref_dto(stored)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::commands::tests::harness;
    use crate::studio::test_support::{Scratch, mp4, png};

    /// A drop is kept for [`DROP_KEPT_FOR`], file by file; a later drop replaces it.
    #[test]
    fn a_drop_is_kept_for_a_short_while_file_by_file() {
        let dropped = DroppedFiles::default();
        let at = Instant::now();
        assert_eq!(dropped.file_at(None, 0, at), None, "nothing was dropped");
        dropped.record(vec!["/a.png".into(), "/b.png".into()], at);
        assert_eq!(dropped.file_at(None, 1, at), Some("/b.png".into()));
        assert_eq!(dropped.file_at(None, 2, at), None);
        assert_eq!(
            dropped.file_at(None, 0, at + DROP_KEPT_FOR),
            Some("/a.png".into())
        );
        assert_eq!(
            dropped.file_at(None, 0, at + DROP_KEPT_FOR + Duration::from_millis(1)),
            None
        );
        dropped.record(vec!["/c.png".into()], at + DROP_KEPT_FOR);
        assert_eq!(
            dropped.file_at(None, 0, at + DROP_KEPT_FOR),
            Some("/c.png".into())
        );
        assert_eq!(dropped.file_at(None, 1, at + DROP_KEPT_FOR), None);
    }

    /// A second drop made while the first is still being added leaves the first drop's files
    /// where they were.
    #[test]
    fn a_drop_being_added_keeps_its_own_files() {
        let dropped = DroppedFiles::default();
        let at = Instant::now();
        dropped.record(vec!["/a0.webp".into(), "/a1.webp".into()], at);
        assert_eq!(dropped.file_at(Some("a"), 0, at), Some("/a0.webp".into()));
        dropped.record(vec!["/b0.png".into()], at);
        assert_eq!(dropped.file_at(Some("b"), 0, at), Some("/b0.png".into()));
        assert_eq!(dropped.file_at(Some("a"), 1, at), Some("/a1.webp".into()));
        assert_eq!(dropped.file_at(Some("b"), 1, at), None);
        // A named drop is kept no longer than the last one is.
        let later = at + DROP_KEPT_FOR + Duration::from_millis(1);
        assert_eq!(dropped.file_at(Some("a"), 1, later), None);
        // Only so many are held.
        dropped.record(vec!["/c.png".into()], at);
        for n in 0..50 {
            dropped.file_at(Some(&n.to_string()), 0, at);
        }
        assert_eq!(dropped.0.lock().unwrap().named.len(), DROPS_BEING_ADDED);
    }

    /// A video or sound clip dropped for a role that takes one is kept as a clip; anything
    /// else is refused there, and a clip is refused where a picture goes.
    #[tokio::test]
    async fn a_dropped_clip_is_added_for_a_role_that_takes_one() {
        let docs = Scratch::new();
        let h = harness().await;
        let worker = PictureWorker::app();
        let film = docs.write("clip.mp4", &mp4());
        let song = docs.write("song.flac", b"fLaC\0\0\0\x22");
        let picture = docs.write("kite.png", &png(4, 4));
        let dropped = DroppedFiles::default();
        let at = Instant::now();
        dropped.record(vec![film, song, picture], at);
        let (manager, dropped) = (&h.manager, &dropped);
        let add = |index: usize, role: RefRole| {
            add_dropped(manager, &worker, dropped, Some("d"), index, Some(role), at)
        };
        for (index, role, mime) in [
            (0, RefRole::ControlVideo, "video/mp4"),
            (0, RefRole::RefVideo, "video/mp4"),
            (1, RefRole::DrivingAudio, "audio/flac"),
            (1, RefRole::RefAudio, "audio/flac"),
        ] {
            let added = add(index, role).await.unwrap();
            assert_eq!((added.mime.as_str(), added.role), (mime, Some(role)));
            assert!(h.manager.gallery().ref_file(&added.sha256).is_ok());
        }
        for (index, role) in [
            (2, RefRole::ControlVideo),
            (1, RefRole::RefVideo),
            (0, RefRole::DrivingAudio),
        ] {
            let refused = add(index, role).await.unwrap_err();
            assert_eq!(refused.code, "studio_added_not_media", "{index} {role:?}");
        }
        assert_eq!(
            add(0, RefRole::Source).await.unwrap_err().message,
            "clip.mp4 is not a PNG, JPEG, GIF or WebP image."
        );
    }

    /// Finding deferred-windows-drop (backend half): a file of the last native drop is added
    /// as any picture is, with the role asked for; only the recorded files can be added, only
    /// for a short while, and each passes the picture check (its type by its own bytes, its
    /// size under the cap).
    #[tokio::test]
    async fn a_dropped_picture_is_added_from_the_recorded_drop_only() {
        let docs = Scratch::new();
        let h = harness().await;
        let worker = PictureWorker::app();
        let picture = png(4, 4);
        let kite = docs.write("kite.png", &picture);
        let notes = docs.write("notes.png", b"not a picture at all");
        let big = docs.path().join("big.png");
        let mut too_big = picture.clone();
        too_big.resize(MAX_IMAGE_BYTES + 1, 0);
        std::fs::write(&big, &too_big).unwrap();
        let folder = docs.path().join("a folder");
        std::fs::create_dir(&folder).unwrap();
        let dropped = DroppedFiles::default();
        let at = Instant::now();
        dropped.record(vec![kite.clone(), notes, big, folder], at);

        let added = add_dropped(
            &h.manager,
            &worker,
            &dropped,
            None,
            0,
            Some(RefRole::StartFrame),
            at,
        )
        .await
        .unwrap();
        assert_eq!(added.role, Some(RefRole::StartFrame));
        assert_eq!(added.mime, "image/png");
        assert_eq!(added.size_bytes, picture.len() as u64);
        let (kept, _) = h.manager.gallery().ref_file(&added.sha256).unwrap();
        assert_eq!(std::fs::read(kept).unwrap(), picture);

        let not_a_picture = add_dropped(&h.manager, &worker, &dropped, None, 1, None, at)
            .await
            .unwrap_err();
        assert_eq!(
            not_a_picture.message,
            "notes.png is not a PNG, JPEG, GIF or WebP image."
        );
        let too_big = add_dropped(&h.manager, &worker, &dropped, None, 2, None, at)
            .await
            .unwrap_err();
        assert_eq!(too_big.message, "big.png is larger than 20 MB.");
        for (index, now) in [
            // A folder, no file at that place, and a drop too long ago.
            (3, at),
            (4, at),
            (0, at + DROP_KEPT_FOR + Duration::from_secs(1)),
        ] {
            let gone = add_dropped(&h.manager, &worker, &dropped, None, index, None, now)
                .await
                .unwrap_err();
            assert_eq!(gone.code, "studio_drop_gone", "{index}");
        }
        // Nothing dropped at all.
        let nothing = add_dropped(
            &h.manager,
            &worker,
            &DroppedFiles::default(),
            None,
            0,
            None,
            at,
        )
        .await
        .unwrap_err();
        assert_eq!(nothing.code, "studio_drop_gone");
    }
}
