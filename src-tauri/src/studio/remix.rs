//! Studio Remix (0.8.0): Google Flow–style filmmaking workbench commands.
//!
//! Manages Remix projects (`remix_projects`), persistent multimodal ingredients
//! (`remix_ingredients`: characters, locations, props, styles, reference videos, reference
//! audio), and SceneBuilder timeline clips (`remix_clips`) with safe folder scene export.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{Manager, State};
use tokio::io::AsyncWriteExt;

use crate::commands::only_main_window;
use crate::error::{AppError, AppResult};

use super::manager::StudioManager;

/// Current UTC epoch milliseconds.
fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// Validates and trims a project name.
fn clean_project_name(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::bad_request("Give the Remix project a name."));
    }
    if trimmed.chars().count() > store::MAX_REMIX_PROJECT_NAME {
        return Err(AppError::bad_request(format!(
            "Project name must be {} characters or fewer.",
            store::MAX_REMIX_PROJECT_NAME
        )));
    }
    Ok(trimmed.to_owned())
}

/// Validates and trims an ingredient name.
fn clean_ingredient_name(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::bad_request("Give the ingredient a name."));
    }
    if trimmed.chars().count() > store::MAX_REMIX_INGREDIENT_NAME {
        return Err(AppError::bad_request(format!(
            "Ingredient name must be {} characters or fewer.",
            store::MAX_REMIX_INGREDIENT_NAME
        )));
    }
    Ok(trimmed.to_owned())
}

/// Validates a Remix project aspect ratio against `REMIX_ASPECT_RATIOS`.
fn clean_aspect_ratio(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if !store::REMIX_ASPECT_RATIOS.contains(&trimmed) {
        return Err(AppError::bad_request(format!(
            "Unsupported aspect ratio '{trimmed}'."
        )));
    }
    Ok(trimmed.to_owned())
}

/// Validates a 64-char lowercase SHA-256 reference digest (no path traversal).
fn clean_ref_sha256(raw: &str) -> AppResult<String> {
    if raw.len() != 64 || !raw.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(AppError::bad_request("Invalid media reference digest."));
    }
    Ok(raw.to_owned())
}

/// Validates optional trim bounds (`trim_start_ms >= 0`, and `trim_end_ms > trim_start_ms` if set).
fn validate_trim(start_ms: i64, end_ms: Option<i64>) -> AppResult<()> {
    if start_ms < 0 {
        return Err(AppError::bad_request("Trim start cannot be negative."));
    }
    if let Some(end) = end_ms
        && end <= start_ms
    {
        return Err(AppError::bad_request("Trim end must be after trim start."));
    }
    Ok(())
}

/// Input payload for `studio_remix_update_clip`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateRemixClipInput {
    pub label: Option<String>,
    pub trim_start_ms: Option<i64>,
    #[serde(default, with = "store::double_option")]
    pub trim_end_ms: Option<Option<i64>>,
    pub muted: Option<bool>,
    pub notes: Option<String>,
}

/// Result returned by `studio_remix_export_scene`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemixExportResult {
    pub dir: String,
    pub clip_count: usize,
    pub manifest_path: String,
}

/// Lists all Remix projects, newest updated first, hydrated with ingredients and timeline clips.
#[tauri::command]
pub async fn studio_remix_list_projects(
    window: tauri::WebviewWindow,
    studio: State<'_, Arc<StudioManager>>,
) -> AppResult<Vec<store::RemixProjectFull>> {
    only_main_window(window.label())?;
    Ok(studio.deps().store.list_remix_projects().await?)
}

/// Creates a new Remix project.
#[tauri::command]
pub async fn studio_remix_create_project(
    window: tauri::WebviewWindow,
    studio: State<'_, Arc<StudioManager>>,
    name: String,
    visual_bible: Option<String>,
    aspect_ratio: Option<String>,
) -> AppResult<store::RemixProjectFull> {
    only_main_window(window.label())?;
    let name = clean_project_name(&name)?;
    let aspect_ratio = clean_aspect_ratio(aspect_ratio.as_deref().unwrap_or("16:9"))?;
    let visual_bible = visual_bible.unwrap_or_default().trim().to_owned();
    let project = studio
        .deps()
        .store
        .create_remix_project(store::NewRemixProject {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            visual_bible,
            aspect_ratio,
            now_ms: now_ms(),
        })
        .await?;
    Ok(project)
}

/// Updates an existing Remix project's title, visual bible, or aspect ratio.
#[tauri::command]
pub async fn studio_remix_update_project(
    window: tauri::WebviewWindow,
    studio: State<'_, Arc<StudioManager>>,
    id: String,
    name: Option<String>,
    visual_bible: Option<String>,
    aspect_ratio: Option<String>,
) -> AppResult<store::RemixProject> {
    only_main_window(window.label())?;
    let patch = store::RemixProjectPatch {
        name: name.as_deref().map(clean_project_name).transpose()?,
        visual_bible: visual_bible.map(|v| v.trim().to_owned()),
        aspect_ratio: aspect_ratio
            .as_deref()
            .map(clean_aspect_ratio)
            .transpose()?,
        updated_at: now_ms(),
    };
    studio
        .deps()
        .store
        .update_remix_project(&id, patch)
        .await?
        .ok_or_else(|| AppError::not_found("remix project"))
}

/// Deletes a Remix project and its ingredients and timeline clips.
#[tauri::command]
pub async fn studio_remix_delete_project(
    window: tauri::WebviewWindow,
    studio: State<'_, Arc<StudioManager>>,
    id: String,
) -> AppResult<()> {
    only_main_window(window.label())?;
    studio.deps().store.delete_remix_project(&id).await?;
    Ok(())
}

/// Adds a media asset (image, video, or audio already stored in Studio `refs/`) to a project's
/// Ingredients Bin.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn studio_remix_add_ingredient(
    window: tauri::WebviewWindow,
    studio: State<'_, Arc<StudioManager>>,
    project_id: String,
    kind: store::RemixIngredientKind,
    role: store::RemixIngredientRole,
    name: String,
    ref_sha256: String,
    mime: String,
    output_id: Option<String>,
) -> AppResult<store::RemixIngredient> {
    only_main_window(window.label())?;
    let name = clean_ingredient_name(&name)?;
    let ref_sha256 = clean_ref_sha256(&ref_sha256)?;
    let mime = mime.trim().to_owned();
    if mime.is_empty() || mime.len() > 80 {
        return Err(AppError::bad_request("Invalid media MIME type."));
    }
    if studio
        .deps()
        .store
        .get_remix_project(&project_id)
        .await?
        .is_none()
    {
        return Err(AppError::not_found("remix project"));
    }
    let ingredient = studio
        .deps()
        .store
        .add_remix_ingredient(store::NewRemixIngredient {
            id: uuid::Uuid::new_v4().to_string(),
            project_id,
            kind,
            role,
            name,
            ref_sha256,
            mime,
            output_id,
            now_ms: now_ms(),
        })
        .await?;
    Ok(ingredient)
}

/// Renames or changes the creative role of an ingredient.
#[tauri::command]
pub async fn studio_remix_update_ingredient(
    window: tauri::WebviewWindow,
    studio: State<'_, Arc<StudioManager>>,
    id: String,
    name: Option<String>,
    role: Option<store::RemixIngredientRole>,
) -> AppResult<store::RemixIngredient> {
    only_main_window(window.label())?;
    let patch = store::RemixIngredientPatch {
        name: name.as_deref().map(clean_ingredient_name).transpose()?,
        role,
        updated_at: now_ms(),
    };
    studio
        .deps()
        .store
        .update_remix_ingredient(&id, patch)
        .await?
        .ok_or_else(|| AppError::not_found("remix ingredient"))
}

/// Removes an ingredient from a project's Ingredients Bin.
#[tauri::command]
pub async fn studio_remix_delete_ingredient(
    window: tauri::WebviewWindow,
    studio: State<'_, Arc<StudioManager>>,
    id: String,
) -> AppResult<()> {
    only_main_window(window.label())?;
    studio
        .deps()
        .store
        .delete_remix_ingredient(&id, now_ms())
        .await?;
    Ok(())
}

/// Appends (or inserts at `position`) an existing Studio output onto a project's SceneBuilder timeline.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn studio_remix_add_clip(
    window: tauri::WebviewWindow,
    studio: State<'_, Arc<StudioManager>>,
    project_id: String,
    position: Option<i64>,
    run_id: Option<String>,
    output_id: String,
    label: Option<String>,
    trim_start_ms: Option<i64>,
    trim_end_ms: Option<i64>,
    muted: Option<bool>,
    notes: Option<String>,
) -> AppResult<store::RemixClip> {
    only_main_window(window.label())?;
    if studio
        .deps()
        .store
        .get_remix_project(&project_id)
        .await?
        .is_none()
    {
        return Err(AppError::not_found("remix project"));
    }
    let output = studio
        .deps()
        .store
        .get_creation_output(&output_id)
        .await?
        .ok_or_else(|| AppError::not_found("output"))?;
    let start_ms = trim_start_ms.unwrap_or(0);
    validate_trim(start_ms, trim_end_ms)?;
    let clip = studio
        .deps()
        .store
        .add_remix_clip(store::NewRemixClip {
            id: uuid::Uuid::new_v4().to_string(),
            project_id,
            position,
            run_id: run_id.or(Some(output.run_id)),
            output_id: output.id,
            label: label.unwrap_or_default().trim().to_owned(),
            trim_start_ms: start_ms,
            trim_end_ms,
            muted: muted.unwrap_or(false),
            notes: notes.unwrap_or_default().trim().to_owned(),
            now_ms: now_ms(),
        })
        .await?;
    Ok(clip)
}

/// Updates a timeline clip's label, trim in/out marks, mute state, or notes.
#[tauri::command]
pub async fn studio_remix_update_clip(
    window: tauri::WebviewWindow,
    studio: State<'_, Arc<StudioManager>>,
    id: String,
    patch: UpdateRemixClipInput,
) -> AppResult<store::RemixClip> {
    only_main_window(window.label())?;
    let projects = studio.deps().store.list_remix_projects().await?;
    let current = projects
        .into_iter()
        .flat_map(|p| p.clips)
        .find(|c| c.id == id)
        .ok_or_else(|| AppError::not_found("remix clip"))?;
    let next_start = patch.trim_start_ms.unwrap_or(current.trim_start_ms);
    let next_end = patch.trim_end_ms.unwrap_or(current.trim_end_ms);
    validate_trim(next_start, next_end)?;
    let store_patch = store::RemixClipPatch {
        label: patch.label.map(|v| v.trim().to_owned()),
        trim_start_ms: patch.trim_start_ms,
        trim_end_ms: patch.trim_end_ms,
        muted: patch.muted,
        notes: patch.notes.map(|v| v.trim().to_owned()),
        updated_at: now_ms(),
    };
    studio
        .deps()
        .store
        .update_remix_clip(&id, store_patch)
        .await?
        .ok_or_else(|| AppError::not_found("remix clip"))
}

/// Reorders the timeline clips of `project_id` to match `clip_ids`.
#[tauri::command]
pub async fn studio_remix_reorder_clips(
    window: tauri::WebviewWindow,
    studio: State<'_, Arc<StudioManager>>,
    project_id: String,
    clip_ids: Vec<String>,
) -> AppResult<Vec<store::RemixClip>> {
    only_main_window(window.label())?;
    if studio
        .deps()
        .store
        .get_remix_project(&project_id)
        .await?
        .is_none()
    {
        return Err(AppError::not_found("remix project"));
    }
    Ok(studio
        .deps()
        .store
        .reorder_remix_clips(&project_id, clip_ids, now_ms())
        .await?)
}

/// Removes a clip from a SceneBuilder timeline.
#[tauri::command]
pub async fn studio_remix_remove_clip(
    window: tauri::WebviewWindow,
    studio: State<'_, Arc<StudioManager>>,
    id: String,
) -> AppResult<()> {
    only_main_window(window.label())?;
    studio.deps().store.remove_remix_clip(&id, now_ms()).await?;
    Ok(())
}

/// Exports a Remix project's ordered SceneBuilder clips plus `storyboard.json` into a clean
/// subfolder inside the user-chosen `dir_path` (validated outside app & gallery folders).
#[tauri::command]
pub async fn studio_remix_export_scene(
    window: tauri::WebviewWindow,
    studio: State<'_, Arc<StudioManager>>,
    project_id: String,
    dir_path: String,
) -> AppResult<RemixExportResult> {
    only_main_window(window.label())?;
    let forbidden: Vec<PathBuf> = crate::permissions::forbidden_for_tools(window.app_handle())
        .into_iter()
        .map(PathBuf::from)
        .collect();
    export_scene(&studio, &project_id, &dir_path, &forbidden).await
}

/// Converts a label or project title into a safe ASCII filename slug.
fn slugify(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Validates an export parent directory is absolute, exists, and is outside all `forbidden` roots.
fn validate_export_dir(dir_path: &str, forbidden: &[PathBuf]) -> AppResult<PathBuf> {
    let chosen = Path::new(dir_path);
    if !chosen.is_absolute() {
        return Err(AppError::bad_request(
            "Choose a folder where to export the scene.",
        ));
    }
    let canonical = dunce::canonicalize(chosen)
        .map_err(|_| AppError::bad_request("That folder does not exist. Choose another one."))?;
    if !canonical.is_dir() {
        return Err(AppError::bad_request(
            "That folder does not exist. Choose another one.",
        ));
    }
    for own in forbidden {
        let own = dunce::canonicalize(own).unwrap_or_else(|_| own.clone());
        if canonical.starts_with(&own) {
            return Err(AppError::bad_request(
                "That folder belongs to the app. Choose another one.",
            ));
        }
    }
    Ok(canonical)
}

/// Core testable implementation of `studio_remix_export_scene`.
pub async fn export_scene(
    studio: &StudioManager,
    project_id: &str,
    dir_path: &str,
    forbidden: &[PathBuf],
) -> AppResult<RemixExportResult> {
    let full = studio
        .deps()
        .store
        .get_remix_project(project_id)
        .await?
        .ok_or_else(|| AppError::not_found("remix project"))?;
    if full.clips.is_empty() {
        return Err(AppError::bad_request(
            "Add at least one clip to the timeline before exporting.",
        ));
    }

    // Resolve every output & run first so nothing is written if any clip's file is missing.
    let mut resolved = Vec::with_capacity(full.clips.len());
    let mut forbidden_all = forbidden.to_vec();
    forbidden_all.push(studio.gallery().root().to_owned());

    for clip in &full.clips {
        let mut output = studio
            .deps()
            .store
            .get_creation_output(&clip.output_id)
            .await?
            .ok_or_else(|| AppError::not_found("clip output"))?;
        let source = studio.gallery().recorded_file(&output.path);
        output.path = source.display().to_string();
        match tokio::fs::try_exists(&source).await {
            Ok(true) => {}
            Ok(false) => return Err(AppError::not_found("clip media file")),
            Err(e) => return Err(super::errors::not_exported(e.to_string())),
        }
        if let Some(kept_in) = source.parent().and_then(Path::parent) {
            forbidden_all.push(kept_in.to_owned());
        }
        let run = studio.deps().store.get_creation_run(&output.run_id).await?;
        resolved.push((clip.clone(), output, run));
    }

    let base_dir = validate_export_dir(dir_path, &forbidden_all)?;
    let folder_stem = format!("{}-scene", slugify(&full.project.name, "remix"));
    let mut export_dir = base_dir.join(&folder_stem);
    let mut suffix = 2u32;
    loop {
        match tokio::fs::try_exists(&export_dir).await {
            Ok(false) => break,
            Ok(true) => {
                if suffix > 10_000 {
                    return Err(super::errors::not_exported(
                        "Too many exported scene folders already exist here.",
                    ));
                }
                export_dir = base_dir.join(format!("{folder_stem}-{suffix}"));
                suffix = suffix.saturating_add(1);
            }
            Err(e) => return Err(super::errors::not_exported(e.to_string())),
        }
    }
    tokio::fs::create_dir(&export_dir)
        .await
        .map_err(|e| super::errors::not_exported(e.to_string()))?;

    let manifest_path = match write_scene(&export_dir, &full, &resolved).await {
        Ok(path) => path,
        Err(e) => {
            // The folder is this export's own (made just above): a scene that is not whole
            // leaves none of its clips behind.
            if let Err(left) = tokio::fs::remove_dir_all(&export_dir).await {
                tracing::warn!("a scene's unfinished export was not removed: {left}");
            }
            return Err(e);
        }
    };

    Ok(RemixExportResult {
        dir: export_dir.display().to_string(),
        clip_count: resolved.len(),
        manifest_path: manifest_path.display().to_string(),
    })
}

/// A clip of a scene, with its output (its file's whole path in `path`) and the output's run.
type SceneClip = (
    store::RemixClip,
    store::CreationOutput,
    Option<store::CreationRun>,
);

/// Writes `clips` and the storyboard of project `full` into the folder `dir`; gives where the
/// storyboard is. What a failure leaves in `dir` is the caller's to remove.
async fn write_scene(
    dir: &Path,
    full: &store::RemixProjectFull,
    clips: &[SceneClip],
) -> AppResult<PathBuf> {
    let mut manifest_clips = Vec::with_capacity(clips.len());
    for (idx, (clip, output, run)) in clips.iter().enumerate() {
        let src = PathBuf::from(&output.path);
        let ext = src
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
            .unwrap_or("webm");
        let label_slug = slugify(&clip.label, &format!("shot-{}", idx + 1));
        let filename = format!("{:02}-{label_slug}.{ext}", idx + 1);
        let dst = dir.join(&filename);
        let partial = dir.join(format!(".{filename}.{}.part", uuid::Uuid::new_v4()));
        let copied = async {
            tokio::fs::copy(&src, &partial).await?;
            tokio::fs::rename(&partial, &dst).await
        }
        .await;
        if let Err(e) = copied {
            let _ = tokio::fs::remove_file(&partial).await;
            return Err(super::errors::not_exported(e.to_string()));
        }
        manifest_clips.push(json!({
            "position": idx,
            "file": filename,
            "label": clip.label,
            "mime": output.mime,
            "width": output.width,
            "height": output.height,
            "durationMs": output.duration_ms,
            "trimStartMs": clip.trim_start_ms,
            "trimEndMs": clip.trim_end_ms,
            "muted": clip.muted,
            "notes": clip.notes,
            "prompt": run.as_ref().map(|r| &r.prompt),
            "model": run.as_ref().map(|r| &r.model_label),
        }));
    }

    let manifest = json!({
        "format": "harnessui-remix-scene-v1",
        "project": {
            "id": full.project.id,
            "name": full.project.name,
            "aspectRatio": full.project.aspect_ratio,
            "visualBible": full.project.visual_bible,
        },
        "ingredients": full.ingredients.iter().map(|i| json!({
            "name": i.name,
            "kind": i.kind.as_str(),
            "role": i.role.as_str(),
            "mime": i.mime,
        })).collect::<Vec<_>>(),
        "clips": manifest_clips,
    });
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(AppError::internal)?;
    let manifest_path = dir.join("storyboard.json");
    let manifest_part = dir.join(format!(".storyboard.{}.part", uuid::Uuid::new_v4()));
    let wrote = async {
        let mut f = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&manifest_part)
            .await?;
        f.write_all(&manifest_bytes).await?;
        f.flush().await?;
        tokio::fs::rename(&manifest_part, &manifest_path).await
    }
    .await;
    if let Err(e) = wrote {
        let _ = tokio::fs::remove_file(&manifest_part).await;
        return Err(super::errors::not_exported(e.to_string()));
    }

    Ok(manifest_path)
}

#[cfg(test)]
mod tests {
    use agent::media::MediaKind;

    use super::*;
    use crate::studio::commands::tests::{harness, now};
    use crate::studio::test_support::{Scratch, png};

    #[tokio::test]
    async fn export_scene_writes_numbered_clips_and_storyboard_and_refuses_gallery_dir() {
        let dest = Scratch::new();
        let h = harness().await;
        h.seed_run("v1", MediaKind::Video, "dolly in on neon rain", now())
            .await;
        let bytes = png(4, 4);
        let out = h
            .seed_output("v1", "image/png", &bytes, bytes.len() as u64)
            .await;

        let proj = h
            .store
            .create_remix_project(store::NewRemixProject {
                id: "proj-export".into(),
                name: "Cyber Alley".into(),
                visual_bible: "35mm anamorphic rain".into(),
                aspect_ratio: "16:9".into(),
                now_ms: now(),
            })
            .await
            .unwrap();
        h.store
            .add_remix_clip(store::NewRemixClip {
                id: "clip-a".into(),
                project_id: proj.project.id.clone(),
                position: None,
                run_id: Some("v1".into()),
                output_id: out,
                label: "Opening Shot".into(),
                trim_start_ms: 0,
                trim_end_ms: Some(3000),
                muted: false,
                notes: "Hold on neon reflection".into(),
                now_ms: now(),
            })
            .await
            .unwrap();

        // Refuses exporting inside Studio's gallery folder.
        let err = export_scene(
            &h.manager,
            &proj.project.id,
            &h.manager.gallery().root().display().to_string(),
            &[],
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "bad_request");

        // Exports cleanly into a user-chosen folder.
        let res = export_scene(
            &h.manager,
            &proj.project.id,
            &dest.path().display().to_string(),
            &[],
        )
        .await
        .unwrap();
        assert_eq!(res.clip_count, 1);
        assert!(Path::new(&res.manifest_path).is_file());
        assert!(Path::new(&res.dir).join("01-opening-shot.png").is_file());
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&res.manifest_path).unwrap()).unwrap();
        assert_eq!(manifest["project"]["name"], "Cyber Alley");
        assert_eq!(manifest["clips"][0]["prompt"], "dolly in on neon rain");
    }

    #[tokio::test]
    async fn export_scene_fails_without_creating_dir_when_clip_file_is_missing() {
        let dest = Scratch::new();
        let h = harness().await;
        h.seed_run("v-missing", MediaKind::Video, "missing shot", now())
            .await;
        let bytes = png(4, 4);
        let out_id = h
            .seed_output("v-missing", "image/png", &bytes, bytes.len() as u64)
            .await;
        let row = h.store.get_creation_output(&out_id).await.unwrap().unwrap();
        std::fs::remove_file(&row.path).unwrap();

        let proj = h
            .store
            .create_remix_project(store::NewRemixProject {
                id: "proj-missing".into(),
                name: "Missing Media".into(),
                visual_bible: String::new(),
                aspect_ratio: "16:9".into(),
                now_ms: now(),
            })
            .await
            .unwrap();
        h.store
            .add_remix_clip(store::NewRemixClip {
                id: "clip-missing".into(),
                project_id: proj.project.id.clone(),
                position: None,
                run_id: Some("v-missing".into()),
                output_id: out_id,
                label: "Lost".into(),
                trim_start_ms: 0,
                trim_end_ms: None,
                muted: false,
                notes: String::new(),
                now_ms: now(),
            })
            .await
            .unwrap();

        let err = export_scene(
            &h.manager,
            &proj.project.id,
            &dest.path().display().to_string(),
            &[],
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "not_found");
        assert_eq!(std::fs::read_dir(dest.path()).unwrap().count(), 0);
    }

    /// A scene that cannot be exported whole leaves nothing: neither the clips already copied
    /// nor its folder.
    #[tokio::test]
    async fn a_scene_export_that_fails_part_way_leaves_no_folder() {
        let dest = Scratch::new();
        let h = harness().await;
        let bytes = png(4, 4);
        let proj = h
            .store
            .create_remix_project(store::NewRemixProject {
                id: "proj-half".into(),
                name: "Half".into(),
                visual_bible: String::new(),
                aspect_ratio: "16:9".into(),
                now_ms: now(),
            })
            .await
            .unwrap();
        for id in ["first", "second"] {
            h.seed_run(id, MediaKind::Video, "a shot", now()).await;
            let output_id = h
                .seed_output(id, "image/png", &bytes, bytes.len() as u64)
                .await;
            if id == "second" {
                // There, but no file to copy.
                let row = h.store.get_creation_output(&output_id).await.unwrap();
                let path = row.unwrap().path;
                std::fs::remove_file(&path).unwrap();
                std::fs::create_dir(&path).unwrap();
            }
            h.store
                .add_remix_clip(store::NewRemixClip {
                    id: format!("clip-{id}"),
                    project_id: proj.project.id.clone(),
                    position: None,
                    run_id: Some(id.into()),
                    output_id,
                    label: id.into(),
                    trim_start_ms: 0,
                    trim_end_ms: None,
                    muted: false,
                    notes: String::new(),
                    now_ms: now(),
                })
                .await
                .unwrap();
        }
        let to = dest.path().display().to_string();
        let err = export_scene(&h.manager, &proj.project.id, &to, &[])
            .await
            .unwrap_err();
        assert_eq!(err.code, super::super::errors::not_exported("").code);
        assert_eq!(std::fs::read_dir(dest.path()).unwrap().count(), 0);
    }
}
