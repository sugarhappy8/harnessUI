//! A person's own voice model files (0.3.0, design 6.3 "Bring your own"): what they are
//! (`voice_inspect_files`) and adding them (`voice_add_files`).
//!
//! - **What they are.** One or two paths, untrusted input from the webview: each made
//!   canonical, a regular file whose name ends in `.gguf`. Which is the model file (the
//!   backbone) and which the speech part (the mmproj) is told by their headers, never by their
//!   names; with one file, the other half is looked for beside it, by the headers there. The
//!   verdict is the one a download gets (`voice::judge_pair`).
//! - **Adding them.** The verdict is read again and must say Voice can run the pair. Each file
//!   inside the models folder is used where it is; any other is copied into
//!   `<models>/@imported/<SHA-256, 16 characters>/<its name>` or used where it is, as Studio's
//!   import does (`studio::import::copy_in`), hashed as it is read. A file used where it is is
//!   the person's (`local`): no delete ever removes it. Only the app's copies go, when nothing
//!   uses them. The model's id is `local:` and 16 characters of the SHA-256 of both files'.
//! - **Privacy.** No log line, error or event names a person's folder or file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use models::voice::{CantRun, VoiceVerdict};
use sha2::{Digest, Sha256};
use store::{VoiceFile, VoiceModelRow, VoiceSource};
use tauri::{AppHandle, Emitter, State};

use super::dto::{VoiceFilesInspection, VoiceModel};
use super::errors;
use super::models::{
    BACKBONE_PREFIX, MODELS_CHANGED, model_dto, recorded_path, save_checked, verdict_of_files,
};
use super::search::{file_stem, plain_words};
use crate::commands::only_main_window;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::studio::import::{
    ImportMode, ImportStage, ProgressSink, Report, copy_in, inside_models, read_through,
    remove_unused_copy,
};

/// The most files beside a picked one whose headers are read to find its other half.
const SIBLINGS_MOST: usize = 64;

/// The most names ending in `.gguf` beside a picked file that are looked at further (their
/// size, then some headers), so of a folder of thousands only its list of names is read whole
/// (Task VB; Task FW2 takes them after putting them in order).
const SIBLINGS_SEEN: usize = 256;

// ---- commands ----------------------------------------------------------------------------------

/// What the one or two files at `paths` are: the model file and the speech part (with one
/// path, the other half found beside it), the verdict, the name the model would get, their
/// size, and whether both are in the models folder already.
#[tauri::command]
pub async fn voice_inspect_files(
    window: tauri::WebviewWindow,
    app: AppHandle,
    paths: Vec<String>,
) -> AppResult<VoiceFilesInspection> {
    only_main_window(window.label())?;
    let models_dir = crate::hub::models_dir(&app).await;
    inspect(&models_dir, &paths).await
}

/// Adds the model file `backbone` and the speech part `mmproj` as an installed voice model:
/// copied into the models folder (`mode` copy) or used where they are; a file inside the models
/// folder is always used where it is.
#[tauri::command]
pub async fn voice_add_files(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    backbone: String,
    mmproj: String,
    mode: ImportMode,
) -> AppResult<VoiceModel> {
    only_main_window(window.label())?;
    let models_dir = crate::hub::models_dir(&app).await;
    let model = add(
        &state.store,
        &models_dir,
        Path::new(&backbone),
        Path::new(&mmproj),
        mode,
    )
    .await?;
    let _ = app.emit_to(crate::MAIN_WINDOW, MODELS_CHANGED, ());
    Ok(model)
}

// ---- what the files are ------------------------------------------------------------------------

/// A file a person picked (untrusted): made canonical, a regular file whose name ends in
/// `.gguf`; with its size.
fn checked_file(path: &Path) -> AppResult<(PathBuf, u64)> {
    let real = dunce::canonicalize(path).map_err(|_| errors::picked_file_missing())?;
    let meta = std::fs::metadata(&real).map_err(|_| errors::picked_file_missing())?;
    if !meta.is_file() {
        return Err(errors::picked_file_missing());
    }
    if !is_gguf(&real) {
        return Err(errors::not_a_voice_file());
    }
    Ok((real, meta.len()))
}

fn is_gguf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("gguf"))
}

/// What a file's header says it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A model file a speech part can go with (it names its kind and is no mmproj).
    Backbone,
    /// An mmproj.
    Mmproj,
    /// Neither, or a header that does not read.
    Other,
}

/// What the file at `path` is, from its first [`BACKBONE_PREFIX`] (a header's kind and type are
/// its first keys).
fn kind_of(path: &Path) -> Kind {
    use std::io::Read;
    #[cfg(test)]
    note_read(path, false);
    let mut first = Vec::new();
    let read =
        std::fs::File::open(path).and_then(|f| f.take(BACKBONE_PREFIX).read_to_end(&mut first));
    let Ok(header) = read
        .map_err(drop)
        .and_then(|_| models::gguf::read_prefix(&first).map_err(drop))
    else {
        return Kind::Other;
    };
    if header.get_str("general.type") == Some("mmproj") {
        Kind::Mmproj
    } else if header.architecture().is_some_and(|a| !a.is_empty()) {
        Kind::Backbone
    } else {
        Kind::Other
    }
}

/// The verdict of an mmproj alone, read from its whole header (`voice::judge_mmproj`); a
/// header that does not read could not be read.
fn mmproj_verdict(path: &Path) -> VoiceVerdict {
    #[cfg(test)]
    note_read(path, true);
    models::gguf::read_file(path).map_or(
        VoiceVerdict::CantRun {
            reason: CantRun::NotRead,
            projector: None,
        },
        |header| models::voice::judge_mmproj(&header),
    )
}

/// A file with its size and kind, and an mmproj's verdict once it was read
/// ([`mmproj_verdict`]), so its header is read once.
#[derive(Debug, Clone)]
struct Found {
    path: PathBuf,
    size: u64,
    kind: Kind,
    verdict: Option<VoiceVerdict>,
}

impl Found {
    /// An mmproj's verdict, read now unless it was read before.
    fn mmproj_verdict(&mut self) -> &VoiceVerdict {
        self.verdict
            .get_or_insert_with(|| mmproj_verdict(&self.path))
    }
}

/// The other names ending in `.gguf` in `file`'s folder that are UTF-8, at most
/// [`SIBLINGS_SEEN`]: those whose name is `file`'s ([`name_stem`]) first, then by name. Only the folder's list of names is
/// read, whatever order it gives them in, so a file's own other half is never left out of a big
/// folder; no file's size or header is read here (Task FW2).
fn gguf_beside(file: &Path) -> Vec<PathBuf> {
    let Some(folder) = file.parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let stem = name_stem(file);
    let mut names: Vec<(bool, PathBuf)> = entries
        .flatten()
        .map(|e| e.path())
        // A name that is not UTF-8 could not come back from the webview to be added (Task RW2).
        .filter(|path| path.to_str().is_some() && is_gguf(path) && path != file)
        .map(|path| (name_stem(&path) != stem, path))
        .collect();
    names.sort();
    names.truncate(SIBLINGS_SEEN);
    names.into_iter().map(|(_, path)| path).collect()
}

/// The other `.gguf` files in `file`'s folder (of those [`gguf_beside`] gives, at most
/// [`SIBLINGS_MOST`], in its order), each with its size and kind. A link is followed: a model
/// file linked from elsewhere counts as the file it points at.
fn siblings(file: &Path) -> Vec<Found> {
    let mut paths: Vec<(PathBuf, u64)> = gguf_beside(file)
        .into_iter()
        .filter_map(|path| {
            let meta = std::fs::metadata(&path).ok()?;
            meta.is_file().then_some((path, meta.len()))
        })
        .collect();
    paths.truncate(SIBLINGS_MOST);
    paths
        .into_iter()
        .map(|(path, size)| Found {
            kind: kind_of(&path),
            path,
            size,
            verdict: None,
        })
        .collect()
}

/// The other half of `picked` beside it: for a model file, the speech part Voice runs, else any
/// speech part, else any mmproj; for an mmproj, the smallest model file. Each time the one
/// whose name is `picked`'s ([`name_stem`]) comes first, so of two models' files in one folder
/// each goes with its own; then name order (the smaller model file, for an mmproj). The
/// speech part found keeps its verdict.
fn other_half(picked: &Found) -> Option<Found> {
    let beside = siblings(&picked.path);
    let stem = name_stem(&picked.path);
    let not_its_own = |f: &Found| name_stem(&f.path) != stem;
    match picked.kind {
        Kind::Backbone => {
            let mut mmprojs: Vec<Found> = beside
                .into_iter()
                .filter(|f| f.kind == Kind::Mmproj)
                .collect();
            let rank = |f: &mut Found| {
                let tier = match f.mmproj_verdict() {
                    VoiceVerdict::Works { .. } => 0,
                    VoiceVerdict::CantRun {
                        reason: CantRun::NoSpeechPart | CantRun::NotRead,
                        ..
                    } => 2,
                    VoiceVerdict::CantRun { .. } => 1,
                };
                (tier, not_its_own(f))
            };
            let ranks: Vec<(u8, bool)> = mmprojs.iter_mut().map(rank).collect();
            // The first of the best: the files are in name order, the picked file's name first.
            let best = ranks.iter().enumerate().min_by_key(|(_, r)| **r)?.0;
            Some(mmprojs.swap_remove(best))
        }
        Kind::Mmproj => beside
            .into_iter()
            .filter(|f| f.kind == Kind::Backbone)
            .min_by_key(|f| (not_its_own(f), f.size, f.path.clone())),
        Kind::Other => None,
    }
}

/// The body of `voice_inspect_files` with the models folder `models_dir`: one or two paths, told
/// apart by their headers (one path's other half found beside it).
pub(crate) async fn inspect(
    models_dir: &Path,
    paths: &[String],
) -> AppResult<VoiceFilesInspection> {
    if paths.is_empty() || paths.len() > 2 {
        return Err(errors::one_or_two_files());
    }
    let mut picked = Vec::with_capacity(2);
    for path in paths {
        picked.push(checked_file(Path::new(path))?);
    }
    if picked.len() == 2 && picked[0].0 == picked[1].0 {
        return Err(errors::same_file_twice());
    }
    let models_dir = models_dir.to_path_buf();
    tokio::task::spawn_blocking(move || inspect_files(&models_dir, picked))
        .await
        .map_err(|e| AppError::internal(format!("reading the files stopped: {e}")))
}

/// [`inspect`] off the async threads, with the files checked.
fn inspect_files(models_dir: &Path, picked: Vec<(PathBuf, u64)>) -> VoiceFilesInspection {
    let mut found: Vec<Found> = picked
        .into_iter()
        .map(|(path, size)| Found {
            kind: kind_of(&path),
            path,
            size,
            verdict: None,
        })
        .collect();
    if found.len() == 1
        && let Some(other) = other_half(&found[0])
    {
        found.push(other);
    }
    let backbone = found.iter().find(|f| f.kind == Kind::Backbone).cloned();
    // Of two mmprojs picked, the one that speaks; each header read once.
    let mut mmprojs: Vec<Found> = found
        .iter()
        .filter(|f| f.kind == Kind::Mmproj)
        .cloned()
        .collect();
    let speaks = mmprojs
        .iter_mut()
        .position(|f| matches!(f.mmproj_verdict(), VoiceVerdict::Works { .. }));
    let mmproj = speaks
        .or((!mmprojs.is_empty()).then_some(0))
        .map(|at| mmprojs.swap_remove(at));
    let unreadable = found.iter().any(|f| f.kind == Kind::Other);
    let verdict = match (&backbone, mmproj.clone()) {
        // The other file is a model file: the pair's verdict is its speech part's
        // (`voice::judge_pair`).
        (Some(_), Some(mut m)) => m.mmproj_verdict().clone(),
        (None, Some(mut m)) => match m.mmproj_verdict().clone() {
            VoiceVerdict::Works { family, .. } => VoiceVerdict::CantRun {
                reason: CantRun::NoBackbone,
                projector: Some(family),
            },
            cant => cant,
        },
        _ if unreadable => VoiceVerdict::CantRun {
            reason: CantRun::NotRead,
            projector: None,
        },
        _ => VoiceVerdict::CantRun {
            reason: CantRun::NoSpeechPart,
            projector: None,
        },
    };
    let kept: Vec<&Found> = backbone.iter().chain(mmproj.iter()).collect();
    let inside_models = !kept.is_empty() && kept.iter().all(|f| inside_models(models_dir, &f.path));
    let named = backbone.as_ref().or(mmproj.as_ref());
    VoiceFilesInspection {
        backbone: backbone.as_ref().map(|f| f.path.display().to_string()),
        mmproj: mmproj.as_ref().map(|f| f.path.display().to_string()),
        verdict,
        name: named.map(|f| model_name(&f.path)).unwrap_or_default(),
        size_bytes: kept.iter().map(|f| f.size).sum(),
        inside_models,
    }
}

/// A model file's name in parts: its name without its folders and `.gguf` ending, the words of
/// it without its quantization and `mmproj`, and its quantization. The quantization is cut where
/// the name has it, in the name's own spelling (`FP16` in `Kokoro-82M-FP16`, whose label is
/// `F16`), so the label is never left in the words as well (Task RW2).
fn name_parts(path: &Path) -> (String, Vec<String>, Option<String>) {
    let stem = file_stem(&path.to_string_lossy());
    let named = format!("{stem}.gguf");
    let label = models::quant_label(&named);
    let mut words = stem.clone();
    if let Some((start, end)) = models::quant_span(&named)
        && end <= words.len()
    {
        words.replace_range(start..end, " ");
    }
    // A dot parts words, except in a version number ("Soprano-1.1-80M" keeps "1.1").
    let chars: Vec<char> = words.chars().collect();
    let words: String = chars
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let digit = |at: Option<usize>| {
                at.and_then(|at| chars.get(at))
                    .is_some_and(char::is_ascii_digit)
            };
            if c == '.' && !(digit(i.checked_sub(1)) && digit(Some(i + 1))) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let words = words
        .split(['-', '_', ' '])
        .filter(|w| !w.is_empty() && !w.eq_ignore_ascii_case("mmproj"))
        .map(str::to_owned)
        .collect();
    (stem, words, label)
}

/// What a model's files share in their names: the words of a file's name without its
/// quantization and `mmproj`, in lower case (`kokoro 82m` for both `Kokoro-82M-F32.gguf` and
/// `mmproj-Kokoro-82M-F16.gguf`).
fn name_stem(path: &Path) -> String {
    name_parts(path).1.join(" ").to_lowercase()
}

/// The name a model gets from its file: the file's name without its folders, `.gguf` ending
/// and `mmproj`, words apart, with its quantization last (`Kokoro 82M F32`).
pub(crate) fn model_name(path: &Path) -> String {
    let (stem, words, label) = name_parts(path);
    let base = plain_words(&words.join(" "));
    match label {
        Some(label) if base.is_empty() => label,
        Some(label) => format!("{base} {label}"),
        None if base.is_empty() => stem,
        None => base,
    }
}

// ---- adding them --------------------------------------------------------------------------------

/// A file of the model as it ends up: where it is, its size and SHA-256, and whether it is the
/// person's own (used where it is) or the app's copy.
struct Placed {
    path: PathBuf,
    size: u64,
    sha256: String,
    local: bool,
}

/// The body of `voice_add_files`: both files checked, the pair's verdict read from disk and
/// required to say Voice runs it (before anything is copied), each file copied or used where
/// it is ([`place`]), then the row saved (`models::save_checked`, which replaces a row of the
/// same pair). A failure after a copy removes the app's copies no model uses.
pub(crate) async fn add(
    store: &store::Store,
    models_dir: &Path,
    backbone: &Path,
    mmproj: &Path,
    mode: ImportMode,
) -> AppResult<VoiceModel> {
    add_with(store, models_dir, backbone, mmproj, mode, place).await
}

/// How one file of the model ends up ([`place`]; a test's can stop between the two files).
type PlaceFn = fn(&Path, &Path, u64, ImportMode) -> AppResult<Placed>;

/// [`add`] with each file placed by `place`.
async fn add_with(
    store: &store::Store,
    models_dir: &Path,
    backbone: &Path,
    mmproj: &Path,
    mode: ImportMode,
    place: PlaceFn,
) -> AppResult<VoiceModel> {
    let (backbone, backbone_size) = checked_file(backbone)?;
    let (mmproj, mmproj_size) = checked_file(mmproj)?;
    if backbone == mmproj {
        return Err(errors::same_file_twice());
    }
    let verdict = verdict_of_files(&backbone, &mmproj).await?;
    if let VoiceVerdict::CantRun { reason, .. } = verdict {
        return Err(errors::cant_run(reason));
    }
    let dir = models_dir.to_path_buf();
    // The copies this call places, kept outside the task: a task that stops (a panic) cannot
    // hand them back.
    let placed = Arc::new(std::sync::Mutex::new(Vec::<PathBuf>::new()));
    let record = Arc::clone(&placed);
    let joined = tokio::task::spawn_blocking(move || {
        let one = |src: &Path, size: u64| {
            let p = place(&dir, src, size, mode)?;
            if !p.local {
                record
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(p.path.clone());
            }
            Ok::<_, AppError>(p)
        };
        Ok::<_, AppError>((one(&backbone, backbone_size)?, one(&mmproj, mmproj_size)?))
    })
    .await;
    let (b, m) = match joined {
        Ok(Ok(both)) => both,
        failed => {
            let copies = std::mem::take(
                &mut *placed
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            for copy in &copies {
                remove_unused_copy(store, models_dir, copy).await;
            }
            return Err(match failed {
                Ok(Err(e)) => e,
                _ => errors::import_failed("reading the files stopped"),
            });
        }
    };
    let copies: Vec<PathBuf> = [&b, &m]
        .into_iter()
        .filter(|p| !p.local)
        .map(|p| p.path.clone())
        .collect();
    let digest = Sha256::digest(format!("{}\n{}", b.sha256, m.sha256));
    let hex: String = digest.iter().take(8).map(|x| format!("{x:02x}")).collect();
    let file = |p: &Placed| VoiceFile {
        path: recorded(models_dir, &p.path),
        size: p.size,
        sha256: p.sha256.clone(),
        local: p.local,
    };
    let row = VoiceModelRow {
        id: format!("local:{hex}"),
        catalog_id: None,
        name: model_name(&b.path),
        family: String::new(),
        clones: false,
        tried: false,
        voices: None,
        default_voice: None,
        languages: Vec::new(),
        size_bytes: b.size.saturating_add(m.size),
        source: VoiceSource::Import,
        repo: None,
        revision: None,
        backbone: file(&b),
        mmproj: file(&m),
        licence_json: None,
        added_at: String::new(),
    };
    let saved = match save_checked(store, models_dir, verdict, row).await {
        Ok(Ok(row)) => Ok(row),
        Ok(Err(e)) | Err(e) => Err(e),
    };
    match saved {
        Ok(row) => {
            tracing::info!(model = %row.id, "voice model added from the person's files");
            Ok(model_dto(&row))
        }
        Err(e) => {
            for copy in &copies {
                remove_unused_copy(store, models_dir, copy).await;
            }
            Err(e)
        }
    }
}

/// How the file at `path` is recorded on the row ([`recorded_path`]): relative to the models
/// folder when it is inside it, whichever way the folder is spelled (as set, or canonical, as a
/// person's picked file is).
fn recorded(models_dir: &Path, path: &Path) -> String {
    match dunce::canonicalize(models_dir) {
        Ok(root) if !path.starts_with(models_dir) && path.starts_with(&root) => {
            recorded_path(&root, path)
        }
        _ => recorded_path(models_dir, path),
    }
}

/// Where one file of the model ends up: inside the models folder, or with `mode` in-place,
/// where it is (hashed as it is read through); else copied into
/// `<models>/@imported/<SHA-256, 16 characters>/<its name>` (`studio::import::copy_in`). Studio's
/// refusals are given in Voice's words.
fn place(models_dir: &Path, src: &Path, size: u64, mode: ImportMode) -> AppResult<Placed> {
    let sink: ProgressSink = Arc::new(|_| {});
    // The person's path never goes into an event: the report goes nowhere.
    let mut report = Report::new(String::new(), sink);
    let in_place = mode == ImportMode::InPlace || inside_models(models_dir, src);
    let placed = if in_place {
        read_through(src, size, None, ImportStage::Hashing, &mut report).map(|sha256| Placed {
            path: src.to_path_buf(),
            size,
            sha256,
            local: true,
        })
    } else {
        copy_in(src, size, models_dir, &mut report).map(|(path, sha256)| Placed {
            path,
            size,
            sha256,
            local: false,
        })
    };
    placed.map_err(|e| match e.code.as_str() {
        "studio_import_changed" => errors::import_changed(),
        _ => errors::import_failed(e.details),
    })
}

/// Every header read while the tests run (Task FW2; kept below the commands, which the
/// contract test reads up to the first test-only item): the file, and whether its whole header
/// was read (a speech part's verdict) or only its first bytes (what it is).
#[cfg(test)]
static HEADER_READS: std::sync::Mutex<Vec<(PathBuf, bool)>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
fn note_read(path: &Path, whole: bool) {
    HEADER_READS
        .lock()
        .unwrap()
        .push((path.to_path_buf(), whole));
}

#[cfg(test)]
#[path = "import_tests.rs"]
mod tests;
