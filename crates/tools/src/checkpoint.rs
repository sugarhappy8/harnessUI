//! Copies of files as they were before a reply changed them, so a reply's file changes can
//! be undone (ARCHITECTURE.md 9.3, 12 and 13.3).
//!
//! - While a reply runs, the app registers it with [`Checkpoints::begin_turn`]. The files
//!   server calls [`Checkpoints::snapshot`] right before `write_file`, `edit_file` and
//!   `delete_file` change a file; the first change of a file in a reply saves the file as it
//!   was, later changes to the same file keep that first copy.
//! - Everything lives under `<root>/<chat id>/<turn key>/`: one `turn.json` and one `<n>.bin`
//!   per saved file. The folder is inside the app's data folder, which the file tools can
//!   never read or write.
//! - Undo puts a file back only while it is still exactly as the reply left it. A file that
//!   was changed afterwards is left alone.
//! - Copies are removed by age and by total size ([`Checkpoints::prune`]) and with their chat
//!   ([`Checkpoints::delete_chat`]).
//!
//! No Tauri here: the app passes the folder in.

use crate::files::{
    Disposal, sha256_hex, unified_diff, unix_mode, write_atomic, write_atomic_with_mode,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// A file bigger than this is changed without a copy being kept ("no copy kept").
pub const MAX_FILE_BYTES: u64 = 100 * 1024 * 1024;
/// Copies older than this are removed (30 days, in milliseconds).
pub const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// All copies together never stay above this (2 GiB); the oldest go first.
pub const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;

const MANIFEST: &str = "turn.json";
const VERSION: u32 = 1;

/// Why a file has no copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotSavedWhy {
    TooLarge,
    CannotCopy,
}

/// The state of a file before the reply's first change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Before {
    Absent,
    #[serde(rename_all = "camelCase")]
    Saved {
        blob: String,
        sha256: String,
        bytes: u64,
        /// The file's permissions (Unix), so that a deleted script comes back executable.
        /// Missing in copies made by older app versions.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<u32>,
    },
    NotSaved {
        why: NotSavedWhy,
    },
}

/// Copy of what the reply wrote, saved just before Undo overwrites or removes it (0.6.5 B8.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RedoCopy {
    blob: String,
    sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    path: String,
    before: Before,
    /// Hash of the last content this reply wrote; `None` when the file is gone after it.
    after: Option<String>,
    trashed: bool,
    undone: bool,
    /// Optional copy kept during Undo so Redo can restore it (ignored by older app versions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    redo: Option<RedoCopy>,
}

impl Entry {
    /// Created and then deleted in one reply: nothing to show, nothing to undo.
    fn is_noop(&self) -> bool {
        self.before == Before::Absent && self.after.is_none()
    }
    fn change(&self) -> Change {
        match (&self.before, &self.after) {
            (Before::Absent, _) => Change::Created,
            (_, Some(_)) => Change::Edited,
            (_, None) => Change::Deleted,
        }
    }
}

/// What the reply did to a file that cannot be undone here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OtherKind {
    FolderDeleted,
    Moved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Other {
    kind: OtherKind,
    path: String,
    to: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TurnRecord {
    version: u32,
    key: String,
    chat_id: i64,
    reply_to: i64,
    started_at: i64,
    first_message_id: Option<i64>,
    undone_at: Option<i64>,
    entries: Vec<Entry>,
    #[serde(default)]
    others: Vec<Other>,
}

impl TurnRecord {
    fn shown(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| !e.is_noop())
    }
    fn is_empty(&self) -> bool {
        self.shown().next().is_none() && self.others.is_empty()
    }
}

/// What a reply did to one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Created,
    Edited,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    /// The file's own name, without the folders.
    pub name: String,
    pub change: Change,
    /// A copy exists, so the file can be put back (always true for a created file).
    pub copy: bool,
    pub trashed: bool,
    pub undone: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherChange {
    pub kind: OtherKind,
    pub path: String,
    pub to: Option<String>,
}

/// The changes of one reply, as listed under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyChanges {
    /// The id of the reply's first assistant message.
    pub first_message_id: i64,
    pub files: Vec<ChangedFile>,
    pub others: Vec<OtherChange>,
    pub undone: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipWhy {
    ChangedSince,
    NoCopy,
    CopyMissing,
    AlreadyUndone,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub path: String,
    pub why: SkipWhy,
}

/// What an undo or redo did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UndoReport {
    /// Files put back as they were.
    pub restored: Vec<String>,
    /// Files the reply made (or deleted on redo), moved to the Trash.
    pub removed: Vec<String>,
    pub skipped: Vec<Skipped>,
}

/// Why a unified diff for one file of a reply could not be produced (0.6.5 B8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DiffError {
    #[error("file was not changed by this reply")]
    NotInReply,
    #[error("no copy of this file was kept")]
    NoCopy,
    #[error("file changed after the reply")]
    ChangedSince,
    #[error("file is not UTF-8 text")]
    NotText,
    #[error("file is too large to show its changes")]
    TooLarge,
}

/// What the file looked like just before a change.
pub enum Prior<'a> {
    Absent,
    Bytes(&'a [u8]),
    /// Not read: it is over the limit.
    TooLarge,
    /// Could not be read.
    Unreadable,
}

/// A change that is about to happen. Pass it to [`Checkpoints::commit`] when it did, or to
/// [`Checkpoints::discard`] when it did not.
#[must_use]
pub struct Pending {
    chat: i64,
    turn: String,
    path: String,
    /// `None`: the file already has an entry in this reply and its first copy stays.
    fresh: Option<Before>,
}

#[derive(Debug)]
struct ActiveTurn {
    dir: PathBuf,
    record: TurnRecord,
    next_blob: u32,
}

#[derive(Debug, Default)]
struct Inner {
    active: HashMap<i64, ActiveTurn>,
}

/// The copies on disk and the replies that are running now.
#[derive(Debug)]
pub struct Checkpoints {
    root: PathBuf,
    max_file: u64,
    inner: Mutex<Inner>,
}

/// Ends a reply's registration when dropped.
#[must_use]
pub struct TurnGuard {
    cp: Arc<Checkpoints>,
    chat: i64,
    key: String,
}

impl Drop for TurnGuard {
    fn drop(&mut self) {
        self.cp.end_turn(self.chat, &self.key);
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn file_name_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string())
}

fn save_record(dir: &Path, record: &TurnRecord) -> std::io::Result<()> {
    let json = serde_json::to_vec_pretty(record).map_err(std::io::Error::other)?;
    write_atomic(&dir.join(MANIFEST), &json)
}

fn load_record(dir: &Path) -> Option<TurnRecord> {
    let bytes = std::fs::read(dir.join(MANIFEST)).ok()?;
    let record: TurnRecord = serde_json::from_slice(&bytes).ok()?;
    (record.version == VERSION).then_some(record)
}

fn dir_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.metadata().ok())
                .map(|m| if m.is_file() { m.len() } else { 0 })
                .sum()
        })
        .unwrap_or(0)
}

impl Checkpoints {
    pub fn new(root: PathBuf) -> Arc<Self> {
        Self::with_limits(root, MAX_FILE_BYTES)
    }

    /// A smaller per-file limit (tests).
    pub fn with_limits(root: PathBuf, max_file: u64) -> Arc<Self> {
        Arc::new(Self {
            root,
            max_file,
            inner: Mutex::default(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn chat_dir(&self, chat: i64) -> PathBuf {
        self.root.join(chat.to_string())
    }

    /// Registers the reply that starts now in `chat`. Changes to files are recorded until
    /// the guard is dropped.
    pub fn begin_turn(self: &Arc<Self>, chat: i64, reply_to: i64) -> TurnGuard {
        let started_at = now_ms();
        let key = format!("{started_at}-{reply_to}");
        let record = TurnRecord {
            version: VERSION,
            key: key.clone(),
            chat_id: chat,
            reply_to,
            started_at,
            first_message_id: None,
            undone_at: None,
            entries: Vec::new(),
            others: Vec::new(),
        };
        let active = ActiveTurn {
            dir: self.chat_dir(chat).join(&key),
            record,
            next_blob: 0,
        };
        self.lock().active.insert(chat, active);
        TurnGuard {
            cp: self.clone(),
            chat,
            key,
        }
    }

    fn end_turn(&self, chat: i64, key: &str) {
        let mut inner = self.lock();
        if inner.active.get(&chat).is_some_and(|t| t.record.key == key) {
            inner.active.remove(&chat);
        }
    }

    /// Notes the id of the reply's first assistant message. The first call wins.
    pub fn set_first_message(&self, chat: i64, first_message_id: i64) {
        let mut inner = self.lock();
        let Some(turn) = inner.active.get_mut(&chat) else {
            return;
        };
        if turn.record.first_message_id.is_some() {
            return;
        }
        turn.record.first_message_id = Some(first_message_id);
        if !turn.record.entries.is_empty() || !turn.record.others.is_empty() {
            let _ = save_record(&turn.dir, &turn.record);
        }
    }

    /// Keeps a copy of `path` as it is now, before a change. `None` when no reply is
    /// running in `chat` (nothing is recorded then). Never fails the change: a file that
    /// cannot be copied is recorded as "no copy kept".
    pub fn snapshot(&self, chat: i64, path: &Path, prior: Prior<'_>) -> Option<Pending> {
        let mut inner = self.lock();
        let turn = inner.active.get_mut(&chat)?;
        let key = path.display().to_string();
        let pending = |fresh| Pending {
            chat,
            turn: turn.record.key.clone(),
            path: key.clone(),
            fresh,
        };
        if turn.record.entries.iter().any(|e| e.path == key) {
            return Some(pending(None));
        }
        let before = match prior {
            Prior::Absent => Before::Absent,
            Prior::TooLarge => Before::NotSaved {
                why: NotSavedWhy::TooLarge,
            },
            Prior::Unreadable => Before::NotSaved {
                why: NotSavedWhy::CannotCopy,
            },
            Prior::Bytes(b) if b.len() as u64 > self.max_file => Before::NotSaved {
                why: NotSavedWhy::TooLarge,
            },
            Prior::Bytes(b) => {
                let blob = format!("{}.bin", turn.next_blob);
                let written = std::fs::create_dir_all(&turn.dir)
                    .and_then(|()| std::fs::write(turn.dir.join(&blob), b));
                match written {
                    Ok(()) => {
                        turn.next_blob += 1;
                        Before::Saved {
                            blob,
                            sha256: sha256_hex(b),
                            bytes: b.len() as u64,
                            mode: std::fs::metadata(path).ok().as_ref().and_then(unix_mode),
                        }
                    }
                    Err(e) => {
                        tracing::warn!("could not keep a copy of a file before a change: {e}");
                        let _ = std::fs::remove_file(turn.dir.join(&blob));
                        Before::NotSaved {
                            why: NotSavedWhy::CannotCopy,
                        }
                    }
                }
            }
        };
        Some(pending(Some(before)))
    }

    /// The change happened: `after` is the hash of what was written, `None` for a delete.
    pub fn commit(&self, p: Pending, after: Option<String>, trashed: bool) {
        let mut inner = self.lock();
        let Some(turn) = inner
            .active
            .get_mut(&p.chat)
            .filter(|t| t.record.key == p.turn)
        else {
            return;
        };
        match p.fresh {
            None => {
                if let Some(e) = turn.record.entries.iter_mut().find(|e| e.path == p.path) {
                    e.after = after;
                    e.trashed = trashed;
                }
            }
            Some(before) => turn.record.entries.push(Entry {
                path: p.path,
                before,
                after,
                trashed,
                undone: false,
                redo: None,
            }),
        }
        if let Err(e) = save_record(&turn.dir, &turn.record) {
            tracing::warn!("could not save the list of changes: {e}");
        }
    }

    /// The change did not happen: the copy made for it is removed.
    pub fn discard(&self, p: Pending) {
        let _inner = self.lock();
        // From the folder of the reply it was made for: a slow change can fail after its
        // reply ended, when another reply in this chat already keeps a copy of that name.
        if let Some(Before::Saved { blob, .. }) = &p.fresh {
            let _ = std::fs::remove_file(self.chat_dir(p.chat).join(&p.turn).join(blob));
        }
    }

    /// Lists something the reply did that is not undone here (a moved path, a folder sent
    /// to the Trash).
    pub fn note_other(&self, chat: i64, kind: OtherKind, path: &Path, to: Option<&Path>) {
        let mut inner = self.lock();
        let Some(turn) = inner.active.get_mut(&chat) else {
            return;
        };
        turn.record.others.push(Other {
            kind,
            path: path.display().to_string(),
            to: to.map(|t| t.display().to_string()),
        });
        let _ = std::fs::create_dir_all(&turn.dir);
        if let Err(e) = save_record(&turn.dir, &turn.record) {
            tracing::warn!("could not save the list of changes: {e}");
        }
    }

    fn turns_of(&self, chat: i64) -> Vec<(PathBuf, TurnRecord)> {
        let Ok(rd) = std::fs::read_dir(self.chat_dir(chat)) else {
            return Vec::new();
        };
        let mut out: Vec<_> = rd
            .flatten()
            .filter_map(|e| {
                let dir = e.path();
                load_record(&dir).map(|r| (dir, r))
            })
            .collect();
        out.sort_by_key(|(_, r)| r.started_at);
        out
    }

    /// The replies of `chat` that changed something, for the chat view.
    pub fn replies(&self, chat: i64) -> Vec<ReplyChanges> {
        let _inner = self.lock();
        self.turns_of(chat)
            .into_iter()
            .filter_map(|(_, r)| {
                let first_message_id = r.first_message_id?;
                if r.is_empty() {
                    return None;
                }
                let files: Vec<ChangedFile> = r
                    .shown()
                    .map(|e| ChangedFile {
                        path: e.path.clone(),
                        name: file_name_of(&e.path),
                        change: e.change(),
                        copy: !matches!(e.before, Before::NotSaved { .. }),
                        trashed: e.trashed,
                        undone: e.undone,
                    })
                    .collect();
                let undone = r.undone_at.is_some() || files.iter().all(|f| f.undone);
                Some(ReplyChanges {
                    first_message_id,
                    files,
                    others: r
                        .others
                        .iter()
                        .map(|o| OtherChange {
                            kind: o.kind,
                            path: o.path.clone(),
                            to: o.to.clone(),
                        })
                        .collect(),
                    undone,
                })
            })
            .collect()
    }

    /// Puts back what the reply starting with message `first_message_id` changed. A file
    /// is touched only while it is exactly as the reply left it. Saves a redo copy of what
    /// the reply wrote just before modifying or removing the file (0.6.5 B8.2).
    pub fn undo(&self, chat: i64, first_message_id: i64, disposal: &Disposal) -> UndoReport {
        let inner = self.lock();
        let mut report = UndoReport::default();
        let running = inner.active.get(&chat).map(|t| t.record.key.clone());
        let Some((dir, mut record)) = self
            .turns_of(chat)
            .into_iter()
            .find(|(_, r)| r.first_message_id == Some(first_message_id))
        else {
            return report;
        };
        if running.as_deref() == Some(record.key.as_str()) {
            return report;
        }
        for (idx, e) in record.entries.iter_mut().enumerate().rev() {
            if e.is_noop() {
                continue;
            }
            let skip = |why| Skipped {
                path: e.path.clone(),
                why,
            };
            if e.undone {
                report.skipped.push(skip(SkipWhy::AlreadyUndone));
                continue;
            }
            let path = PathBuf::from(&e.path);
            let as_left = read_as_left(&path, e.after.as_deref(), self.max_file);
            let redo_bytes = match as_left {
                AsLeft::Changed => {
                    report.skipped.push(skip(SkipWhy::ChangedSince));
                    continue;
                }
                AsLeft::Absent | AsLeft::TooLarge => None,
                AsLeft::Bytes(bytes) => Some(bytes),
            };
            if matches!(e.before, Before::NotSaved { .. }) {
                report.skipped.push(skip(SkipWhy::NoCopy));
                continue;
            }
            // Write redo copy BEFORE touching the user's file; a failed redo copy never stops Undo.
            let pending_redo = match (redo_bytes, e.after.as_ref()) {
                (Some(bytes), Some(after_hash)) => {
                    let blob = format!("redo-{idx}.bin");
                    match write_atomic(&dir.join(&blob), &bytes) {
                        Ok(()) => Some(RedoCopy {
                            blob,
                            sha256: after_hash.clone(),
                        }),
                        Err(err) => {
                            tracing::warn!("could not save redo copy before undo: {err}");
                            None
                        }
                    }
                }
                _ => None,
            };

            let undo_ok = match &e.before {
                Before::NotSaved { .. } => unreachable!(),
                Before::Absent => match disposal.dispose(&path) {
                    Ok(()) => {
                        e.undone = true;
                        report.removed.push(e.path.clone());
                        true
                    }
                    Err(err) => {
                        report.skipped.push(skip(SkipWhy::Failed(err.to_string())));
                        false
                    }
                },
                Before::Saved {
                    blob, sha256, mode, ..
                } => match std::fs::read(dir.join(blob)) {
                    Ok(bytes) if &sha256_hex(&bytes) == sha256 => {
                        match write_atomic_with_mode(&path, &bytes, *mode) {
                            Ok(()) => {
                                e.undone = true;
                                report.restored.push(e.path.clone());
                                true
                            }
                            Err(err) => {
                                report.skipped.push(skip(SkipWhy::Failed(err.to_string())));
                                false
                            }
                        }
                    }
                    _ => {
                        report.skipped.push(skip(SkipWhy::CopyMissing));
                        false
                    }
                },
            };

            if undo_ok {
                e.redo = pending_redo;
            } else if let Some(rc) = pending_redo {
                let _ = std::fs::remove_file(dir.join(rc.blob));
            }
        }
        if record.shown().all(|e| e.undone) {
            record.undone_at = Some(now_ms());
        }
        if let Err(e) = save_record(&dir, &record) {
            tracing::warn!("could not save the list of changes after an undo: {e}");
        }
        report
    }

    /// Re-applies changes of an undone reply (0.6.5 B8.2). A file is touched only while it is
    /// still exactly as Undo left it (never following a symlink).
    pub fn redo(&self, chat: i64, first_message_id: i64, disposal: &Disposal) -> UndoReport {
        let inner = self.lock();
        let mut report = UndoReport::default();
        let running = inner.active.get(&chat).map(|t| t.record.key.clone());
        let Some((dir, mut record)) = self
            .turns_of(chat)
            .into_iter()
            .find(|(_, r)| r.first_message_id == Some(first_message_id))
        else {
            return report;
        };
        if running.as_deref() == Some(record.key.as_str()) {
            return report;
        }
        let mut any_redone = false;
        for e in record.entries.iter_mut() {
            if e.is_noop() || !e.undone {
                continue;
            }
            let skip = |why| Skipped {
                path: e.path.clone(),
                why,
            };
            let path = PathBuf::from(&e.path);
            if !still_as_undone(&path, &e.before) {
                report.skipped.push(skip(SkipWhy::ChangedSince));
                continue;
            }
            match e.after.as_deref() {
                None => {
                    // The reply originally deleted this file: move it to Trash again.
                    match disposal.dispose(&path) {
                        Ok(()) => {
                            e.undone = false;
                            if let Some(rc) = e.redo.take() {
                                let _ = std::fs::remove_file(dir.join(rc.blob));
                            }
                            report.removed.push(e.path.clone());
                            any_redone = true;
                        }
                        Err(err) => report.skipped.push(skip(SkipWhy::Failed(err.to_string()))),
                    }
                }
                Some(expected_after) => {
                    let Some(rc) = e.redo.as_ref() else {
                        report.skipped.push(skip(SkipWhy::NoCopy));
                        continue;
                    };
                    if rc.sha256 != expected_after {
                        report.skipped.push(skip(SkipWhy::CopyMissing));
                        continue;
                    }
                    let blob_path = dir.join(&rc.blob);
                    match std::fs::read(&blob_path) {
                        Ok(bytes) if sha256_hex(&bytes) == rc.sha256 => {
                            match write_atomic(&path, &bytes) {
                                Ok(()) => {
                                    e.undone = false;
                                    let _ = std::fs::remove_file(&blob_path);
                                    e.redo = None;
                                    report.restored.push(e.path.clone());
                                    any_redone = true;
                                }
                                Err(err) => {
                                    report.skipped.push(skip(SkipWhy::Failed(err.to_string())));
                                }
                            }
                        }
                        _ => report.skipped.push(skip(SkipWhy::CopyMissing)),
                    }
                }
            }
        }
        if any_redone {
            record.undone_at = None;
        }
        if let Err(e) = save_record(&dir, &record) {
            tracing::warn!("could not save the list of changes after a redo: {e}");
        }
        report
    }

    /// Produces a read-only unified diff for one file changed by the reply (0.6.5 B8.4).
    /// Only paths recorded in that reply's own list are accepted, as they are or as the
    /// window shows them (`policy::sanitize::visible`: an emoji in a name becomes an escape).
    pub fn diff(&self, chat: i64, first_message_id: i64, path: &str) -> Result<String, DiffError> {
        let _inner = self.lock();
        let (dir, record) = self
            .turns_of(chat)
            .into_iter()
            .find(|(_, r)| r.first_message_id == Some(first_message_id))
            .ok_or(DiffError::NotInReply)?;
        let entry = record
            .shown()
            .find(|e| e.path == path)
            .or_else(|| {
                record
                    .shown()
                    .find(|e| policy::sanitize::visible(&e.path) == path)
            })
            .ok_or(DiffError::NotInReply)?;

        let old_bytes = match &entry.before {
            Before::Absent => Vec::new(),
            Before::NotSaved {
                why: NotSavedWhy::TooLarge,
            } => return Err(DiffError::TooLarge),
            Before::NotSaved {
                why: NotSavedWhy::CannotCopy,
            } => return Err(DiffError::NoCopy),
            Before::Saved {
                blob,
                sha256,
                bytes,
                ..
            } => {
                if *bytes > self.max_file {
                    return Err(DiffError::TooLarge);
                }
                let data = std::fs::read(dir.join(blob)).map_err(|_| DiffError::NoCopy)?;
                if &sha256_hex(&data) != sha256 {
                    return Err(DiffError::NoCopy);
                }
                data
            }
        };

        let new_bytes = match entry.after.as_deref() {
            None => {
                if !entry.undone
                    && matches!(
                        read_as_left(Path::new(&entry.path), None, self.max_file),
                        AsLeft::Changed
                    )
                {
                    return Err(DiffError::ChangedSince);
                }
                Vec::new()
            }
            Some(expected_after) => {
                if entry.undone {
                    let rc = entry.redo.as_ref().ok_or(DiffError::NoCopy)?;
                    if rc.sha256 != expected_after {
                        return Err(DiffError::NoCopy);
                    }
                    let data = std::fs::read(dir.join(&rc.blob)).map_err(|_| DiffError::NoCopy)?;
                    if sha256_hex(&data) != rc.sha256 {
                        return Err(DiffError::NoCopy);
                    }
                    data
                } else {
                    match read_as_left(Path::new(&entry.path), Some(expected_after), self.max_file)
                    {
                        AsLeft::Bytes(b) => b,
                        AsLeft::TooLarge => return Err(DiffError::TooLarge),
                        AsLeft::Absent | AsLeft::Changed => return Err(DiffError::ChangedSince),
                    }
                }
            }
        };

        if old_bytes.contains(&0) || new_bytes.contains(&0) {
            return Err(DiffError::NotText);
        }
        let old_text = String::from_utf8(old_bytes).map_err(|_| DiffError::NotText)?;
        let new_text = String::from_utf8(new_bytes).map_err(|_| DiffError::NotText)?;
        Ok(unified_diff(
            &old_text,
            &new_text,
            &file_name_of(&entry.path),
        ))
    }

    /// Removes every copy of `chat` (the chat was deleted).
    pub fn delete_chat(&self, chat: i64) {
        let mut inner = self.lock();
        inner.active.remove(&chat);
        let _ = std::fs::remove_dir_all(self.chat_dir(chat));
    }

    /// Removes copies older than `keep_ms`, then the oldest until all together are at most
    /// `max_total` bytes. With `live_chats`, also removes the copies of chats that are gone.
    /// The reply running now is never removed.
    pub fn prune(&self, now: i64, keep_ms: i64, max_total: u64, live_chats: Option<&HashSet<i64>>) {
        let inner = self.lock();
        let running: HashSet<PathBuf> = inner.active.values().map(|t| t.dir.clone()).collect();
        let Ok(chats) = std::fs::read_dir(&self.root) else {
            return;
        };
        let mut turns: Vec<(i64, u64, PathBuf)> = Vec::new();
        for chat in chats.flatten() {
            let dir = chat.path();
            if !dir.is_dir() {
                continue;
            }
            let id = chat.file_name().to_string_lossy().parse::<i64>().ok();
            let gone = match (id, live_chats) {
                (Some(id), Some(live)) => !live.contains(&id),
                (None, _) => true,
                _ => false,
            };
            if gone && !running.iter().any(|r| r.starts_with(&dir)) {
                let _ = std::fs::remove_dir_all(&dir);
                continue;
            }
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for t in rd.flatten() {
                let tdir = t.path();
                if !tdir.is_dir() || running.contains(&tdir) {
                    continue;
                }
                let started = load_record(&tdir)
                    .map(|r| r.started_at)
                    .or_else(|| {
                        t.file_name()
                            .to_string_lossy()
                            .split('-')
                            .next()
                            .and_then(|p| p.parse().ok())
                    })
                    .unwrap_or(0);
                turns.push((started, dir_size(&tdir), tdir));
            }
            // An empty chat folder is not worth keeping.
            let _ = std::fs::remove_dir(&dir);
        }
        let mut kept: Vec<(i64, u64, PathBuf)> = Vec::new();
        for t in turns {
            if now.saturating_sub(t.0) > keep_ms {
                let _ = std::fs::remove_dir_all(&t.2);
            } else {
                kept.push(t);
            }
        }
        kept.sort_by_key(|t| t.0);
        let running_size: u64 = running.iter().map(|d| dir_size(d)).sum();
        let mut total: u64 = kept.iter().map(|t| t.1).sum::<u64>() + running_size;
        for t in kept {
            if total <= max_total {
                break;
            }
            let _ = std::fs::remove_dir_all(&t.2);
            total = total.saturating_sub(t.1);
        }
        if let Ok(rd) = std::fs::read_dir(&self.root) {
            for chat in rd.flatten() {
                let _ = std::fs::remove_dir(chat.path());
            }
        }
    }
}

enum AsLeft {
    Absent,
    Bytes(Vec<u8>),
    TooLarge,
    Changed,
}

/// Reads `path` once and verifies it is still exactly what the reply left (a regular file,
/// not a symlink, matching `after`, or absent when `after` is `None`). Files over `max_file`
/// are hashed while streaming without being buffered into memory.
fn read_as_left(path: &Path, after: Option<&str>, max_file: u64) -> AsLeft {
    match (std::fs::symlink_metadata(path), after) {
        (Err(e), None) if e.kind() == std::io::ErrorKind::NotFound => AsLeft::Absent,
        (Ok(m), Some(expected)) if m.file_type().is_file() => {
            let Ok(mut f) = std::fs::File::open(path) else {
                return AsLeft::Changed;
            };
            if m.len() <= max_file {
                let mut buf = Vec::with_capacity(m.len() as usize);
                if f.by_ref()
                    .take(max_file.saturating_add(1))
                    .read_to_end(&mut buf)
                    .is_err()
                {
                    return AsLeft::Changed;
                }
                if (buf.len() as u64) <= max_file {
                    return if sha256_hex(&buf) == expected {
                        AsLeft::Bytes(buf)
                    } else {
                        AsLeft::Changed
                    };
                }
                // File grew past `max_file` while reading: finish streaming hash.
                let mut hasher = Sha256::new();
                hasher.update(&buf);
                let mut chunk = [0u8; 64 * 1024];
                loop {
                    match f.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(n) => hasher.update(&chunk[..n]),
                        Err(_) => return AsLeft::Changed,
                    }
                }
                let got = digest_hex(&hasher.finalize());
                if got == expected {
                    AsLeft::TooLarge
                } else {
                    AsLeft::Changed
                }
            } else {
                let mut hasher = Sha256::new();
                let mut chunk = [0u8; 64 * 1024];
                loop {
                    match f.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(n) => hasher.update(&chunk[..n]),
                        Err(_) => return AsLeft::Changed,
                    }
                }
                let got = digest_hex(&hasher.finalize());
                if got == expected {
                    AsLeft::TooLarge
                } else {
                    AsLeft::Changed
                }
            }
        }
        _ => AsLeft::Changed,
    }
}

pub(crate) fn digest_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Whether `path` is still exactly as Undo left it (absent for a created file, or a regular
/// file matching the saved `before` hash for an edited/deleted file). Never follows symlinks.
fn still_as_undone(path: &Path, before: &Before) -> bool {
    match (std::fs::symlink_metadata(path), before) {
        (Err(e), Before::Absent) => e.kind() == std::io::ErrorKind::NotFound,
        (Ok(m), Before::Saved { sha256, bytes, .. }) => {
            if !m.file_type().is_file() || m.len() != *bytes {
                return false;
            }
            use std::io::Read as _;
            let Ok(f) = std::fs::File::open(path) else {
                return false;
            };
            if !f
                .metadata()
                .is_ok_and(|fm| fm.is_file() && fm.len() == *bytes)
            {
                return false;
            }
            let mut data = Vec::new();
            f.take(bytes.saturating_add(1))
                .read_to_end(&mut data)
                .is_ok()
                && data.len() as u64 == *bytes
                && &sha256_hex(&data) == sha256
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Env {
        _t: tempfile::TempDir,
        cp: Arc<Checkpoints>,
        work: PathBuf,
        trash: Disposal,
    }

    fn env() -> Env {
        let t = tempfile::tempdir().unwrap();
        let work = t.path().join("work");
        let trash = t.path().join("trash");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&trash).unwrap();
        let cp = Checkpoints::new(t.path().join("cp"));
        Env {
            _t: t,
            cp,
            work,
            trash: Disposal::Folder(trash),
        }
    }

    /// Edits a file the way the files server does: copy, write, commit.
    fn change(e: &Env, chat: i64, path: &Path, new: Option<&str>) {
        let old = std::fs::read(path).ok();
        let prior = match &old {
            Some(b) => Prior::Bytes(b),
            None => Prior::Absent,
        };
        let p = e.cp.snapshot(chat, path, prior).expect("a turn is running");
        match new {
            Some(text) => {
                std::fs::write(path, text).unwrap();
                e.cp.commit(p, Some(sha256_hex(text.as_bytes())), false);
            }
            None => {
                std::fs::remove_file(path).unwrap();
                e.cp.commit(p, None, true);
            }
        }
    }

    fn turn_dirs(e: &Env, chat: i64) -> Vec<PathBuf> {
        e.cp.turns_of(chat).into_iter().map(|(d, _)| d).collect()
    }

    /// The window asks for a file by the path it was given, in which an emoji's invisible
    /// part is written out.
    #[test]
    fn a_diff_is_found_by_the_path_as_it_is_shown() {
        let e = env();
        let f = e.work.join("notes \u{2764}\u{FE0F}.txt");
        std::fs::write(&f, "one\n").unwrap();
        let _g = e.cp.begin_turn(1, 10);
        e.cp.set_first_message(1, 11);
        change(&e, 1, &f, Some("two\n"));
        let raw = f.display().to_string();
        let shown = policy::sanitize::visible(&raw);
        assert_ne!(shown, raw);
        let diff = e.cp.diff(1, 11, &shown).unwrap();
        assert!(diff.contains("-one") && diff.contains("+two"), "{diff}");
        assert_eq!(e.cp.diff(1, 11, &raw).unwrap(), diff);
    }

    #[test]
    fn a_first_change_is_saved_once_and_later_changes_keep_the_first_copy() {
        let e = env();
        let f = e.work.join("a.txt");
        std::fs::write(&f, "one").unwrap();
        let _g = e.cp.begin_turn(1, 10);
        e.cp.set_first_message(1, 11);
        change(&e, 1, &f, Some("two"));
        change(&e, 1, &f, Some("three"));
        let (dir, r) = e.cp.turns_of(1).remove(0);
        assert_eq!(r.entries.len(), 1);
        let Before::Saved { blob, .. } = &r.entries[0].before else {
            panic!("saved")
        };
        assert_eq!(std::fs::read_to_string(dir.join(blob)).unwrap(), "one");
        assert_eq!(r.entries[0].after, Some(sha256_hex(b"three")));
        let rep = e.cp.replies(1);
        assert_eq!(rep[0].files[0].change, Change::Edited);
        assert_eq!(rep[0].first_message_id, 11);
    }

    /// A change that fails after its reply ended must not take the next reply's copy.
    #[test]
    fn discarding_a_late_change_leaves_the_next_replys_copy() {
        let e = env();
        let (old, new) = (e.work.join("old.txt"), e.work.join("new.txt"));
        std::fs::write(&old, "old").unwrap();
        std::fs::write(&new, "new").unwrap();
        let first = e.cp.begin_turn(1, 10);
        let late = e.cp.snapshot(1, &old, Prior::Bytes(b"old")).unwrap();
        let late_copy = e.cp.chat_dir(1).join(&late.turn).join("0.bin");
        assert!(late_copy.is_file());
        drop(first);
        let _second = e.cp.begin_turn(1, 20);
        e.cp.set_first_message(1, 21);
        change(&e, 1, &new, Some("newer"));
        e.cp.discard(late);
        assert!(!late_copy.exists());
        let (dir, _) = e.cp.turns_of(1).remove(0);
        assert_eq!(std::fs::read_to_string(dir.join("0.bin")).unwrap(), "new");
    }

    #[cfg(unix)]
    #[test]
    fn undo_and_redo_keep_a_files_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let e = env();
        let (script, secret, remade) = (
            e.work.join("build.sh"),
            e.work.join(".env"),
            e.work.join("remade.sh"),
        );
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        for (p, m) in [(&script, 0o755), (&secret, 0o600), (&remade, 0o755)] {
            std::fs::write(p, "one").unwrap();
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        }
        let g = e.cp.begin_turn(1, 10);
        e.cp.set_first_message(1, 11);
        change(&e, 1, &script, None);
        change(&e, 1, &secret, Some("two"));
        change(&e, 1, &remade, None);
        change(&e, 1, &remade, Some("two"));
        drop(g);
        assert_eq!(e.cp.undo(1, 11, &e.trash).restored.len(), 3);
        assert_eq!(mode(&script), 0o755);
        assert_eq!(mode(&secret), 0o600);
        assert_eq!(mode(&remade), 0o755);
        e.cp.redo(1, 11, &e.trash);
        assert_eq!(std::fs::read_to_string(&secret).unwrap(), "two");
        assert_eq!(mode(&secret), 0o600);
        // A record made before permissions were kept is still read.
        let old: Before =
            serde_json::from_str(r#"{"kind":"saved","blob":"0.bin","sha256":"x","bytes":1}"#)
                .unwrap();
        assert!(matches!(old, Before::Saved { mode: None, .. }));
    }

    #[test]
    fn created_then_deleted_in_one_reply_leaves_nothing_to_undo() {
        let e = env();
        let f = e.work.join("new.txt");
        let _g = e.cp.begin_turn(1, 10);
        e.cp.set_first_message(1, 11);
        change(&e, 1, &f, Some("x"));
        change(&e, 1, &f, None);
        assert!(e.cp.replies(1).is_empty());
    }

    #[test]
    fn no_active_turn_records_nothing() {
        let e = env();
        let f = e.work.join("a.txt");
        assert!(e.cp.snapshot(1, &f, Prior::Absent).is_none());
        assert!(!e._t.path().join("cp").exists());
    }

    #[test]
    fn discard_leaves_no_entry_and_no_blob() {
        let e = env();
        let _g = e.cp.begin_turn(1, 10);
        let f = e.work.join("a.txt");
        let p = e.cp.snapshot(1, &f, Prior::Bytes(b"abc")).unwrap();
        e.cp.discard(p);
        e.cp.set_first_message(1, 11);
        assert!(e.cp.replies(1).is_empty());
        let dir = e.cp.lock().active.get(&1).unwrap().dir.clone();
        assert!(!dir.join("0.bin").exists());
    }

    #[test]
    fn a_file_over_the_limit_is_listed_without_a_copy() {
        let t = tempfile::tempdir().unwrap();
        let cp = Checkpoints::with_limits(t.path().join("cp"), 4);
        let _g = cp.begin_turn(1, 10);
        cp.set_first_message(1, 11);
        let f = t.path().join("big.txt");
        let p = cp.snapshot(1, &f, Prior::Bytes(b"too big")).unwrap();
        cp.commit(p, Some("h".into()), false);
        let p = cp
            .snapshot(1, &t.path().join("huge"), Prior::TooLarge)
            .unwrap();
        cp.commit(p, None, true);
        let rep = cp.replies(1);
        assert_eq!(rep[0].files.len(), 2);
        assert!(rep[0].files.iter().all(|f| !f.copy));
        let r = cp.undo(1, 11, &Disposal::Permanent);
        assert!(r.skipped.iter().all(|s| s.why == SkipWhy::NoCopy));
    }

    #[test]
    fn undo_restores_edited_and_deleted_files_and_trashes_created_ones() {
        let e = env();
        let (a, b, c) = (
            e.work.join("a.txt"),
            e.work.join("b.txt"),
            e.work.join("c.txt"),
        );
        std::fs::write(&a, "A").unwrap();
        std::fs::write(&b, "B").unwrap();
        {
            let _g = e.cp.begin_turn(1, 10);
            e.cp.set_first_message(1, 11);
            change(&e, 1, &a, Some("A2"));
            change(&e, 1, &b, None);
            change(&e, 1, &c, Some("C"));
        }
        let r = e.cp.undo(1, 11, &e.trash);
        assert_eq!(r.restored.len(), 2);
        assert_eq!(r.removed.len(), 1);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "A");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "B");
        assert!(!c.exists());
        let Disposal::Folder(t) = &e.trash else {
            unreachable!()
        };
        assert_eq!(std::fs::read_dir(t).unwrap().count(), 1);
        assert!(e.cp.replies(1)[0].undone);
    }

    #[test]
    fn undo_leaves_a_file_that_changed_after_the_reply() {
        let e = env();
        let a = e.work.join("a.txt");
        std::fs::write(&a, "A").unwrap();
        {
            let _g = e.cp.begin_turn(1, 10);
            e.cp.set_first_message(1, 11);
            change(&e, 1, &a, Some("A2"));
        }
        std::fs::write(&a, "mine").unwrap();
        let r = e.cp.undo(1, 11, &e.trash);
        assert_eq!(r.skipped[0].why, SkipWhy::ChangedSince);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "mine");
    }

    #[test]
    fn undo_leaves_a_link_alone() {
        let e = env();
        let a = e.work.join("a.txt");
        let target = e.work.join("target.txt");
        std::fs::write(&a, "A").unwrap();
        {
            let _g = e.cp.begin_turn(1, 10);
            e.cp.set_first_message(1, 11);
            change(&e, 1, &a, Some("A2"));
        }
        std::fs::write(&target, "A2").unwrap();
        std::fs::remove_file(&a).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, &a).unwrap();
        #[cfg(windows)]
        if std::os::windows::fs::symlink_file(&target, &a).is_err() {
            return; // no right to make links here
        }
        let r = e.cp.undo(1, 11, &e.trash);
        assert_eq!(r.skipped[0].why, SkipWhy::ChangedSince);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "A2");
    }

    #[test]
    fn undo_twice_reports_already_undone() {
        let e = env();
        let a = e.work.join("a.txt");
        std::fs::write(&a, "A").unwrap();
        {
            let _g = e.cp.begin_turn(1, 10);
            e.cp.set_first_message(1, 11);
            change(&e, 1, &a, Some("A2"));
        }
        e.cp.undo(1, 11, &e.trash);
        let r = e.cp.undo(1, 11, &e.trash);
        assert_eq!(r.skipped[0].why, SkipWhy::AlreadyUndone);
        assert!(r.restored.is_empty());
    }

    #[test]
    fn a_missing_or_altered_copy_is_not_written_back() {
        let e = env();
        let a = e.work.join("a.txt");
        std::fs::write(&a, "A").unwrap();
        {
            let _g = e.cp.begin_turn(1, 10);
            e.cp.set_first_message(1, 11);
            change(&e, 1, &a, Some("A2"));
        }
        let dir = turn_dirs(&e, 1).remove(0);
        std::fs::write(dir.join("0.bin"), "tampered").unwrap();
        let r = e.cp.undo(1, 11, &e.trash);
        assert_eq!(r.skipped[0].why, SkipWhy::CopyMissing);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "A2");
        std::fs::remove_file(dir.join("0.bin")).unwrap();
        let r = e.cp.undo(1, 11, &e.trash);
        assert_eq!(r.skipped[0].why, SkipWhy::CopyMissing);
    }

    #[test]
    fn replies_lists_only_turns_with_a_first_message_and_entries() {
        let e = env();
        let f = e.work.join("a.txt");
        {
            let _g = e.cp.begin_turn(1, 10); // changes, but no first message
            change(&e, 1, &f, Some("x"));
        }
        assert!(e.cp.replies(1).is_empty());
        {
            let _g = e.cp.begin_turn(1, 20); // first message, no changes
            e.cp.set_first_message(1, 21);
        }
        assert!(e.cp.replies(1).is_empty());
        {
            let _g = e.cp.begin_turn(1, 30);
            e.cp.set_first_message(1, 31);
            change(&e, 1, &f, Some("y"));
        }
        let r = e.cp.replies(1);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].first_message_id, 31);
    }

    #[test]
    fn set_first_message_is_idempotent() {
        let e = env();
        let _g = e.cp.begin_turn(1, 10);
        e.cp.set_first_message(1, 11);
        e.cp.set_first_message(1, 99);
        assert_eq!(
            e.cp.lock().active.get(&1).unwrap().record.first_message_id,
            Some(11)
        );
    }

    #[test]
    fn a_reply_that_is_still_running_cannot_be_undone() {
        let e = env();
        let a = e.work.join("a.txt");
        std::fs::write(&a, "A").unwrap();
        let _g = e.cp.begin_turn(1, 10);
        e.cp.set_first_message(1, 11);
        change(&e, 1, &a, Some("A2"));
        let r = e.cp.undo(1, 11, &e.trash);
        assert_eq!(r, UndoReport::default());
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "A2");
    }

    #[test]
    fn prune_removes_old_then_oldest_until_under_the_size_cap_and_keeps_the_running_turn() {
        let e = env();
        let f = e.work.join("a.txt");
        std::fs::write(&f, vec![b'x'; 100]).unwrap();
        for (chat, reply) in [(1, 10), (2, 20), (3, 30)] {
            let _g = e.cp.begin_turn(chat, reply);
            e.cp.set_first_message(chat, reply + 1);
            std::fs::write(&f, vec![b'x'; 100]).unwrap();
            change(&e, chat, &f, Some("new"));
            // Make the turns of different ages.
            let (dir, mut r) = e.cp.turns_of(chat).remove(0);
            r.started_at = now_ms() - (4 - chat) * 1000;
            save_record(&dir, &r).unwrap();
        }
        let running = e.cp.begin_turn(4, 40);
        change(&e, 4, &f, Some("again"));
        let sizes = |c| e.cp.turns_of(c).len();
        // Nothing is too old, and everything fits.
        e.cp.prune(now_ms(), KEEP_MS, u64::MAX, None);
        assert_eq!([sizes(1), sizes(2), sizes(3), sizes(4)], [1, 1, 1, 1]);
        // Chat 1 is the oldest and goes first when the size cap bites.
        let one = dir_size(&turn_dirs(&e, 1)[0]);
        e.cp.prune(now_ms(), KEEP_MS, one * 3, None);
        assert_eq!(sizes(1), 0);
        assert_eq!([sizes(2), sizes(3)], [1, 1]);
        // Age: everything is older than the limit except the running turn.
        e.cp.prune(now_ms() + 10 * 1000, 5 * 1000, u64::MAX, None);
        assert_eq!([sizes(2), sizes(3)], [0, 0]);
        assert_eq!(sizes(4), 1);
        drop(running);
    }

    #[test]
    fn prune_removes_folders_of_chats_that_are_gone() {
        let e = env();
        let f = e.work.join("a.txt");
        for chat in [1, 2] {
            let _g = e.cp.begin_turn(chat, 10);
            e.cp.set_first_message(chat, 11);
            change(&e, chat, &f, Some("x"));
            std::fs::remove_file(&f).unwrap();
        }
        let live: HashSet<i64> = [2].into();
        e.cp.prune(now_ms(), KEEP_MS, u64::MAX, Some(&live));
        assert!(e.cp.turns_of(1).is_empty());
        assert_eq!(e.cp.turns_of(2).len(), 1);
    }

    #[test]
    fn delete_chat_removes_its_folder() {
        let e = env();
        let f = e.work.join("a.txt");
        {
            let _g = e.cp.begin_turn(1, 10);
            e.cp.set_first_message(1, 11);
            change(&e, 1, &f, Some("x"));
        }
        e.cp.delete_chat(1);
        assert!(e.cp.turns_of(1).is_empty());
        assert!(!e._t.path().join("cp").join("1").exists());
    }

    #[test]
    fn the_list_round_trips_and_a_corrupt_or_unknown_one_is_skipped() {
        let e = env();
        let f = e.work.join("a.txt");
        std::fs::write(&f, "A").unwrap();
        {
            let _g = e.cp.begin_turn(1, 10);
            e.cp.set_first_message(1, 11);
            change(&e, 1, &f, Some("B"));
            e.cp.note_other(1, OtherKind::Moved, &f, Some(&e.work));
        }
        let (dir, r) = e.cp.turns_of(1).remove(0);
        let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        assert!(text.contains("\"firstMessageId\""));
        let back: TurnRecord = serde_json::from_str(&text).unwrap();
        assert_eq!(back.entries, r.entries);
        assert_eq!(back.others.len(), 1);
        std::fs::write(dir.join(MANIFEST), "{ not json").unwrap();
        assert!(e.cp.replies(1).is_empty());
        std::fs::write(
            dir.join(MANIFEST),
            text.replace("\"version\": 1", "\"version\": 99"),
        )
        .unwrap();
        assert!(e.cp.replies(1).is_empty());
    }

    #[test]
    fn undo_keeps_redo_copy_and_redo_puts_back_created_edited_and_deleted_files() {
        let e = env();
        let edited = e.work.join("edit.txt");
        let created = e.work.join("new.txt");
        let deleted = e.work.join("del.txt");
        std::fs::write(&edited, "before").unwrap();
        std::fs::write(&deleted, "gone").unwrap();
        {
            let _g = e.cp.begin_turn(1, 10);
            e.cp.set_first_message(1, 11);
            change(&e, 1, &edited, Some("after"));
            change(&e, 1, &created, Some("fresh"));
            change(&e, 1, &deleted, None);
        }

        // Undo
        let u = e.cp.undo(1, 11, &e.trash);
        assert_eq!(u.restored.len(), 2);
        assert_eq!(u.removed.len(), 1);
        assert_eq!(std::fs::read_to_string(&edited).unwrap(), "before");
        assert!(!created.exists());
        assert_eq!(std::fs::read_to_string(&deleted).unwrap(), "gone");
        assert!(e.cp.replies(1)[0].undone);

        // Redo puts everything back
        let r = e.cp.redo(1, 11, &e.trash);
        assert_eq!(r.restored.len(), 2);
        assert_eq!(r.removed.len(), 1);
        assert!(r.skipped.is_empty());
        assert_eq!(std::fs::read_to_string(&edited).unwrap(), "after");
        assert_eq!(std::fs::read_to_string(&created).unwrap(), "fresh");
        assert!(!deleted.exists());
        assert!(!e.cp.replies(1)[0].undone);

        // Undo after Redo works again
        let u2 = e.cp.undo(1, 11, &e.trash);
        assert_eq!(u2.restored.len(), 2);
        assert_eq!(u2.removed.len(), 1);
    }

    #[test]
    fn redo_leaves_a_file_changed_after_undo_or_with_corrupt_redo_copy_or_symlink() {
        let e = env();
        let a = e.work.join("a.txt");
        let b = e.work.join("b.txt");
        let c = e.work.join("c.txt");
        std::fs::write(&a, "a0").unwrap();
        std::fs::write(&b, "b0").unwrap();
        std::fs::write(&c, "c0").unwrap();
        {
            let _g = e.cp.begin_turn(1, 10);
            e.cp.set_first_message(1, 11);
            change(&e, 1, &a, Some("a1"));
            change(&e, 1, &b, Some("b1"));
            change(&e, 1, &c, Some("c1"));
        }
        e.cp.undo(1, 11, &e.trash);

        // 1. User modifies `a` after undo -> skipped as ChangedSince
        std::fs::write(&a, "user edit").unwrap();
        // 2. Corrupt redo blob for `b` -> skipped as CopyMissing
        let (dir, rec) = e.cp.turns_of(1).remove(0);
        let b_entry = rec
            .entries
            .iter()
            .find(|x| x.path == b.display().to_string())
            .unwrap();
        let b_blob = b_entry.redo.as_ref().unwrap().blob.clone();
        std::fs::write(dir.join(&b_blob), "tampered").unwrap();
        // 3. Replace `c` with symlink -> refused as ChangedSince
        #[cfg(unix)]
        {
            let target = e.work.join("target.txt");
            std::fs::write(&target, "c0").unwrap();
            std::fs::remove_file(&c).unwrap();
            std::os::unix::fs::symlink(&target, &c).unwrap();
        }

        let r = e.cp.redo(1, 11, &e.trash);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "user edit");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "b0");
        assert!(
            r.skipped
                .iter()
                .any(|s| s.path == a.display().to_string() && s.why == SkipWhy::ChangedSince)
        );
        assert!(
            r.skipped
                .iter()
                .any(|s| s.path == b.display().to_string() && s.why == SkipWhy::CopyMissing)
        );
        #[cfg(unix)]
        assert!(
            r.skipped
                .iter()
                .any(|s| s.path == c.display().to_string() && s.why == SkipWhy::ChangedSince)
        );
    }

    #[test]
    fn redo_guards_running_reply_unknown_fields_and_size_limit() {
        // Running reply cannot be redone
        let e = env();
        let f = e.work.join("f.txt");
        {
            let _g = e.cp.begin_turn(1, 10);
            e.cp.set_first_message(1, 11);
            change(&e, 1, &f, Some("x"));
            let r = e.cp.redo(1, 11, &e.trash);
            assert!(r.restored.is_empty() && r.removed.is_empty() && r.skipped.is_empty());
        }
        // Without an undo, redo does nothing
        let r = e.cp.redo(1, 11, &e.trash);
        assert!(r.restored.is_empty() && r.removed.is_empty() && r.skipped.is_empty());

        // File over max_file is not kept for redo (but still undoes)
        let t = tempfile::tempdir().unwrap();
        let work = t.path().join("work");
        let trash = t.path().join("trash");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&trash).unwrap();
        let cp = Checkpoints::with_limits(t.path().join("cp"), 16);
        let big = work.join("big.txt");
        {
            let _g = cp.begin_turn(1, 10);
            cp.set_first_message(1, 11);
            let p = cp.snapshot(1, &big, Prior::Absent).unwrap();
            let content = "0123456789abcdefghijklmnopqrstuvwxyz";
            std::fs::write(&big, content).unwrap();
            cp.commit(p, Some(sha256_hex(content.as_bytes())), false);
        }
        let u = cp.undo(1, 11, &Disposal::Folder(trash.clone()));
        assert_eq!(u.removed.len(), 1);
        let r = cp.redo(1, 11, &Disposal::Folder(trash));
        assert!(r.restored.is_empty());
        assert_eq!(r.skipped.len(), 1);
        assert_eq!(r.skipped[0].why, SkipWhy::NoCopy);

        // Old turn.json without `redo` and with an unknown field still loads
        let (dir, _) = e.cp.turns_of(1).remove(0);
        let raw = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        let with_extra = raw.replace(
            "\"undone\": false",
            "\"undone\": false, \"futureField\": 42",
        );
        let parsed: TurnRecord = serde_json::from_str(&with_extra).unwrap();
        assert_eq!(parsed.entries[0].redo, None);
    }

    #[test]
    fn diff_shows_text_changes_after_reply_and_after_undo_and_refuses_bad_cases() {
        let e = env();
        let txt = e.work.join("note.txt");
        let bin = e.work.join("pic.bin");
        let other = e.work.join("other.txt");
        std::fs::write(&txt, "line1\nold\nline3\n").unwrap();
        std::fs::write(&bin, b"\x89PNG\r\n\x1a\n\0\0").unwrap();
        std::fs::write(&other, "untouched").unwrap();
        {
            let _g = e.cp.begin_turn(1, 10);
            e.cp.set_first_message(1, 11);
            change(&e, 1, &txt, Some("line1\nnew\nline3\n"));
            let p =
                e.cp.snapshot(1, &bin, Prior::Bytes(b"\x89PNG\r\n\x1a\n\0\0"))
                    .unwrap();
            std::fs::write(&bin, b"\x89PNG\r\n\x1a\n\0\x01").unwrap();
            e.cp.commit(p, Some(sha256_hex(b"\x89PNG\r\n\x1a\n\0\x01")), false);
        }

        // Valid text diff before undo
        let d = e.cp.diff(1, 11, &txt.display().to_string()).unwrap();
        assert!(d.contains("-old"));
        assert!(d.contains("+new"));

        // Binary file refused as NotText
        assert_eq!(
            e.cp.diff(1, 11, &bin.display().to_string()),
            Err(DiffError::NotText)
        );

        // Unrelated path refused as NotInReply
        assert_eq!(
            e.cp.diff(1, 11, &other.display().to_string()),
            Err(DiffError::NotInReply)
        );

        // After Undo, diff uses the saved redo copy
        e.cp.undo(1, 11, &e.trash);
        let d_undone = e.cp.diff(1, 11, &txt.display().to_string()).unwrap();
        assert!(d_undone.contains("-old"));
        assert!(d_undone.contains("+new"));

        // Redo, then user modifies file -> ChangedSince
        e.cp.redo(1, 11, &e.trash);
        std::fs::write(&txt, "someone else edited").unwrap();
        assert_eq!(
            e.cp.diff(1, 11, &txt.display().to_string()),
            Err(DiffError::ChangedSince)
        );
    }

    #[test]
    fn still_as_undone_rejects_mismatched_size() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("f.txt");
        std::fs::write(&p, b"hello").unwrap();
        let ok = Before::Saved {
            blob: "copy".into(),
            sha256: sha256_hex(b"hello"),
            bytes: 5,
            mode: None,
        };
        assert!(still_as_undone(&p, &ok));
        let wrong_len = Before::Saved {
            blob: "copy".into(),
            sha256: sha256_hex(b"hello"),
            bytes: 4,
            mode: None,
        };
        assert!(!still_as_undone(&p, &wrong_len));
    }
}
