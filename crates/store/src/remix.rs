//! Studio Remix projects, ingredients bin, and SceneBuilder timeline clips (0.8.0).

use std::collections::BTreeSet;

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;
use crate::error::StoreError;
use crate::ids::sql_enum;

/// Maximum characters allowed for a Remix project name.
pub const MAX_REMIX_PROJECT_NAME: usize = 120;
/// Maximum characters allowed for a Remix ingredient name.
pub const MAX_REMIX_INGREDIENT_NAME: usize = 80;
/// Allowed aspect ratios for a Remix project.
pub const REMIX_ASPECT_RATIOS: &[&str] = &["16:9", "9:16", "1:1", "4:3", "21:9"];

sql_enum!(
    /// Media family of a Remix ingredient.
    RemixIngredientKind, "remix ingredient kind" {
        /// Reference still picture (character, location, prop, style).
        Image => "image",
        /// Reference or motion-transfer video clip.
        Video => "video",
        /// Reference or driving audio clip.
        Audio => "audio",
    }
);

sql_enum!(
    /// Creative role of a Remix ingredient inside a project's Ingredients Bin.
    RemixIngredientRole, "remix ingredient role" {
        /// Subject or cast member.
        Character => "character",
        /// Setting, environment, or background plate.
        Location => "location",
        /// Object, wardrobe, or product prop.
        Prop => "prop",
        /// Visual aesthetic, color palette, or lighting reference.
        Style => "style",
        /// Source video clip for motion transfer / camera remix.
        Motion => "motion",
        /// Voice, music, or SFX reference clip.
        Audio => "audio",
    }
);

/// A Studio Remix project row (`remix_projects`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemixProject {
    /// Project identifier (UUID string).
    pub id: String,
    /// Human-readable project title.
    pub name: String,
    /// Shared visual style / cast / lighting continuity notes prepended or sent to Chat.
    pub visual_bible: String,
    /// Project aspect ratio (`16:9`, `9:16`, `1:1`, `4:3`, `21:9`).
    pub aspect_ratio: String,
    /// Creation timestamp (epoch ms).
    pub created_at: i64,
    /// Last update timestamp (epoch ms).
    pub updated_at: i64,
}

/// One asset saved in a project's Ingredients Bin (`remix_ingredients`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemixIngredient {
    /// Ingredient identifier.
    pub id: String,
    /// Owning Remix project id.
    pub project_id: String,
    /// Media family (`image`, `video`, `audio`).
    pub kind: RemixIngredientKind,
    /// Creative role (`character`, `location`, `prop`, `style`, `motion`, `audio`).
    pub role: RemixIngredientRole,
    /// Short display label used in `@Name` mentions.
    pub name: String,
    /// Content hash under Studio's `refs/` folder (64 lowercase hex characters).
    pub ref_sha256: String,
    /// MIME type of the stored reference file.
    pub mime: String,
    /// Optional Studio gallery output id if imported from a generated run.
    pub output_id: Option<String>,
    /// Creation timestamp (epoch ms).
    pub created_at: i64,
}

/// One ordered shot on a project's SceneBuilder timeline (`remix_clips`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemixClip {
    /// Clip identifier.
    pub id: String,
    /// Owning Remix project id.
    pub project_id: String,
    /// 0-based playback order in the scene.
    pub position: i64,
    /// Studio run id that produced this clip, when known.
    pub run_id: Option<String>,
    /// Studio output id pointing to the gallery video/picture file.
    pub output_id: String,
    /// Short shot label shown on the timeline card.
    pub label: String,
    /// Trim in-point in milliseconds (`>= 0`).
    pub trim_start_ms: i64,
    /// Optional trim out-point in milliseconds (`None` = play to end).
    pub trim_end_ms: Option<i64>,
    /// Whether this clip's audio track is muted during continuous playback.
    pub muted: bool,
    /// Director notes / prompt summary for storyboard export.
    pub notes: String,
    /// Creation timestamp (epoch ms).
    pub created_at: i64,
}

/// A full Remix project hydrated with its ingredients and ordered timeline clips.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemixProjectFull {
    /// Project header.
    pub project: RemixProject,
    /// Project's saved ingredients, oldest first.
    pub ingredients: Vec<RemixIngredient>,
    /// Project's timeline clips, ordered by `position ASC`.
    pub clips: Vec<RemixClip>,
}

/// Fields to create a new Remix project.
#[derive(Debug, Clone)]
pub struct NewRemixProject {
    /// Project identifier.
    pub id: String,
    /// Project name (trimmed, 1..=120 chars).
    pub name: String,
    /// Optional visual bible text.
    pub visual_bible: String,
    /// Aspect ratio (`16:9`, `9:16`, `1:1`, `4:3`, `21:9`).
    pub aspect_ratio: String,
    /// Creation timestamp (epoch ms).
    pub now_ms: i64,
}

/// Partial update for an existing Remix project.
#[derive(Debug, Clone, Default)]
pub struct RemixProjectPatch {
    /// New title if changing.
    pub name: Option<String>,
    /// New visual bible notes if changing.
    pub visual_bible: Option<String>,
    /// New aspect ratio if changing.
    pub aspect_ratio: Option<String>,
    /// Timestamp for `updated_at` (epoch ms).
    pub updated_at: i64,
}

/// Fields to add an ingredient to a Remix project.
#[derive(Debug, Clone)]
pub struct NewRemixIngredient {
    /// Ingredient identifier.
    pub id: String,
    /// Owning project id.
    pub project_id: String,
    /// Media family.
    pub kind: RemixIngredientKind,
    /// Creative role.
    pub role: RemixIngredientRole,
    /// Display name (trimmed, 1..=80 chars).
    pub name: String,
    /// SHA-256 of the file stored in `refs/`.
    pub ref_sha256: String,
    /// Sniffed MIME type.
    pub mime: String,
    /// Optional gallery output id.
    pub output_id: Option<String>,
    /// Creation timestamp (epoch ms).
    pub now_ms: i64,
}

/// Partial update for a Remix ingredient.
#[derive(Debug, Clone, Default)]
pub struct RemixIngredientPatch {
    /// New display name.
    pub name: Option<String>,
    /// New role.
    pub role: Option<RemixIngredientRole>,
    /// Timestamp to touch parent project's `updated_at`.
    pub updated_at: i64,
}

/// Fields to append a clip to a Remix project's SceneBuilder timeline.
#[derive(Debug, Clone)]
pub struct NewRemixClip {
    /// Clip identifier.
    pub id: String,
    /// Owning project id.
    pub project_id: String,
    /// Optional explicit insert index (`None` appends at end).
    pub position: Option<i64>,
    /// Optional Studio run id.
    pub run_id: Option<String>,
    /// Studio gallery output id.
    pub output_id: String,
    /// Optional shot label.
    pub label: String,
    /// Trim in-point (ms).
    pub trim_start_ms: i64,
    /// Optional trim out-point (ms).
    pub trim_end_ms: Option<i64>,
    /// Whether muted.
    pub muted: bool,
    /// Optional shot notes.
    pub notes: String,
    /// Creation timestamp (epoch ms).
    pub now_ms: i64,
}

/// Partial update for a SceneBuilder clip.
#[derive(Debug, Clone, Default)]
pub struct RemixClipPatch {
    /// New shot label.
    pub label: Option<String>,
    /// New trim in-point (ms).
    pub trim_start_ms: Option<i64>,
    /// Outer `Some` updates `trim_end_ms` (inner `None` clears the out-point).
    pub trim_end_ms: Option<Option<i64>>,
    /// New mute state.
    pub muted: Option<bool>,
    /// New shot notes.
    pub notes: Option<String>,
    /// Timestamp to touch parent project's `updated_at`.
    pub updated_at: i64,
}

const PROJECT_COLS: &str = "id, name, visual_bible, aspect_ratio, created_at, updated_at";
const INGREDIENT_COLS: &str =
    "id, project_id, kind, role, name, ref_sha256, mime, output_id, created_at";
const CLIP_COLS: &str = "id, project_id, position, run_id, output_id, label, trim_start_ms, trim_end_ms, muted, notes, created_at";

fn project_from_row(r: &Row<'_>) -> rusqlite::Result<RemixProject> {
    Ok(RemixProject {
        id: r.get(0)?,
        name: r.get(1)?,
        visual_bible: r.get(2)?,
        aspect_ratio: r.get(3)?,
        created_at: r.get(4)?,
        updated_at: r.get(5)?,
    })
}

fn ingredient_from_row(r: &Row<'_>) -> rusqlite::Result<RemixIngredient> {
    let kind_s: String = r.get(2)?;
    let role_s: String = r.get(3)?;
    let kind = kind_s.parse().map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(e))
    })?;
    let role = role_s.parse().map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(3, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(RemixIngredient {
        id: r.get(0)?,
        project_id: r.get(1)?,
        kind,
        role,
        name: r.get(4)?,
        ref_sha256: r.get(5)?,
        mime: r.get(6)?,
        output_id: r.get(7)?,
        created_at: r.get(8)?,
    })
}

fn clip_from_row(r: &Row<'_>) -> rusqlite::Result<RemixClip> {
    let muted: i64 = r.get(8)?;
    Ok(RemixClip {
        id: r.get(0)?,
        project_id: r.get(1)?,
        position: r.get(2)?,
        run_id: r.get(3)?,
        output_id: r.get(4)?,
        label: r.get(5)?,
        trim_start_ms: r.get(6)?,
        trim_end_ms: r.get(7)?,
        muted: muted != 0,
        notes: r.get(9)?,
        created_at: r.get(10)?,
    })
}

fn load_ingredients(
    conn: &Connection,
    project_id: &str,
) -> Result<Vec<RemixIngredient>, StoreError> {
    let sql = format!(
        "SELECT {INGREDIENT_COLS} FROM remix_ingredients WHERE project_id = ?1 \
         ORDER BY created_at ASC, id ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([project_id], ingredient_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn load_clips(conn: &Connection, project_id: &str) -> Result<Vec<RemixClip>, StoreError> {
    let sql = format!(
        "SELECT {CLIP_COLS} FROM remix_clips WHERE project_id = ?1 \
         ORDER BY position ASC, created_at ASC, id ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([project_id], clip_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn get_project_row(conn: &Connection, id: &str) -> Result<Option<RemixProject>, StoreError> {
    let sql = format!("SELECT {PROJECT_COLS} FROM remix_projects WHERE id = ?1");
    Ok(conn.query_row(&sql, [id], project_from_row).optional()?)
}

fn get_project_full(conn: &Connection, id: &str) -> Result<Option<RemixProjectFull>, StoreError> {
    let Some(project) = get_project_row(conn, id)? else {
        return Ok(None);
    };
    let ingredients = load_ingredients(conn, &project.id)?;
    let clips = load_clips(conn, &project.id)?;
    Ok(Some(RemixProjectFull {
        project,
        ingredients,
        clips,
    }))
}

fn touch_project(conn: &Connection, project_id: &str, updated_at: i64) -> Result<(), StoreError> {
    conn.execute(
        "UPDATE remix_projects SET updated_at = ?1 WHERE id = ?2",
        params![updated_at, project_id],
    )?;
    Ok(())
}

impl Store {
    /// Lists all Remix projects, most recently updated first, with their ingredients and clips.
    pub async fn list_remix_projects(&self) -> Result<Vec<RemixProjectFull>, StoreError> {
        self.call(|c| {
            let sql = format!(
                "SELECT {PROJECT_COLS} FROM remix_projects ORDER BY updated_at DESC, id DESC"
            );
            let mut stmt = c.prepare(&sql)?;
            let projects: Vec<RemixProject> = stmt
                .query_map([], project_from_row)?
                .collect::<Result<_, _>>()?;
            let mut out = Vec::with_capacity(projects.len());
            for project in projects {
                let ingredients = load_ingredients(c, &project.id)?;
                let clips = load_clips(c, &project.id)?;
                out.push(RemixProjectFull {
                    project,
                    ingredients,
                    clips,
                });
            }
            Ok(out)
        })
        .await
    }

    /// Reads one Remix project by id, with its ingredients and ordered clips.
    pub async fn get_remix_project(
        &self,
        id: &str,
    ) -> Result<Option<RemixProjectFull>, StoreError> {
        let id = id.to_owned();
        self.call(move |c| get_project_full(c, &id)).await
    }

    /// Creates a new Remix project.
    pub async fn create_remix_project(
        &self,
        input: NewRemixProject,
    ) -> Result<RemixProjectFull, StoreError> {
        self.call(move |c| {
            c.execute(
                "INSERT INTO remix_projects (id, name, visual_bible, aspect_ratio, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    input.id,
                    input.name,
                    input.visual_bible,
                    input.aspect_ratio,
                    input.now_ms,
                    input.now_ms,
                ],
            )?;
            Ok(RemixProjectFull {
                project: RemixProject {
                    id: input.id,
                    name: input.name,
                    visual_bible: input.visual_bible,
                    aspect_ratio: input.aspect_ratio,
                    created_at: input.now_ms,
                    updated_at: input.now_ms,
                },
                ingredients: Vec::new(),
                clips: Vec::new(),
            })
        })
        .await
    }

    /// Updates a Remix project's title, visual bible, or aspect ratio.
    pub async fn update_remix_project(
        &self,
        id: &str,
        patch: RemixProjectPatch,
    ) -> Result<Option<RemixProject>, StoreError> {
        let id = id.to_owned();
        self.call(move |c| {
            let Some(mut cur) = get_project_row(c, &id)? else {
                return Ok(None);
            };
            if let Some(name) = patch.name {
                cur.name = name;
            }
            if let Some(bible) = patch.visual_bible {
                cur.visual_bible = bible;
            }
            if let Some(ratio) = patch.aspect_ratio {
                cur.aspect_ratio = ratio;
            }
            cur.updated_at = patch.updated_at;
            c.execute(
                "UPDATE remix_projects SET name = ?1, visual_bible = ?2, aspect_ratio = ?3, updated_at = ?4
                 WHERE id = ?5",
                params![cur.name, cur.visual_bible, cur.aspect_ratio, cur.updated_at, cur.id],
            )?;
            Ok(Some(cur))
        })
        .await
    }

    /// Deletes a Remix project and cascades to its ingredients and clips. Returns `true` if a row was deleted.
    pub async fn delete_remix_project(&self, id: &str) -> Result<bool, StoreError> {
        let id = id.to_owned();
        self.call(move |c| {
            let n = c.execute("DELETE FROM remix_projects WHERE id = ?1", [&id])?;
            Ok(n > 0)
        })
        .await
    }

    /// Adds a media ingredient to a Remix project's Ingredients Bin.
    pub async fn add_remix_ingredient(
        &self,
        input: NewRemixIngredient,
    ) -> Result<RemixIngredient, StoreError> {
        self.call(move |c| {
            let tx = c.transaction()?;
            tx.execute(
                "INSERT INTO remix_ingredients
                 (id, project_id, kind, role, name, ref_sha256, mime, output_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    input.id,
                    input.project_id,
                    input.kind.as_str(),
                    input.role.as_str(),
                    input.name,
                    input.ref_sha256,
                    input.mime,
                    input.output_id,
                    input.now_ms,
                ],
            )?;
            touch_project(&tx, &input.project_id, input.now_ms)?;
            tx.commit()?;
            Ok(RemixIngredient {
                id: input.id,
                project_id: input.project_id,
                kind: input.kind,
                role: input.role,
                name: input.name,
                ref_sha256: input.ref_sha256,
                mime: input.mime,
                output_id: input.output_id,
                created_at: input.now_ms,
            })
        })
        .await
    }

    /// Renames or re-tags an ingredient in a Remix project.
    pub async fn update_remix_ingredient(
        &self,
        id: &str,
        patch: RemixIngredientPatch,
    ) -> Result<Option<RemixIngredient>, StoreError> {
        let id = id.to_owned();
        self.call(move |c| {
            let sql = format!("SELECT {INGREDIENT_COLS} FROM remix_ingredients WHERE id = ?1");
            let Some(mut cur) = c.query_row(&sql, [&id], ingredient_from_row).optional()? else {
                return Ok(None);
            };
            if let Some(name) = patch.name {
                cur.name = name;
            }
            if let Some(role) = patch.role {
                cur.role = role;
            }
            let tx = c.transaction()?;
            tx.execute(
                "UPDATE remix_ingredients SET name = ?1, role = ?2 WHERE id = ?3",
                params![cur.name, cur.role.as_str(), cur.id],
            )?;
            touch_project(&tx, &cur.project_id, patch.updated_at)?;
            tx.commit()?;
            Ok(Some(cur))
        })
        .await
    }

    /// Removes an ingredient from a Remix project.
    pub async fn delete_remix_ingredient(&self, id: &str, now_ms: i64) -> Result<bool, StoreError> {
        let id = id.to_owned();
        self.call(move |c| {
            let tx = c.transaction()?;
            let project_id: Option<String> = tx
                .query_row(
                    "SELECT project_id FROM remix_ingredients WHERE id = ?1",
                    [&id],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(project_id) = project_id else {
                return Ok(false);
            };
            tx.execute("DELETE FROM remix_ingredients WHERE id = ?1", [&id])?;
            touch_project(&tx, &project_id, now_ms)?;
            tx.commit()?;
            Ok(true)
        })
        .await
    }

    /// Appends (or inserts at `position`) a clip onto a project's SceneBuilder timeline.
    pub async fn add_remix_clip(&self, input: NewRemixClip) -> Result<RemixClip, StoreError> {
        self.call(move |c| {
            let tx = c.transaction()?;
            let next_pos: i64 = tx.query_row(
                "SELECT COALESCE(MAX(position) + 1, 0) FROM remix_clips WHERE project_id = ?1",
                [&input.project_id],
                |r| r.get(0),
            )?;
            let pos = input.position.unwrap_or(next_pos).clamp(0, next_pos);
            if pos < next_pos {
                tx.execute(
                    "UPDATE remix_clips SET position = position + 1
                     WHERE project_id = ?1 AND position >= ?2",
                    params![input.project_id, pos],
                )?;
            }
            tx.execute(
                "INSERT INTO remix_clips
                 (id, project_id, position, run_id, output_id, label, trim_start_ms, trim_end_ms, muted, notes, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    input.id,
                    input.project_id,
                    pos,
                    input.run_id,
                    input.output_id,
                    input.label,
                    input.trim_start_ms,
                    input.trim_end_ms,
                    i64::from(input.muted),
                    input.notes,
                    input.now_ms,
                ],
            )?;
            touch_project(&tx, &input.project_id, input.now_ms)?;
            tx.commit()?;
            Ok(RemixClip {
                id: input.id,
                project_id: input.project_id,
                position: pos,
                run_id: input.run_id,
                output_id: input.output_id,
                label: input.label,
                trim_start_ms: input.trim_start_ms,
                trim_end_ms: input.trim_end_ms,
                muted: input.muted,
                notes: input.notes,
                created_at: input.now_ms,
            })
        })
        .await
    }

    /// Updates a SceneBuilder clip's label, trim points, mute flag, or director notes.
    pub async fn update_remix_clip(
        &self,
        id: &str,
        patch: RemixClipPatch,
    ) -> Result<Option<RemixClip>, StoreError> {
        let id = id.to_owned();
        self.call(move |c| {
            let sql = format!("SELECT {CLIP_COLS} FROM remix_clips WHERE id = ?1");
            let Some(mut cur) = c.query_row(&sql, [&id], clip_from_row).optional()? else {
                return Ok(None);
            };
            if let Some(label) = patch.label {
                cur.label = label;
            }
            if let Some(start) = patch.trim_start_ms {
                cur.trim_start_ms = start.max(0);
            }
            if let Some(end) = patch.trim_end_ms {
                cur.trim_end_ms = end.map(|v| v.max(0));
            }
            if let Some(muted) = patch.muted {
                cur.muted = muted;
            }
            if let Some(notes) = patch.notes {
                cur.notes = notes;
            }
            let tx = c.transaction()?;
            tx.execute(
                "UPDATE remix_clips
                 SET label = ?1, trim_start_ms = ?2, trim_end_ms = ?3, muted = ?4, notes = ?5
                 WHERE id = ?6",
                params![
                    cur.label,
                    cur.trim_start_ms,
                    cur.trim_end_ms,
                    i64::from(cur.muted),
                    cur.notes,
                    cur.id,
                ],
            )?;
            touch_project(&tx, &cur.project_id, patch.updated_at)?;
            tx.commit()?;
            Ok(Some(cur))
        })
        .await
    }

    /// Reorders the timeline clips of `project_id` according to `clip_ids`, appending any clips
    /// belonging to the project that were not named in `clip_ids` in their existing order.
    pub async fn reorder_remix_clips(
        &self,
        project_id: &str,
        clip_ids: Vec<String>,
        now_ms: i64,
    ) -> Result<Vec<RemixClip>, StoreError> {
        let project_id = project_id.to_owned();
        self.call(move |c| {
            let tx = c.transaction()?;
            let existing = load_clips(&tx, &project_id)?;
            let existing_ids: Vec<String> = existing.iter().map(|c| c.id.clone()).collect();
            let mut ordered: Vec<String> = Vec::with_capacity(existing.len());
            for id in clip_ids {
                if existing_ids.contains(&id) && !ordered.contains(&id) {
                    ordered.push(id);
                }
            }
            for id in existing_ids {
                if !ordered.contains(&id) {
                    ordered.push(id);
                }
            }
            {
                let mut stmt = tx.prepare(
                    "UPDATE remix_clips SET position = ?1 WHERE id = ?2 AND project_id = ?3",
                )?;
                for (pos, id) in ordered.iter().enumerate() {
                    stmt.execute(params![pos as i64, id, project_id])?;
                }
            }
            touch_project(&tx, &project_id, now_ms)?;
            let updated = load_clips(&tx, &project_id)?;
            tx.commit()?;
            Ok(updated)
        })
        .await
    }

    /// Removes a clip from a project's timeline and compacts remaining positions to `0..n`.
    pub async fn remove_remix_clip(&self, id: &str, now_ms: i64) -> Result<bool, StoreError> {
        let id = id.to_owned();
        self.call(move |c| {
            let tx = c.transaction()?;
            let project_id: Option<String> = tx
                .query_row(
                    "SELECT project_id FROM remix_clips WHERE id = ?1",
                    [&id],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(project_id) = project_id else {
                return Ok(false);
            };
            tx.execute("DELETE FROM remix_clips WHERE id = ?1", [&id])?;
            let remaining = load_clips(&tx, &project_id)?;
            {
                let mut stmt = tx.prepare("UPDATE remix_clips SET position = ?1 WHERE id = ?2")?;
                for (pos, clip) in remaining.iter().enumerate() {
                    stmt.execute(params![pos as i64, clip.id])?;
                }
            }
            touch_project(&tx, &project_id, now_ms)?;
            tx.commit()?;
            Ok(true)
        })
        .await
    }

    /// Returns the SHA-256 hashes of every Remix ingredient currently stored, so Studio's
    /// startup `refs/` sweep never deletes media still used by a Remix project.
    pub async fn remix_ref_hashes(&self) -> Result<BTreeSet<String>, StoreError> {
        self.call(|c| {
            let mut stmt = c.prepare("SELECT DISTINCT ref_sha256 FROM remix_ingredients")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            let mut out = BTreeSet::new();
            for row in rows {
                out.insert(row?);
            }
            Ok(out)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn remix_project_ingredients_and_clips_round_trip() {
        let store = Store::open_in_memory().unwrap();
        let created = store
            .create_remix_project(NewRemixProject {
                id: "proj-1".into(),
                name: "Neon Alley Film".into(),
                visual_bible: "Rain-slicked cyber-noir alley, anamorphic 35mm, teal & amber".into(),
                aspect_ratio: "16:9".into(),
                now_ms: 1_000,
            })
            .await
            .unwrap();
        assert_eq!(created.project.name, "Neon Alley Film");
        assert!(created.ingredients.is_empty());
        assert!(created.clips.is_empty());

        let sha = "a".repeat(64);
        let ing = store
            .add_remix_ingredient(NewRemixIngredient {
                id: "ing-1".into(),
                project_id: "proj-1".into(),
                kind: RemixIngredientKind::Image,
                role: RemixIngredientRole::Character,
                name: "Maya".into(),
                ref_sha256: sha.clone(),
                mime: "image/png".into(),
                output_id: None,
                now_ms: 1_100,
            })
            .await
            .unwrap();
        assert_eq!(ing.role, RemixIngredientRole::Character);

        let hashes = store.remix_ref_hashes().await.unwrap();
        assert!(hashes.contains(&sha));

        let c1 = store
            .add_remix_clip(NewRemixClip {
                id: "clip-1".into(),
                project_id: "proj-1".into(),
                position: None,
                run_id: Some("run-1".into()),
                output_id: "out-1".into(),
                label: "Opening dolly".into(),
                trim_start_ms: 0,
                trim_end_ms: Some(4_500),
                muted: false,
                notes: "Wide establishing shot".into(),
                now_ms: 1_200,
            })
            .await
            .unwrap();
        let c2 = store
            .add_remix_clip(NewRemixClip {
                id: "clip-2".into(),
                project_id: "proj-1".into(),
                position: None,
                run_id: Some("run-2".into()),
                output_id: "out-2".into(),
                label: "Close-up turn".into(),
                trim_start_ms: 250,
                trim_end_ms: None,
                muted: true,
                notes: String::new(),
                now_ms: 1_300,
            })
            .await
            .unwrap();
        assert_eq!(c1.position, 0);
        assert_eq!(c2.position, 1);

        let reordered = store
            .reorder_remix_clips("proj-1", vec!["clip-2".into(), "clip-1".into()], 1_400)
            .await
            .unwrap();
        assert_eq!(
            reordered.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            vec!["clip-2", "clip-1"]
        );
        assert_eq!(reordered[0].position, 0);
        assert_eq!(reordered[1].position, 1);

        let updated = store
            .update_remix_clip(
                "clip-1",
                RemixClipPatch {
                    trim_start_ms: Some(500),
                    trim_end_ms: Some(None),
                    muted: Some(true),
                    updated_at: 1_500,
                    ..Default::default()
                },
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated.trim_start_ms, 500);
        assert_eq!(updated.trim_end_ms, None);
        assert!(updated.muted);

        assert!(store.remove_remix_clip("clip-2", 1_600).await.unwrap());
        let full = store.get_remix_project("proj-1").await.unwrap().unwrap();
        assert_eq!(full.clips.len(), 1);
        assert_eq!(full.clips[0].id, "clip-1");
        assert_eq!(full.clips[0].position, 0);

        assert!(store.delete_remix_project("proj-1").await.unwrap());
        assert!(store.get_remix_project("proj-1").await.unwrap().is_none());
        assert!(store.remix_ref_hashes().await.unwrap().is_empty());
    }
}
