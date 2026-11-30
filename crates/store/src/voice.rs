//! Voice (app 0.3.0): the voice models installed for the voice engine, and the voices a
//! person made from their own audio.
//!
//! - A **voice model** is one row of `voice_models`: a backbone and the mmproj it speaks
//!   through, each a file checked by its size and SHA-256. It is never in `models`, which
//!   feeds the chat picker, or in `gen_models`. [`Store::voice_model_files`] lists both
//!   files of every model, so a delete in the models folder never removes one a voice model
//!   uses.
//! - A **voice** is one row of `voices`: the record of a reference recording the person
//!   made, with the consent they gave. Its files are under the Voice folder's
//!   `voices/<id>/`; the row holds no path, and nothing of where the audio came from but
//!   each file's SHA-256 and length. No two voices have the same name, however it is typed
//!   (`Mira`, `mira` and `MIRA` are one name), because a "Name:" line must mean one voice.
//! - **Times** are text: RFC 3339 in UTC with milliseconds (`2026-11-30T09:15:02.123Z`,
//!   what `format!("{:.3}", jiff::Timestamp::now())` writes), from the caller's clock. A
//!   time written another way is refused, because the lists are ordered by that text.
//! - **Privacy.** No error from this module carries a name, a text to be spoken or a path:
//!   rows are named by id.

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;
use crate::error::StoreError;
use crate::ids::{sql_enum, sql_u64};

sql_enum!(
    /// Where an installed voice model came from.
    VoiceSource, "voice model source" {
        /// The signed catalog's suggested list.
        Catalog => "catalog",
        /// A Hugging Face search.
        Search => "search",
        /// Files brought from this computer.
        Import => "import",
    }
);

/// One of a voice model's two files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceFile {
    /// Its path: relative to the models folder, or absolute when `local`.
    pub path: String,
    /// Its size in bytes.
    pub size: u64,
    /// Hex SHA-256 of the file.
    pub sha256: String,
    /// A file the person brought, used where it is: the app never deletes it.
    pub local: bool,
}

/// A row of `voice_models`: an installed voice model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceModelRow {
    /// `catalog:<id>`, `repo:<sha16>` or `local:<sha16>`.
    pub id: String,
    /// The signed catalog's entry; `None` for a searched or imported model.
    pub catalog_id: Option<String>,
    /// The name as shown.
    pub name: String,
    /// The mmproj's projector type, for example `kokoro`.
    pub family: String,
    /// Whether it can speak in a voice made from a recording.
    pub clones: bool,
    /// Whether this app's tests have run its family.
    pub tried: bool,
    /// The names of its built-in voices; `None` until the model has been loaded once.
    pub voices: Option<Vec<String>>,
    /// The built-in voice it speaks in when none is chosen.
    pub default_voice: Option<String>,
    /// Language codes; empty when unknown.
    pub languages: Vec<String>,
    /// The two files' total size.
    pub size_bytes: u64,
    /// The suggested list, a Hugging Face search or files from this computer.
    pub source: VoiceSource,
    /// The Hugging Face repository it was downloaded from; `None` when imported.
    pub repo: Option<String>,
    /// The commit it was downloaded at; `None` when imported.
    pub revision: Option<String>,
    /// The model file.
    pub backbone: VoiceFile,
    /// The file it speaks through.
    pub mmproj: VoiceFile,
    /// Its licence, as JSON text; `None` when it has none on record.
    pub licence_json: Option<String>,
    /// When it was added: a UTC time with milliseconds (`2026-11-30T09:15:02.123Z`).
    pub added_at: String,
}

/// A row of `voices`: a voice a person made from their own audio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceRow {
    /// Its id, which also names its folder under the Voice folder's `voices`.
    pub id: String,
    /// The name as shown, and as typed before the colon of a "Name:" line. No two voices
    /// have the same name, however it is typed.
    pub name: String,
    /// The language it speaks, for models that take one.
    pub language: Option<String>,
    /// What the reference says, when the person wrote it down.
    pub transcript: Option<String>,
    /// What it was made from: always `reference`, a recording.
    pub kind: String,
    /// Hex SHA-256 of the reference WAV.
    pub reference_sha256: String,
    /// The reference's length.
    pub seconds: f64,
    /// The audio files it was made from, as JSON text: the SHA-256 and length of each,
    /// never a path or a file name.
    pub sources_json: String,
    /// The version of the consent statement the person ticked.
    pub consent_version: u32,
    /// The statement's words, as they were shown.
    pub consent_text: String,
    /// When the consent was given: a UTC time with milliseconds.
    pub consent_at: String,
    /// When the voice was made: a UTC time with milliseconds.
    pub created_at: String,
}

/// A JSON array of strings read from SQLite: the text is parsed on the way out.
struct StringList(Vec<String>);

impl FromSql for StringList {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        serde_json::from_str(value.as_str()?)
            .map(StringList)
            .map_err(|e| FromSqlError::Other(Box::new(e)))
    }
}

/// Refuses a time not written as this module's times are: RFC 3339 in UTC with
/// milliseconds, exactly what `format!("{:.3}", jiff::Timestamp)` writes. Every time then
/// has the same width, so the order of the text is the order in time.
fn check_time(what: &str, value: &str) -> Result<(), StoreError> {
    let as_written = value
        .parse::<jiff::Timestamp>()
        .ok()
        .map(|t| format!("{t:.3}"));
    if as_written.as_deref() == Some(value) {
        Ok(())
    } else {
        Err(StoreError::InvalidInput(format!(
            "{what} must be a UTC time with milliseconds, like 2026-11-30T09:15:02.123Z"
        )))
    }
}

/// Refuses text that is not JSON, before a JSON column's CHECK does. The text is not
/// repeated in the error.
fn check_json(what: &str, text: &str) -> Result<(), StoreError> {
    match serde_json::from_str::<serde::de::IgnoredAny>(text) {
        Ok(_) => Ok(()),
        Err(_) => Err(StoreError::InvalidInput(format!("{what} must be JSON"))),
    }
}

const VOICE_MODEL_COLUMNS: &str = "id, catalog_id, name, family, clones, tried, voices_json, \
     default_voice, languages_json, size_bytes, source, repo, revision, backbone_path, \
     backbone_size, backbone_sha256, backbone_local, mmproj_path, mmproj_size, mmproj_sha256, \
     mmproj_local, licence_json, added_at";

/// A file's four columns, in a row where they start at column `first`.
fn voice_file_from_row(r: &Row<'_>, first: usize) -> rusqlite::Result<VoiceFile> {
    Ok(VoiceFile {
        path: r.get(first)?,
        size: r.get(first + 1)?,
        sha256: r.get(first + 2)?,
        local: r.get(first + 3)?,
    })
}

fn voice_model_from_row(r: &Row<'_>) -> rusqlite::Result<VoiceModelRow> {
    Ok(VoiceModelRow {
        id: r.get(0)?,
        catalog_id: r.get(1)?,
        name: r.get(2)?,
        family: r.get(3)?,
        clones: r.get(4)?,
        tried: r.get(5)?,
        voices: r.get::<_, Option<StringList>>(6)?.map(|list| list.0),
        default_voice: r.get(7)?,
        languages: r.get::<_, StringList>(8)?.0,
        size_bytes: r.get(9)?,
        source: r.get(10)?,
        repo: r.get(11)?,
        revision: r.get(12)?,
        backbone: voice_file_from_row(r, 13)?,
        mmproj: voice_file_from_row(r, 17)?,
        licence_json: r.get(21)?,
        added_at: r.get(22)?,
    })
}

/// Refuses a voice model without an id or without one of its files' paths: a file with no
/// path would not be listed by [`Store::voice_model_files`], so a delete in the models
/// folder could remove a file this model still uses.
fn check_voice_model(m: &VoiceModelRow) -> Result<(), StoreError> {
    if m.id.is_empty() || m.backbone.path.is_empty() || m.mmproj.path.is_empty() {
        return Err(StoreError::InvalidInput(
            "a voice model needs an id and the paths of its two files".into(),
        ));
    }
    if let Some(licence) = &m.licence_json {
        check_json("a voice model's licence", licence)?;
    }
    check_time("a voice model's added time", &m.added_at)
}

fn insert_voice_model(conn: &Connection, m: VoiceModelRow) -> Result<(), StoreError> {
    check_voice_model(&m)?;
    let voices_json = m.voices.as_ref().map(serde_json::to_string).transpose()?;
    let languages_json = serde_json::to_string(&m.languages)?;
    // Not REPLACE: it deletes the old row first, and the clips made with this model would
    // lose their link to it (`voice_clips.model_id` is ON DELETE SET NULL).
    let sql = format!(
        "INSERT INTO voice_models ({VOICE_MODEL_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, \
         ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23) \
         ON CONFLICT(id) DO UPDATE SET catalog_id = excluded.catalog_id, name = excluded.name, \
         family = excluded.family, clones = excluded.clones, tried = excluded.tried, \
         voices_json = excluded.voices_json, default_voice = excluded.default_voice, \
         languages_json = excluded.languages_json, size_bytes = excluded.size_bytes, \
         source = excluded.source, repo = excluded.repo, revision = excluded.revision, \
         backbone_path = excluded.backbone_path, backbone_size = excluded.backbone_size, \
         backbone_sha256 = excluded.backbone_sha256, backbone_local = excluded.backbone_local, \
         mmproj_path = excluded.mmproj_path, mmproj_size = excluded.mmproj_size, \
         mmproj_sha256 = excluded.mmproj_sha256, mmproj_local = excluded.mmproj_local, \
         licence_json = excluded.licence_json, added_at = excluded.added_at"
    );
    conn.execute(
        &sql,
        params![
            m.id,
            m.catalog_id,
            m.name,
            m.family,
            m.clones,
            m.tried,
            voices_json,
            m.default_voice,
            languages_json,
            sql_u64("size_bytes", m.size_bytes)?,
            m.source,
            m.repo,
            m.revision,
            m.backbone.path,
            sql_u64("the backbone's size", m.backbone.size)?,
            m.backbone.sha256,
            m.backbone.local,
            m.mmproj.path,
            sql_u64("the mmproj's size", m.mmproj.size)?,
            m.mmproj.sha256,
            m.mmproj.local,
            m.licence_json,
            m.added_at
        ],
    )?;
    Ok(())
}

fn get_voice_model(conn: &Connection, id: &str) -> Result<Option<VoiceModelRow>, StoreError> {
    let sql = format!("SELECT {VOICE_MODEL_COLUMNS} FROM voice_models WHERE id = ?1");
    Ok(conn
        .query_row(&sql, [id], voice_model_from_row)
        .optional()?)
}

fn list_voice_models(conn: &Connection) -> Result<Vec<VoiceModelRow>, StoreError> {
    // The rowid breaks a tie between models added in the same millisecond.
    let sql = format!(
        "SELECT {VOICE_MODEL_COLUMNS} FROM voice_models ORDER BY added_at DESC, rowid DESC"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map([], voice_model_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn set_voice_model_voices(
    conn: &Connection,
    id: &str,
    voices: &[String],
    default_voice: Option<&str>,
) -> Result<Option<VoiceModelRow>, StoreError> {
    conn.execute(
        "UPDATE voice_models SET voices_json = ?2, default_voice = ?3 WHERE id = ?1",
        params![id, serde_json::to_string(voices)?, default_voice],
    )?;
    get_voice_model(conn, id)
}

fn delete_voice_model(
    conn: &mut Connection,
    id: &str,
) -> Result<Option<VoiceModelRow>, StoreError> {
    let tx = conn.transaction()?;
    let model = get_voice_model(&tx, id)?;
    if model.is_some() {
        tx.execute("DELETE FROM voice_models WHERE id = ?1", [id])?;
    }
    tx.commit()?;
    Ok(model)
}

fn voice_model_files(conn: &Connection) -> Result<Vec<VoiceFile>, StoreError> {
    let mut stmt = conn.prepare_cached(
        "SELECT backbone_path, backbone_size, backbone_sha256, backbone_local, mmproj_path, \
         mmproj_size, mmproj_sha256, mmproj_local FROM voice_models \
         ORDER BY added_at DESC, rowid DESC",
    )?;
    let pairs = stmt.query_map([], |r| {
        Ok([voice_file_from_row(r, 0)?, voice_file_from_row(r, 4)?])
    })?;
    let mut files = Vec::new();
    for pair in pairs {
        files.extend(pair?);
    }
    Ok(files)
}

const VOICE_COLUMNS: &str = "id, name, language, transcript, kind, reference_sha256, seconds, \
     sources_json, consent_version, consent_text, consent_at, created_at";

/// The one kind of voice there is: made from a reference recording.
const KIND_REFERENCE: &str = "reference";

/// What a taken name is refused with. It does not repeat the name.
const NAME_TAKEN: &str = "another voice already has that name";

fn voice_from_row(r: &Row<'_>) -> rusqlite::Result<VoiceRow> {
    Ok(VoiceRow {
        id: r.get(0)?,
        name: r.get(1)?,
        language: r.get(2)?,
        transcript: r.get(3)?,
        kind: r.get(4)?,
        reference_sha256: r.get(5)?,
        seconds: r.get(6)?,
        sources_json: r.get(7)?,
        consent_version: r.get(8)?,
        consent_text: r.get(9)?,
        consent_at: r.get(10)?,
        created_at: r.get(11)?,
    })
}

/// What a voice's name is unique by (`voices.name_key`): the name in lower case, in any
/// alphabet. SQLite's own `lower()` changes A to Z only, so the key is made here.
fn name_key(name: &str) -> String {
    name.to_lowercase()
}

fn check_voice_name(name: &str) -> Result<(), StoreError> {
    if name.trim().is_empty() {
        return Err(StoreError::InvalidInput("a voice needs a name".into()));
    }
    Ok(())
}

/// Refuses a length that is not a number of seconds, zero or more.
fn check_seconds(what: &str, seconds: f64) -> Result<(), StoreError> {
    if seconds.is_finite() && seconds >= 0.0 {
        Ok(())
    } else {
        Err(StoreError::InvalidInput(format!(
            "{what} must be a number of seconds, zero or more"
        )))
    }
}

fn check_voice(v: &VoiceRow) -> Result<(), StoreError> {
    if v.id.is_empty() {
        return Err(StoreError::InvalidInput("a voice needs an id".into()));
    }
    check_voice_name(&v.name)?;
    if v.kind != KIND_REFERENCE {
        return Err(StoreError::InvalidInput(format!(
            "a voice's kind is {KIND_REFERENCE}"
        )));
    }
    check_seconds("a voice's length", v.seconds)?;
    check_json("a voice's sources", &v.sources_json)?;
    if v.consent_version == 0 || v.consent_text.is_empty() {
        return Err(StoreError::InvalidInput(
            "a voice needs the consent that was given: its version and its words".into(),
        ));
    }
    check_time("a voice's consent time", &v.consent_at)?;
    check_time("a voice's created time", &v.created_at)
}

fn insert_voice(conn: &Connection, v: VoiceRow) -> Result<(), StoreError> {
    check_voice(&v)?;
    let sql = format!(
        "INSERT INTO voices ({VOICE_COLUMNS}, name_key) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"
    );
    let inserted = conn.execute(
        &sql,
        params![
            v.id,
            v.name,
            v.language,
            v.transcript,
            v.kind,
            v.reference_sha256,
            v.seconds,
            v.sources_json,
            v.consent_version,
            v.consent_text,
            v.consent_at,
            v.created_at,
            name_key(&v.name)
        ],
    );
    match inserted {
        Ok(_) => Ok(()),
        Err(e) if StoreError::is_unique_violation(&e) => {
            // The id or the name: say which.
            let id_taken = get_voice(conn, &v.id)?.is_some();
            Err(StoreError::Conflict(if id_taken {
                format!("a voice with the id {} already exists", v.id)
            } else {
                NAME_TAKEN.into()
            }))
        }
        Err(e) => Err(e.into()),
    }
}

fn get_voice(conn: &Connection, id: &str) -> Result<Option<VoiceRow>, StoreError> {
    let sql = format!("SELECT {VOICE_COLUMNS} FROM voices WHERE id = ?1");
    Ok(conn.query_row(&sql, [id], voice_from_row).optional()?)
}

fn get_voice_by_name(conn: &Connection, name: &str) -> Result<Option<VoiceRow>, StoreError> {
    let sql = format!("SELECT {VOICE_COLUMNS} FROM voices WHERE name_key = ?1");
    Ok(conn
        .query_row(&sql, [name_key(name)], voice_from_row)
        .optional()?)
}

fn list_voices(conn: &Connection) -> Result<Vec<VoiceRow>, StoreError> {
    // The rowid breaks a tie between voices made in the same millisecond.
    let sql = format!("SELECT {VOICE_COLUMNS} FROM voices ORDER BY created_at DESC, rowid DESC");
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map([], voice_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn rename_voice(conn: &Connection, id: &str, name: &str) -> Result<Option<VoiceRow>, StoreError> {
    check_voice_name(name)?;
    let renamed = conn.execute(
        "UPDATE voices SET name = ?2, name_key = ?3 WHERE id = ?1",
        params![id, name, name_key(name)],
    );
    match renamed {
        Ok(_) => get_voice(conn, id),
        Err(e) if StoreError::is_unique_violation(&e) => {
            Err(StoreError::Conflict(NAME_TAKEN.into()))
        }
        Err(e) => Err(e.into()),
    }
}

fn delete_voice(conn: &mut Connection, id: &str) -> Result<Option<VoiceRow>, StoreError> {
    let tx = conn.transaction()?;
    let voice = get_voice(&tx, id)?;
    if voice.is_some() {
        tx.execute("DELETE FROM voices WHERE id = ?1", [id])?;
    }
    tx.commit()?;
    Ok(voice)
}

impl Store {
    /// Records an installed voice model. A model added again (the same id) replaces its
    /// row, and the clips made with it keep their link to it.
    ///
    /// An empty id, a file without a path, a licence that is not JSON, or a time not
    /// written as this module's times are, is [`StoreError::InvalidInput`].
    pub async fn insert_voice_model(&self, row: VoiceModelRow) -> Result<(), StoreError> {
        self.call(move |c| insert_voice_model(c, row)).await
    }

    /// Every installed voice model, newest first.
    pub async fn voice_models(&self) -> Result<Vec<VoiceModelRow>, StoreError> {
        self.call(|c| list_voice_models(c)).await
    }

    /// Voice model `id`; `None` when it is not installed.
    pub async fn voice_model(&self, id: &str) -> Result<Option<VoiceModelRow>, StoreError> {
        let id = id.to_owned();
        self.call(move |c| get_voice_model(c, &id)).await
    }

    /// Records the built-in voices of model `id`, read when it was first loaded, and the one
    /// it speaks in when none is chosen. Returns the model as it now is; `None` when it is
    /// not installed.
    pub async fn set_voice_model_voices(
        &self,
        id: &str,
        voices: Vec<String>,
        default_voice: Option<String>,
    ) -> Result<Option<VoiceModelRow>, StoreError> {
        let id = id.to_owned();
        self.call(move |c| set_voice_model_voices(c, &id, &voices, default_voice.as_deref()))
            .await
    }

    /// Forgets voice model `id` and returns it as it was, so the caller can remove the files
    /// nothing else uses; `None` when it was not installed. The files stay on disk, and so
    /// do the clips made with it: each keeps the model's name and loses only its link.
    pub async fn delete_voice_model(&self, id: &str) -> Result<Option<VoiceModelRow>, StoreError> {
        let id = id.to_owned();
        self.call(move |c| delete_voice_model(c, &id)).await
    }

    /// Both files of every installed voice model, the backbone then the mmproj, newest model
    /// first: the files a delete in the models folder must keep. A file two models share is
    /// listed once for each.
    pub async fn voice_model_files(&self) -> Result<Vec<VoiceFile>, StoreError> {
        self.call(|c| voice_model_files(c)).await
    }

    /// Records a voice the person made.
    ///
    /// A name another voice has, however it is typed, or an id that is taken, is
    /// [`StoreError::Conflict`] and changes nothing. An empty id or name, a kind other than
    /// `reference`, a length that is not a number of seconds, sources that are not JSON, a
    /// missing consent (version 0 or no words), or a time not written as this module's
    /// times are, is [`StoreError::InvalidInput`].
    pub async fn insert_voice(&self, row: VoiceRow) -> Result<(), StoreError> {
        self.call(move |c| insert_voice(c, row)).await
    }

    /// Every voice the person made, newest first.
    pub async fn voices(&self) -> Result<Vec<VoiceRow>, StoreError> {
        self.call(|c| list_voices(c)).await
    }

    /// Voice `id`; `None` when there is none.
    pub async fn voice(&self, id: &str) -> Result<Option<VoiceRow>, StoreError> {
        let id = id.to_owned();
        self.call(move |c| get_voice(c, &id)).await
    }

    /// The voice called `name`, however it is typed (`Mira`, `mira` and `MIRA` are one
    /// name); `None` when no voice has that name.
    pub async fn voice_by_name(&self, name: &str) -> Result<Option<VoiceRow>, StoreError> {
        let name = name.to_owned();
        self.call(move |c| get_voice_by_name(c, &name)).await
    }

    /// Gives voice `id` the name `name` and returns the voice as it now is; `None` when
    /// there is no such voice. A name another voice has, however it is typed, is
    /// [`StoreError::Conflict`]; an empty name is [`StoreError::InvalidInput`]; both change
    /// nothing. A voice can take its own name typed another way.
    pub async fn rename_voice(&self, id: &str, name: &str) -> Result<Option<VoiceRow>, StoreError> {
        let (id, name) = (id.to_owned(), name.to_owned());
        self.call(move |c| rename_voice(c, &id, &name)).await
    }

    /// Forgets voice `id` and returns it as it was, so the caller can remove its folder;
    /// `None` when there was none. The clips spoken in it stay as they are.
    pub async fn delete_voice(&self, id: &str) -> Result<Option<VoiceRow>, StoreError> {
        let id = id.to_owned();
        self.call(move |c| delete_voice(c, &id)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Store, StoreError};

    /// The time `ms` milliseconds into a fixed day, written as the Voice tables hold times.
    fn at(ms: i64) -> String {
        let t = jiff::Timestamp::from_millisecond(1_796_030_102_000 + ms).expect("a time");
        format!("{t:.3}")
    }

    fn file(path: &str, size: u64) -> VoiceFile {
        VoiceFile {
            path: path.into(),
            size,
            sha256: format!("{size:064x}"),
            local: false,
        }
    }

    /// A suggested model as `id`, added at `added_ms`, not yet loaded.
    fn model(id: &str, added_ms: i64) -> VoiceModelRow {
        VoiceModelRow {
            id: id.into(),
            catalog_id: id.strip_prefix("catalog:").map(str::to_owned),
            name: "Kokoro 82M".into(),
            family: "kokoro".into(),
            clones: false,
            tried: true,
            voices: None,
            default_voice: None,
            languages: Vec::new(),
            size_bytes: 270_000_000,
            source: VoiceSource::Catalog,
            repo: Some("someone/Kokoro-82M-GGUF".into()),
            revision: Some("0123456789abcdef0123456789abcdef01234567".into()),
            backbone: file(&format!("someone/Kokoro-82M-GGUF/{id}.gguf"), 200_000_000),
            mmproj: file(
                &format!("someone/Kokoro-82M-GGUF/mmproj-{id}.gguf"),
                70_000_000,
            ),
            licence_json: None,
            added_at: at(added_ms),
        }
    }

    /// A model brought from this computer and used where it is, with every field set.
    fn brought_model() -> VoiceModelRow {
        VoiceModelRow {
            catalog_id: None,
            name: "Stimme für Zoë".into(),
            family: "qwen3tts".into(),
            clones: true,
            tried: false,
            voices: Some(vec!["af_heart".into(), "日本語の声".into()]),
            default_voice: Some("af_heart".into()),
            languages: vec!["en".into(), "de".into(), "ja".into()],
            size_bytes: 1_500_000_000,
            source: VoiceSource::Import,
            repo: None,
            revision: None,
            backbone: VoiceFile {
                local: true,
                ..file("C:\\Users\\Zoë\\voices\\qwen3-tts.gguf", 1_000_000_000)
            },
            mmproj: VoiceFile {
                local: true,
                ..file("C:\\Users\\Zoë\\voices\\mmproj-qwen3-tts.gguf", 500_000_000)
            },
            licence_json: Some(r#"{"id":"apache-2.0","name":"Apache 2.0"}"#.into()),
            ..model("local:0123456789abcdef", 2)
        }
    }

    fn ids(models: &[VoiceModelRow]) -> Vec<&str> {
        models.iter().map(|m| m.id.as_str()).collect()
    }

    /// Every field of a voice model reads back as written, the two files with their paths,
    /// sizes, hashes and whether they are used where they are; the list is newest first.
    #[tokio::test]
    async fn a_voice_model_reads_back_as_written() {
        let s = Store::open_in_memory().expect("open");
        let suggested = model("catalog:kokoro-82m", 1);
        let searched = VoiceModelRow {
            source: VoiceSource::Search,
            ..model("repo:fedcba9876543210", 3)
        };
        for m in [&suggested, &brought_model(), &searched] {
            s.insert_voice_model(m.clone()).await.expect("insert");
        }

        assert_eq!(
            s.voice_model("catalog:kokoro-82m").await.expect("get"),
            Some(suggested.clone())
        );
        assert_eq!(
            s.voice_model("local:0123456789abcdef").await.expect("get"),
            Some(brought_model())
        );
        assert_eq!(s.voice_model("catalog:none").await.expect("get"), None);
        let listed = s.voice_models().await.expect("list");
        assert_eq!(
            ids(&listed),
            [
                "repo:fedcba9876543210",
                "local:0123456789abcdef",
                "catalog:kokoro-82m"
            ],
            "newest first"
        );
        assert_eq!(listed, [searched, brought_model(), suggested]);
    }

    /// A model added again replaces its row, which is then the newest; nothing is added.
    #[tokio::test]
    async fn a_voice_model_added_again_replaces_its_row() {
        let s = Store::open_in_memory().expect("open");
        s.insert_voice_model(model("catalog:a", 1))
            .await
            .expect("a");
        s.insert_voice_model(model("catalog:b", 2))
            .await
            .expect("b");
        let again = VoiceModelRow {
            name: "Kokoro 82M (new files)".into(),
            voices: Some(vec!["af_heart".into()]),
            backbone: file("someone/Kokoro-82M-GGUF/v2.gguf", 210_000_000),
            ..model("catalog:a", 3)
        };
        s.insert_voice_model(again.clone()).await.expect("a again");

        let listed = s.voice_models().await.expect("list");
        assert_eq!(
            ids(&listed),
            ["catalog:a", "catalog:b"],
            "replaced, and the newest"
        );
        assert_eq!(listed[0], again);
    }

    /// A voice model needs an id and both its files (a file without its path would not
    /// count as in use), a licence that is JSON, and a time the lists can be ordered by.
    #[tokio::test]
    async fn a_voice_model_needs_an_id_its_two_files_and_a_time_in_the_one_form() {
        let s = Store::open_in_memory().expect("open");
        let good = || model("catalog:a", 1);
        let bad_times = [
            "",
            "yesterday",
            "1796030102000",
            "2026-11-30T09:15:02Z",
            "2026-11-30T09:15:02.1234Z",
            "2026-11-30T10:15:02.123+01:00",
            "2026-11-30 09:15:02.123Z",
        ];
        let mut bad = vec![
            VoiceModelRow {
                id: String::new(),
                ..good()
            },
            VoiceModelRow {
                backbone: file("", 1),
                ..good()
            },
            VoiceModelRow {
                mmproj: file("", 1),
                ..good()
            },
            VoiceModelRow {
                licence_json: Some("apache-2.0".into()),
                ..good()
            },
            VoiceModelRow {
                size_bytes: u64::MAX,
                ..good()
            },
        ];
        bad.extend(bad_times.map(|t| VoiceModelRow {
            added_at: t.into(),
            ..good()
        }));
        for row in bad {
            assert!(
                matches!(
                    s.insert_voice_model(row.clone()).await,
                    Err(StoreError::InvalidInput(_))
                ),
                "{row:?}"
            );
        }
        assert!(s.voice_models().await.expect("list").is_empty());
    }

    /// The built-in voices are recorded once the model has been loaded: a list (which may be
    /// empty: a model with none) and the voice it speaks in by default.
    #[tokio::test]
    async fn a_models_voices_are_recorded_once_it_has_been_loaded() {
        let s = Store::open_in_memory().expect("open");
        s.insert_voice_model(model("catalog:a", 1))
            .await
            .expect("a");
        s.insert_voice_model(model("catalog:b", 2))
            .await
            .expect("b");

        let loaded = s
            .set_voice_model_voices(
                "catalog:a",
                vec!["af_heart".into(), "bm_george".into()],
                Some("af_heart".into()),
            )
            .await
            .expect("set")
            .expect("installed");
        let want = VoiceModelRow {
            voices: Some(vec!["af_heart".into(), "bm_george".into()]),
            default_voice: Some("af_heart".into()),
            ..model("catalog:a", 1)
        };
        assert_eq!(loaded, want);
        assert_eq!(s.voice_model("catalog:a").await.expect("get"), Some(want));
        assert_eq!(
            s.voice_model("catalog:b").await.expect("get"),
            Some(model("catalog:b", 2)),
            "the other model is as it was"
        );

        let none = s
            .set_voice_model_voices("catalog:b", Vec::new(), None)
            .await
            .expect("set")
            .expect("installed");
        assert_eq!(none.voices, Some(Vec::new()), "loaded, and it has none");
        assert_eq!(
            s.set_voice_model_voices("catalog:none", Vec::new(), None)
                .await
                .expect("set"),
            None
        );
    }

    /// Deleting returns the model as it was; the files the models folder must keep are both
    /// files of every model still installed.
    #[tokio::test]
    async fn deleting_a_voice_model_returns_it_and_its_files_no_longer_count() {
        let s = Store::open_in_memory().expect("open");
        assert!(s.voice_model_files().await.expect("files").is_empty());
        s.insert_voice_model(model("catalog:a", 1))
            .await
            .expect("a");
        s.insert_voice_model(brought_model())
            .await
            .expect("brought");
        assert_eq!(
            s.voice_model_files().await.expect("files"),
            [
                brought_model().backbone,
                brought_model().mmproj,
                model("catalog:a", 1).backbone,
                model("catalog:a", 1).mmproj,
            ]
        );

        let gone = s
            .delete_voice_model("local:0123456789abcdef")
            .await
            .expect("delete");
        assert_eq!(gone, Some(brought_model()));
        assert_eq!(
            s.delete_voice_model("local:0123456789abcdef")
                .await
                .expect("delete"),
            None
        );
        assert_eq!(ids(&s.voice_models().await.expect("list")), ["catalog:a"]);
        assert_eq!(
            s.voice_model_files().await.expect("files"),
            [model("catalog:a", 1).backbone, model("catalog:a", 1).mmproj]
        );
    }

    /// A voice made from a recording as `id`, called `name`, made at `created_ms`.
    fn voice(id: &str, name: &str, created_ms: i64) -> VoiceRow {
        VoiceRow {
            id: id.into(),
            name: name.into(),
            language: Some("en".into()),
            transcript: Some("The quick brown fox jumps over the lazy dog.".into()),
            kind: "reference".into(),
            reference_sha256: "ab".repeat(32),
            seconds: 18.25,
            sources_json: format!(r#"[{{"sha256":"{}","seconds":61.5}}]"#, "cd".repeat(32)),
            consent_version: 1,
            consent_text: "This is my voice, or I have the speaker's permission to clone it."
                .into(),
            consent_at: at(created_ms - 1),
            created_at: at(created_ms),
        }
    }

    fn voice_ids(voices: &[VoiceRow]) -> Vec<&str> {
        voices.iter().map(|v| v.id.as_str()).collect()
    }

    /// Every field of a voice reads back as written, the consent with its version, words
    /// and time; the list is newest first.
    #[tokio::test]
    async fn a_voice_reads_back_as_written() {
        let s = Store::open_in_memory().expect("open");
        let mira = voice("v1", "Mira", 10);
        let bare = VoiceRow {
            language: None,
            transcript: None,
            seconds: 10.0,
            sources_json: "[]".into(),
            consent_version: 2,
            ..voice("v2", "Zoë 声", 20)
        };
        s.insert_voice(mira.clone()).await.expect("mira");
        s.insert_voice(bare.clone()).await.expect("bare");

        assert_eq!(s.voice("v1").await.expect("get"), Some(mira.clone()));
        assert_eq!(s.voice("v2").await.expect("get"), Some(bare.clone()));
        assert_eq!(s.voice("v3").await.expect("get"), None);
        assert_eq!(
            s.voices().await.expect("list"),
            [bare, mira],
            "newest first"
        );
    }

    /// No two voices have the same name, however it is typed, in any alphabet; a voice is
    /// found by its name typed any way. The refusal does not repeat the name.
    #[tokio::test]
    async fn a_voice_name_is_unique_without_regard_to_case() {
        let s = Store::open_in_memory().expect("open");
        s.insert_voice(voice("v1", "Mira", 1)).await.expect("Mira");
        s.insert_voice(voice("v2", "Zoë Šťastná", 2))
            .await
            .expect("Zoë");
        for (id, taken) in [
            ("v3", "Mira"),
            ("v3", "mira"),
            ("v3", "MIRA"),
            ("v3", "ZOË ŠŤASTNÁ"),
            ("v3", "zoë šťastná"),
        ] {
            let err = s
                .insert_voice(voice(id, taken, 3))
                .await
                .expect_err("the name is taken");
            assert!(matches!(err, StoreError::Conflict(_)), "{taken}: {err:?}");
            assert!(
                !err.to_string()
                    .to_lowercase()
                    .contains(&taken.to_lowercase()),
                "the error repeats the name: {err}"
            );
        }
        assert!(
            matches!(
                s.insert_voice(voice("v1", "Tom", 3)).await,
                Err(StoreError::Conflict(_))
            ),
            "an id is one voice"
        );
        assert_eq!(voice_ids(&s.voices().await.expect("list")), ["v2", "v1"]);
        assert_eq!(
            s.voice("v1").await.expect("get"),
            Some(voice("v1", "Mira", 1))
        );

        for typed in ["Mira", "mira", "MIRA", "mIrA"] {
            let found = s.voice_by_name(typed).await.expect("by name");
            assert_eq!(found, Some(voice("v1", "Mira", 1)), "{typed}");
        }
        let found = s.voice_by_name("ZOË šťastná").await.expect("by name");
        assert_eq!(found.map(|v| v.id), Some("v2".to_owned()));
        for other in ["Tom", "Mir", " Mira", "Mira:", ""] {
            assert_eq!(
                s.voice_by_name(other).await.expect("by name"),
                None,
                "{other:?}"
            );
        }
    }

    /// A rename keeps the rule of the name: free names and the voice's own name typed
    /// another way are taken, another voice's name is refused and changes nothing.
    #[tokio::test]
    async fn renaming_a_voice_keeps_its_name_unique() {
        let s = Store::open_in_memory().expect("open");
        s.insert_voice(voice("v1", "Mira", 1)).await.expect("Mira");
        s.insert_voice(voice("v2", "Tom", 2)).await.expect("Tom");

        let renamed = s.rename_voice("v1", "Miriam").await.expect("rename");
        assert_eq!(
            renamed,
            Some(voice("v1", "Miriam", 1)),
            "only the name changed"
        );
        assert_eq!(s.voice_by_name("mira").await.expect("by name"), None);
        assert_eq!(
            s.voice_by_name("MIRIAM").await.expect("by name"),
            Some(voice("v1", "Miriam", 1))
        );
        let recased = s.rename_voice("v1", "MIRIAM").await.expect("its own name");
        assert_eq!(recased, Some(voice("v1", "MIRIAM", 1)));

        for taken in ["Tom", "tom", "TOM"] {
            let err = s
                .rename_voice("v1", taken)
                .await
                .expect_err("the name is taken");
            assert!(matches!(err, StoreError::Conflict(_)), "{taken}: {err:?}");
            assert!(!err.to_string().to_lowercase().contains("tom"), "{err}");
        }
        for empty in ["", "   "] {
            assert!(matches!(
                s.rename_voice("v1", empty).await,
                Err(StoreError::InvalidInput(_))
            ));
        }
        assert_eq!(s.rename_voice("v9", "Ada").await.expect("rename"), None);
        assert_eq!(
            s.voices().await.expect("list"),
            [voice("v2", "Tom", 2), voice("v1", "MIRIAM", 1)],
            "the refused renames changed nothing"
        );
        // A name a rename left behind is free again.
        s.insert_voice(voice("v3", "mira", 3)).await.expect("free");
    }

    /// Deleting returns the voice as it was, and its name is free again.
    #[tokio::test]
    async fn deleting_a_voice_returns_it_and_frees_its_name() {
        let s = Store::open_in_memory().expect("open");
        s.insert_voice(voice("v1", "Mira", 1)).await.expect("Mira");
        s.insert_voice(voice("v2", "Tom", 2)).await.expect("Tom");

        assert_eq!(
            s.delete_voice("v1").await.expect("delete"),
            Some(voice("v1", "Mira", 1))
        );
        assert_eq!(s.delete_voice("v1").await.expect("delete"), None);
        assert_eq!(voice_ids(&s.voices().await.expect("list")), ["v2"]);
        assert_eq!(s.voice_by_name("Mira").await.expect("by name"), None);
        s.insert_voice(voice("v3", "MIRA", 3)).await.expect("free");
    }

    /// A voice needs an id, a name, a length, sources that are JSON, the consent that was
    /// given and times in the one form; its kind is a recording.
    #[tokio::test]
    async fn a_voice_needs_an_id_a_name_its_consent_and_times_in_the_one_form() {
        let s = Store::open_in_memory().expect("open");
        let good = || voice("v1", "Mira", 1);
        let bad = [
            VoiceRow {
                id: String::new(),
                ..good()
            },
            VoiceRow {
                name: String::new(),
                ..good()
            },
            VoiceRow {
                name: " \t".into(),
                ..good()
            },
            VoiceRow {
                kind: "designed".into(),
                ..good()
            },
            VoiceRow {
                seconds: f64::NAN,
                ..good()
            },
            VoiceRow {
                seconds: f64::INFINITY,
                ..good()
            },
            VoiceRow {
                seconds: -0.5,
                ..good()
            },
            VoiceRow {
                sources_json: "a.mp3".into(),
                ..good()
            },
            VoiceRow {
                consent_version: 0,
                ..good()
            },
            VoiceRow {
                consent_text: String::new(),
                ..good()
            },
            VoiceRow {
                consent_at: "2026-11-30".into(),
                ..good()
            },
            VoiceRow {
                created_at: "2026-11-30T09:15:02Z".into(),
                ..good()
            },
        ];
        for row in bad {
            assert!(
                matches!(
                    s.insert_voice(row.clone()).await,
                    Err(StoreError::InvalidInput(_))
                ),
                "{row:?}"
            );
        }
        assert!(s.voices().await.expect("list").is_empty());
    }
}
