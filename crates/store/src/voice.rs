//! Voice (app 0.3.0): the voice models installed for the voice engine, the voices a person
//! made from their own audio, and the clips of speech made in Voice.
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
//! - A **clip** is one row of `voice_clips`: the text, the model, the voice, the seed, the
//!   length and the state of one WAV under the Voice folder. A clip outlives its model
//!   (its `model_id` becomes `None`, its `model_name` stays) and the voices it was spoken
//!   in (its `voice_label` and `voice_ids_json` are a record, not links).
//! - **Times** are text: RFC 3339 in UTC with milliseconds (`2026-11-30T09:15:02.123Z`,
//!   what `format!("{:.3}", jiff::Timestamp::now())` writes), from the caller's clock. A
//!   time written another way is refused, because the lists are ordered by that text.
//! - **Privacy.** No error from this module carries a name, a text to be spoken or a path:
//!   rows are named by id.

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, Value as SqlValue, ValueRef};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;
use crate::error::StoreError;
use crate::ids::{sql_enum, sql_limit, sql_u64};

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

sql_enum!(
    /// Where a clip is in its making.
    ClipState, "voice clip state" {
        /// Its pieces are still being spoken (or the app closed while they were).
        Working => "working",
        /// Every piece was spoken.
        Done => "done",
        /// The person stopped it; the pieces spoken by then are kept.
        Stopped => "stopped",
        /// It failed; the pieces spoken by then are kept, with the error.
        Failed => "failed",
    }
);

/// One of a voice model's two files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceFile {
    /// Its path, whole (0.3.0 Task RW3, as a chat model's file is). A row recorded before may
    /// hold one relative to the models folder; the app records it whole at start.
    pub path: String,
    /// Its size in bytes.
    pub size: u64,
    /// Hex SHA-256 of the file.
    pub sha256: String,
    /// A file the person brought, used where it is: the app never deletes it.
    pub local: bool,
}

/// A row of `voice_models`: an installed voice model.
///
/// `added_at` is text: RFC 3339 in UTC with milliseconds (`2026-11-30T09:15:02.123Z`), which
/// is `format!("{:.3}", jiff::Timestamp::now())`. [`Store::insert_voice_model`] refuses any
/// other form.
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
    /// When it was added, in the one form of a time (see the type).
    pub added_at: String,
}

/// A row of `voices`: a voice a person made from their own audio.
///
/// `consent_at` and `created_at` are text: RFC 3339 in UTC with milliseconds
/// (`2026-11-30T09:15:02.123Z`), which is `format!("{:.3}", jiff::Timestamp::now())`.
/// [`Store::insert_voice`] refuses any other form.
///
/// The row holds no path: the reference recording is found from the id, in the Voice
/// folder's `voices/<id>/`.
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
    /// When the consent was given, in the one form of a time (see the type).
    pub consent_at: String,
    /// When the voice was made, in the one form of a time (see the type).
    pub created_at: String,
}

/// A row of `voice_clips`: one clip of speech made in Voice.
///
/// `created_at` is text: RFC 3339 in UTC with milliseconds (`2026-11-30T09:15:02.123Z`),
/// which is `format!("{:.3}", jiff::Timestamp::now())`. [`Store::insert_voice_clip`] refuses
/// any other form, because [`Store::voice_clips`] pages by that text.
///
/// A clip is recorded while it is still `working`, before any sound exists. What changes
/// after is what [`Store::update_voice_clip`] takes; the rest stays as recorded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceClipRow {
    /// Its id.
    pub id: String,
    /// What was spoken. It can be tens of thousands of characters.
    pub text: String,
    /// The installed model it was made with; `None` once that model is deleted.
    pub model_id: Option<String>,
    /// That model's name when the clip was made. It outlives the model.
    pub model_name: String,
    /// The voice as shown: `Mira`, `af_heart`, or `Mira, Tom`.
    pub voice_label: String,
    /// The ids of the person's own voices it was spoken in, as JSON text (an array). A
    /// record, not a link: deleting a voice leaves it as it is.
    pub voice_ids_json: String,
    /// The seed every piece was spoken with.
    pub seed: i64,
    /// Samples a second. 0 means "not known yet": a clip is recorded with 0, and the rate
    /// comes with the first piece the engine returns.
    pub rate: u32,
    /// The clip's length so far.
    pub seconds: f64,
    /// Where it is in its making.
    pub state: ClipState,
    /// Pieces spoken so far.
    pub pieces_done: u32,
    /// Pieces the text was split into. The text is split before the clip is recorded, and
    /// this is not changed after.
    pub pieces_total: u32,
    /// Why it failed, as JSON text; `None` when it did not.
    pub error_json: Option<String>,
    /// What its card notes, as JSON text (an array of sentences).
    pub notes_json: String,
    /// Its WAV, relative to the Voice folder; `None` while no file is kept.
    pub file: Option<String>,
    /// When it was started, in the one form of a time (see the type).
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

const VOICE_CLIP_COLUMNS: &str = "id, text, model_id, model_name, voice_label, voice_ids_json, \
     seed, rate, seconds, state, pieces_done, pieces_total, error_json, notes_json, file, \
     created_at";

fn voice_clip_from_row(r: &Row<'_>) -> rusqlite::Result<VoiceClipRow> {
    Ok(VoiceClipRow {
        id: r.get(0)?,
        text: r.get(1)?,
        model_id: r.get(2)?,
        model_name: r.get(3)?,
        voice_label: r.get(4)?,
        voice_ids_json: r.get(5)?,
        seed: r.get(6)?,
        rate: r.get(7)?,
        seconds: r.get(8)?,
        state: r.get(9)?,
        pieces_done: r.get(10)?,
        pieces_total: r.get(11)?,
        error_json: r.get(12)?,
        notes_json: r.get(13)?,
        file: r.get(14)?,
        created_at: r.get(15)?,
    })
}

/// How far a clip has come: what [`Store::update_voice_clip`] records.
struct ClipProgress {
    state: ClipState,
    pieces_done: u32,
    rate: u32,
    seconds: f64,
    file: Option<String>,
    error_json: Option<String>,
    notes_json: String,
}

/// What a new clip and an update of one are both checked for.
fn check_clip_progress(
    seconds: f64,
    error_json: Option<&str>,
    notes_json: &str,
) -> Result<(), StoreError> {
    check_seconds("a voice clip's length", seconds)?;
    if let Some(error) = error_json {
        check_json("a voice clip's error", error)?;
    }
    check_json("a voice clip's notes", notes_json)
}

fn insert_voice_clip(conn: &Connection, c: VoiceClipRow) -> Result<(), StoreError> {
    if c.id.is_empty() {
        return Err(StoreError::InvalidInput("a voice clip needs an id".into()));
    }
    check_clip_progress(c.seconds, c.error_json.as_deref(), &c.notes_json)?;
    check_json("a voice clip's voice ids", &c.voice_ids_json)?;
    check_time("a voice clip's created time", &c.created_at)?;
    // The table's own rule (a clip's model is an installed one, or none) would refuse
    // this too, with words that name nothing.
    if let Some(model_id) = &c.model_id
        && get_voice_model(conn, model_id)?.is_none()
    {
        return Err(StoreError::InvalidInput(format!(
            "there is no voice model {model_id}"
        )));
    }
    let sql = format!(
        "INSERT INTO voice_clips ({VOICE_CLIP_COLUMNS}) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)"
    );
    let inserted = conn.execute(
        &sql,
        params![
            c.id,
            c.text,
            c.model_id,
            c.model_name,
            c.voice_label,
            c.voice_ids_json,
            c.seed,
            c.rate,
            c.seconds,
            c.state,
            c.pieces_done,
            c.pieces_total,
            c.error_json,
            c.notes_json,
            c.file,
            c.created_at
        ],
    );
    match inserted {
        Ok(_) => Ok(()),
        Err(e) if StoreError::is_unique_violation(&e) => Err(StoreError::Conflict(format!(
            "a voice clip with the id {} already exists",
            c.id
        ))),
        Err(e) => Err(e.into()),
    }
}

fn update_voice_clip(
    conn: &Connection,
    id: &str,
    p: ClipProgress,
) -> Result<Option<VoiceClipRow>, StoreError> {
    check_clip_progress(p.seconds, p.error_json.as_deref(), &p.notes_json)?;
    conn.execute(
        "UPDATE voice_clips SET state = ?2, pieces_done = ?3, rate = ?4, seconds = ?5, \
         file = ?6, error_json = ?7, notes_json = ?8 WHERE id = ?1",
        params![
            id,
            p.state,
            p.pieces_done,
            p.rate,
            p.seconds,
            p.file,
            p.error_json,
            p.notes_json
        ],
    )?;
    get_voice_clip(conn, id)
}

fn get_voice_clip(conn: &Connection, id: &str) -> Result<Option<VoiceClipRow>, StoreError> {
    let sql = format!("SELECT {VOICE_CLIP_COLUMNS} FROM voice_clips WHERE id = ?1");
    Ok(conn.query_row(&sql, [id], voice_clip_from_row).optional()?)
}

/// The query of one page of clips, newest first; `after_a_cursor`: only the clips after a
/// `(created_at, id)`. Its parameters: the cursor's two values when there is one, then the
/// limit.
fn clips_page_sql(after_a_cursor: bool) -> String {
    // The cursor is compared in the same order as ORDER BY, so clips sharing a time are
    // neither skipped nor repeated at a page break.
    let after = if after_a_cursor {
        " WHERE (created_at, id) < (?, ?)"
    } else {
        ""
    };
    format!(
        "SELECT {VOICE_CLIP_COLUMNS} FROM voice_clips{after} \
         ORDER BY created_at DESC, id DESC LIMIT ?"
    )
}

/// The query of the clips still marked as working, oldest first.
fn working_clips_sql() -> String {
    format!(
        "SELECT {VOICE_CLIP_COLUMNS} FROM voice_clips WHERE state = 'working' \
         ORDER BY created_at, id"
    )
}

fn list_voice_clips(
    conn: &Connection,
    before: Option<(String, String)>,
    limit: u32,
) -> Result<Vec<VoiceClipRow>, StoreError> {
    let mut values: Vec<SqlValue> = Vec::new();
    let sql = clips_page_sql(before.is_some());
    if let Some((created_at, id)) = before {
        values.push(SqlValue::Text(created_at));
        values.push(SqlValue::Text(id));
    }
    values.push(SqlValue::Integer(sql_limit(limit)));
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(values), voice_clip_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn working_voice_clips(conn: &Connection) -> Result<Vec<VoiceClipRow>, StoreError> {
    let mut stmt = conn.prepare_cached(&working_clips_sql())?;
    let rows = stmt.query_map([], voice_clip_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn voice_clip_files(conn: &Connection) -> Result<Vec<(String, String)>, StoreError> {
    let mut stmt =
        conn.prepare_cached("SELECT id, file FROM voice_clips WHERE file IS NOT NULL ORDER BY id")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn delete_voice_clip(conn: &mut Connection, id: &str) -> Result<Option<VoiceClipRow>, StoreError> {
    let tx = conn.transaction()?;
    let clip = get_voice_clip(&tx, id)?;
    if clip.is_some() {
        tx.execute("DELETE FROM voice_clips WHERE id = ?1", [id])?;
    }
    tx.commit()?;
    Ok(clip)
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

    /// Most recent clip `created_at` (RFC 3339 UTC) per installed voice `model_id` (0.7.0 B19).
    pub async fn voice_model_last_used(
        &self,
    ) -> Result<std::collections::HashMap<String, String>, StoreError> {
        self.call(|c| {
            let mut stmt = c.prepare(
                "SELECT model_id, MAX(created_at) FROM voice_clips \
                 WHERE model_id IS NOT NULL AND model_id != '' GROUP BY model_id",
            )?;
            let rows =
                stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            let mut out = std::collections::HashMap::new();
            for row in rows {
                let (id, ts) = row?;
                out.insert(id, ts);
            }
            Ok(out)
        })
        .await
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

    /// Records a clip.
    ///
    /// An id that is taken is [`StoreError::Conflict`]. An empty id, a model that is not
    /// installed, a length that is not a number of seconds, voice ids, notes or an error
    /// that are not JSON, or a time not written as this module's times are, is
    /// [`StoreError::InvalidInput`].
    pub async fn insert_voice_clip(&self, row: VoiceClipRow) -> Result<(), StoreError> {
        self.call(move |c| insert_voice_clip(c, row)).await
    }

    /// Records how far clip `id` has come: its state, the pieces spoken, its sample rate,
    /// its length, its file, its error and its notes, each replaced by the value given
    /// (`None` clears the file or the error). Everything else about the clip stays as it
    /// was recorded. Returns the clip as it now is; `None` when there is no such clip.
    ///
    /// `rate` is the samples a second of the pieces spoken so far: 0 while none has been,
    /// then what the engine's first piece says (24000, 32000 or 44100, by the model).
    ///
    /// A length that is not a number of seconds, or notes or an error that are not JSON, is
    /// [`StoreError::InvalidInput`] and changes nothing.
    #[allow(clippy::too_many_arguments)]
    pub async fn update_voice_clip(
        &self,
        id: &str,
        state: ClipState,
        pieces_done: u32,
        rate: u32,
        seconds: f64,
        file: Option<String>,
        error_json: Option<String>,
        notes_json: String,
    ) -> Result<Option<VoiceClipRow>, StoreError> {
        let id = id.to_owned();
        let progress = ClipProgress {
            state,
            pieces_done,
            rate,
            seconds,
            file,
            error_json,
            notes_json,
        };
        self.call(move |c| update_voice_clip(c, &id, progress))
            .await
    }

    /// Clip `id`; `None` when there is none.
    pub async fn voice_clip(&self, id: &str) -> Result<Option<VoiceClipRow>, StoreError> {
        let id = id.to_owned();
        self.call(move |c| get_voice_clip(c, &id)).await
    }

    /// A page of clips, newest first: by `created_at`, then by `id`, both descending.
    ///
    /// `before` is the place the page starts after: the `(created_at, id)` of the previous
    /// page's last clip, or `None` for the first page. Both are needed because clips can
    /// share a time. `limit` is the most clips to return; 0 means no limit.
    pub async fn voice_clips(
        &self,
        before: Option<(String, String)>,
        limit: u32,
    ) -> Result<Vec<VoiceClipRow>, StoreError> {
        self.call(move |c| list_voice_clips(c, before, limit)).await
    }

    /// Forgets clip `id` and returns it as it was, so the caller can remove its file; `None`
    /// when there was none. The file stays on disk.
    pub async fn delete_voice_clip(&self, id: &str) -> Result<Option<VoiceClipRow>, StoreError> {
        let id = id.to_owned();
        self.call(move |c| delete_voice_clip(c, &id)).await
    }

    /// The clips still marked as working, oldest first. At start-up these are the clips the
    /// app closed on, for the caller to mark as ended.
    pub async fn working_voice_clips(&self) -> Result<Vec<VoiceClipRow>, StoreError> {
        self.call(|c| working_voice_clips(c)).await
    }

    /// The id and the file of every clip that keeps a file, by id: what the start-up sweep
    /// compares the Voice folder's clip files with, read in one query.
    pub async fn voice_clip_files(&self) -> Result<Vec<(String, String)>, StoreError> {
        self.call(|c| voice_clip_files(c)).await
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

    /// The one form of a time is what jiff writes with three decimals, whole seconds
    /// included, so every time is as wide as every other and text order is time order.
    #[test]
    fn a_time_is_text_whose_order_is_the_order_in_time() {
        assert_eq!(at(0), "2026-11-30T09:15:02.000Z");
        assert_eq!(at(1_500), "2026-11-30T09:15:03.500Z");
        let in_time = [0, 1, 20, 999, 1_000, 59_999, 3_600_000, 86_400_000].map(at);
        for time in &in_time {
            check_time("a time", time).expect("the one form");
            assert_eq!(time.len(), in_time[0].len(), "{time}");
        }
        let mut as_text = in_time.clone();
        as_text.sort();
        assert_eq!(as_text, in_time);
        let now = format!("{:.3}", jiff::Timestamp::now());
        check_time("now", &now).expect("the clock's time");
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

    /// A clip as `id`, made with `model_id`, started at `created_ms`, still working.
    fn clip(id: &str, model_id: Option<&str>, created_ms: i64) -> VoiceClipRow {
        VoiceClipRow {
            id: id.into(),
            text: "Hi. Mira: Where were you?\nBob: Here.".into(),
            model_id: model_id.map(str::to_owned),
            model_name: "Kokoro 82M".into(),
            voice_label: "af_heart".into(),
            voice_ids_json: "[]".into(),
            seed: 42,
            rate: 24_000,
            seconds: 0.0,
            state: ClipState::Working,
            pieces_done: 0,
            pieces_total: 3,
            error_json: None,
            notes_json: "[]".into(),
            file: None,
            created_at: at(created_ms),
        }
    }

    fn clip_ids(clips: &[VoiceClipRow]) -> Vec<&str> {
        clips.iter().map(|c| c.id.as_str()).collect()
    }

    /// Every field of a clip reads back as written: a text of tens of thousands of
    /// characters, the model, the voices, the seed, the state, the error and the notes.
    #[tokio::test]
    async fn a_clip_reads_back_as_written() {
        let s = Store::open_in_memory().expect("open");
        s.insert_voice_model(model("catalog:a", 1))
            .await
            .expect("a");
        let long = VoiceClipRow {
            text: "Ünï: 声 and words. ".repeat(3_000),
            voice_label: "Mira, Tom".into(),
            voice_ids_json: r#"["v1","v2"]"#.into(),
            seed: i64::MIN,
            rate: 44_100,
            seconds: 1_234.5,
            state: ClipState::Failed,
            pieces_done: 180,
            pieces_total: 200,
            error_json: Some(r#"{"code":"voice_engine_failed","message":"It stopped."}"#.into()),
            notes_json: r#"["No voice called 'Bob'"]"#.into(),
            file: Some("clips/2026-11/c1.wav".into()),
            ..clip("c1", Some("catalog:a"), 1)
        };
        assert_eq!(long.text.chars().count(), 54_000);
        let plain = VoiceClipRow {
            seed: i64::MAX,
            rate: 0,
            ..clip("c2", None, 2)
        };
        s.insert_voice_clip(long.clone()).await.expect("long");
        s.insert_voice_clip(plain.clone()).await.expect("plain");

        assert_eq!(s.voice_clip("c1").await.expect("get"), Some(long.clone()));
        assert_eq!(s.voice_clip("c2").await.expect("get"), Some(plain.clone()));
        assert_eq!(s.voice_clip("c3").await.expect("get"), None);
        assert_eq!(s.voice_clips(None, 30).await.expect("list"), [plain, long]);
    }

    /// An update records how far a clip has come and leaves the rest as it was recorded.
    #[tokio::test]
    async fn a_clip_is_updated_as_its_pieces_are_spoken() {
        let s = Store::open_in_memory().expect("open");
        s.insert_voice_clip(clip("c1", None, 1)).await.expect("c1");
        s.insert_voice_clip(clip("c2", None, 2)).await.expect("c2");

        let first = s
            .update_voice_clip(
                "c1",
                ClipState::Working,
                1,
                24_000,
                2.5,
                None,
                None,
                r#"["No voice called 'Bob'"]"#.into(),
            )
            .await
            .expect("update");
        let want = VoiceClipRow {
            pieces_done: 1,
            seconds: 2.5,
            notes_json: r#"["No voice called 'Bob'"]"#.into(),
            ..clip("c1", None, 1)
        };
        assert_eq!(first, Some(want));

        let failed = s
            .update_voice_clip(
                "c1",
                ClipState::Failed,
                2,
                24_000,
                4.75,
                Some("clips/2026-11/c1.wav".into()),
                Some(r#"{"code":"voice_engine_failed"}"#.into()),
                "[]".into(),
            )
            .await
            .expect("update");
        let want = VoiceClipRow {
            state: ClipState::Failed,
            pieces_done: 2,
            seconds: 4.75,
            file: Some("clips/2026-11/c1.wav".into()),
            error_json: Some(r#"{"code":"voice_engine_failed"}"#.into()),
            ..clip("c1", None, 1)
        };
        assert_eq!(failed, Some(want.clone()));
        assert_eq!(s.voice_clip("c1").await.expect("get"), Some(want.clone()));

        // What an update refuses changes nothing.
        for (seconds, error, notes) in [
            (f64::NAN, None, "[]"),
            (-1.0, None, "[]"),
            (1.0, Some("it broke"), "[]"),
            (1.0, None, "a note"),
        ] {
            let refused = s
                .update_voice_clip(
                    "c1",
                    ClipState::Done,
                    3,
                    24_000,
                    seconds,
                    None,
                    error.map(str::to_owned),
                    notes.into(),
                )
                .await;
            assert!(
                matches!(refused, Err(StoreError::InvalidInput(_))),
                "{refused:?}"
            );
        }
        assert_eq!(s.voice_clip("c1").await.expect("get"), Some(want));

        // `None` clears the file and the error.
        let stopped = s
            .update_voice_clip(
                "c1",
                ClipState::Stopped,
                2,
                24_000,
                4.75,
                None,
                None,
                "[]".into(),
            )
            .await
            .expect("update")
            .expect("the clip");
        assert_eq!((stopped.file, stopped.error_json), (None, None));
        assert_eq!(stopped.state, ClipState::Stopped);

        let none = s
            .update_voice_clip(
                "c9",
                ClipState::Done,
                3,
                24_000,
                1.0,
                None,
                None,
                "[]".into(),
            )
            .await
            .expect("update");
        assert_eq!(none, None);
        assert_eq!(
            s.voice_clip("c2").await.expect("get"),
            Some(clip("c2", None, 2)),
            "the other clip is as it was"
        );
    }

    /// A clip is recorded before any sound exists, so its rate is 0, "not known yet". The
    /// rate comes with the first piece the engine returns and is kept; nothing else about
    /// the clip changes but how far it has come.
    #[tokio::test]
    async fn a_clips_rate_is_recorded_with_its_first_piece() {
        let s = Store::open_in_memory().expect("open");
        s.insert_voice_model(model("catalog:a", 1))
            .await
            .expect("a");
        let recorded = VoiceClipRow {
            rate: 0,
            voice_label: "Mira".into(),
            voice_ids_json: r#"["v1"]"#.into(),
            seed: -7,
            ..clip("c1", Some("catalog:a"), 1)
        };
        let other = VoiceClipRow {
            rate: 0,
            ..clip("c2", None, 2)
        };
        s.insert_voice_clip(recorded.clone()).await.expect("c1");
        s.insert_voice_clip(other.clone()).await.expect("c2");
        assert_eq!(
            s.voice_clip("c1").await.expect("get"),
            Some(recorded.clone()),
            "the rate is not known yet"
        );

        let first = s
            .update_voice_clip(
                "c1",
                ClipState::Working,
                1,
                32_000,
                2.5,
                None,
                None,
                "[]".into(),
            )
            .await
            .expect("update");
        let after_one = VoiceClipRow {
            rate: 32_000,
            pieces_done: 1,
            seconds: 2.5,
            ..recorded.clone()
        };
        assert_eq!(
            first,
            Some(after_one.clone()),
            "the other columns are untouched"
        );
        assert_eq!(s.voice_clip("c1").await.expect("get"), Some(after_one));

        let done = s
            .update_voice_clip(
                "c1",
                ClipState::Done,
                3,
                32_000,
                7.25,
                Some("clips/2026-11/c1.wav".into()),
                None,
                "[]".into(),
            )
            .await
            .expect("update");
        let finished = VoiceClipRow {
            rate: 32_000,
            state: ClipState::Done,
            pieces_done: 3,
            seconds: 7.25,
            file: Some("clips/2026-11/c1.wav".into()),
            ..recorded
        };
        assert_eq!(done, Some(finished.clone()));
        assert_eq!(
            s.voice_clips(None, 0).await.expect("list"),
            [other, finished]
        );
    }

    /// Walks every page of `limit` clips, each starting after the last clip of the one
    /// before, and returns the ids in the order they came.
    async fn walk_pages(s: &Store, limit: u32) -> Vec<String> {
        let mut seen: Vec<String> = Vec::new();
        let mut before: Option<(String, String)> = None;
        loop {
            let page = s.voice_clips(before.clone(), limit).await.expect("page");
            let Some(last) = page.last() else {
                break;
            };
            assert!(page.len() <= limit as usize, "the limit holds: {page:?}");
            before = Some((last.created_at.clone(), last.id.clone()));
            seen.extend(page.iter().map(|c| c.id.clone()));
            assert!(seen.len() <= 7, "the pages end: {seen:?}");
        }
        seen
    }

    /// Clips page newest first by time and then by id. Clips started in the same
    /// millisecond are neither skipped nor repeated when a page ends among them.
    #[tokio::test]
    async fn clips_page_newest_first_across_clips_of_the_same_time() {
        let s = Store::open_in_memory().expect("open");
        // Three share one time and two another; none is recorded in the order it is listed.
        for (id, ms) in [
            ("c3", 2),
            ("c6", 3),
            ("c1", 1),
            ("c4", 2),
            ("c7", 4),
            ("c2", 2),
            ("c5", 3),
        ] {
            s.insert_voice_clip(clip(id, None, ms))
                .await
                .expect("insert");
        }
        let newest_first = ["c7", "c6", "c5", "c4", "c3", "c2", "c1"];

        assert_eq!(
            clip_ids(&s.voice_clips(None, 0).await.expect("all")),
            newest_first,
            "no limit"
        );
        assert_eq!(
            clip_ids(&s.voice_clips(None, 3).await.expect("first page")),
            ["c7", "c6", "c5"]
        );
        for limit in [1, 2, 3, 4, 7, 30] {
            assert_eq!(
                walk_pages(&s, limit).await,
                newest_first,
                "pages of {limit}"
            );
        }
        assert_eq!(
            clip_ids(
                &s.voice_clips(Some((at(2), "c3".into())), 30)
                    .await
                    .expect("after c3")
            ),
            ["c2", "c1"],
            "a page starts just after its cursor"
        );
        assert!(
            s.voice_clips(Some((at(1), "c1".into())), 30)
                .await
                .expect("after the last")
                .is_empty()
        );
    }

    /// Deleting returns the clip as it was, with the file for the caller to remove.
    #[tokio::test]
    async fn deleting_a_clip_returns_it() {
        let s = Store::open_in_memory().expect("open");
        let kept = VoiceClipRow {
            state: ClipState::Done,
            file: Some("clips/2026-11/c1.wav".into()),
            ..clip("c1", None, 1)
        };
        s.insert_voice_clip(kept.clone()).await.expect("c1");
        s.insert_voice_clip(clip("c2", None, 2)).await.expect("c2");

        assert_eq!(s.delete_voice_clip("c1").await.expect("delete"), Some(kept));
        assert_eq!(s.delete_voice_clip("c1").await.expect("delete"), None);
        assert_eq!(
            clip_ids(&s.voice_clips(None, 0).await.expect("list")),
            ["c2"]
        );
    }

    /// The clips the app closed on are the ones still working, oldest first.
    #[tokio::test]
    async fn the_clips_left_working_are_listed_oldest_first() {
        let s = Store::open_in_memory().expect("open");
        assert!(s.working_voice_clips().await.expect("working").is_empty());
        for (id, ms, state) in [
            ("c5", 3, ClipState::Working),
            ("c1", 1, ClipState::Done),
            ("c4", 2, ClipState::Working),
            ("c2", 1, ClipState::Working),
            ("c6", 4, ClipState::Stopped),
            ("c3", 2, ClipState::Working),
            ("c7", 5, ClipState::Failed),
        ] {
            s.insert_voice_clip(VoiceClipRow {
                state,
                ..clip(id, None, ms)
            })
            .await
            .expect("insert");
        }
        assert_eq!(
            clip_ids(&s.working_voice_clips().await.expect("working")),
            ["c2", "c3", "c4", "c5"]
        );

        // Marked as ended, as the app does at start-up, none is left.
        for id in ["c2", "c3", "c4", "c5"] {
            s.update_voice_clip(id, ClipState::Stopped, 0, 0, 0.0, None, None, "[]".into())
                .await
                .expect("update");
        }
        assert!(s.working_voice_clips().await.expect("working").is_empty());
    }

    /// Task RW3: the start-up sweep reads every clip's file at once: each clip that keeps
    /// a file, with its id, and none that keeps no file.
    #[tokio::test]
    async fn the_files_the_clips_keep_are_read_at_once() {
        let s = Store::open_in_memory().expect("open");
        assert!(s.voice_clip_files().await.expect("files").is_empty());
        for (id, file) in [
            ("c2", Some("clips/2026-11/c2.wav")),
            ("c1", Some("clips/2026-12/c1.wav")),
            ("c3", None),
        ] {
            s.insert_voice_clip(VoiceClipRow {
                state: ClipState::Done,
                file: file.map(str::to_owned),
                ..clip(id, None, 1)
            })
            .await
            .expect("insert");
        }
        assert_eq!(
            s.voice_clip_files().await.expect("files"),
            [
                ("c1".to_owned(), "clips/2026-12/c1.wav".to_owned()),
                ("c2".to_owned(), "clips/2026-11/c2.wav".to_owned()),
            ]
        );
    }

    /// A clip outlives its model and the voices it was spoken in: deleting the model
    /// leaves the clip with the model's name and no link, deleting a voice changes no
    /// clip, and adding a model again keeps its clips' link.
    #[tokio::test]
    async fn a_clip_outlives_its_model_and_its_voices() {
        let s = Store::open_in_memory().expect("open");
        s.insert_voice_model(model("catalog:a", 1))
            .await
            .expect("a");
        s.insert_voice_model(model("catalog:b", 2))
            .await
            .expect("b");
        s.insert_voice(voice("v1", "Mira", 1)).await.expect("Mira");
        let in_mira = |id: &str, model_id: &str, ms: i64| VoiceClipRow {
            voice_label: "Mira".into(),
            voice_ids_json: r#"["v1"]"#.into(),
            state: ClipState::Done,
            file: Some(format!("clips/2026-11/{id}.wav")),
            ..clip(id, Some(model_id), ms)
        };
        s.insert_voice_clip(in_mira("c1", "catalog:a", 1))
            .await
            .expect("c1");
        s.insert_voice_clip(in_mira("c2", "catalog:b", 2))
            .await
            .expect("c2");
        let as_made = [in_mira("c2", "catalog:b", 2), in_mira("c1", "catalog:a", 1)];

        // The model added again (downloaded again, say): the clip is still its clip.
        s.insert_voice_model(model("catalog:a", 3))
            .await
            .expect("a again");
        assert_eq!(s.voice_clips(None, 0).await.expect("list"), as_made);

        s.delete_voice("v1").await.expect("delete the voice");
        assert_eq!(s.voice_clips(None, 0).await.expect("list"), as_made);

        s.delete_voice_model("catalog:a")
            .await
            .expect("delete the model")
            .expect("it was installed");
        let orphan = VoiceClipRow {
            model_id: None,
            ..in_mira("c1", "catalog:a", 1)
        };
        assert_eq!(orphan.model_name, "Kokoro 82M");
        assert_eq!(
            s.voice_clips(None, 0).await.expect("list"),
            [in_mira("c2", "catalog:b", 2), orphan]
        );
    }

    /// A clip needs an id no other clip has, a model that is installed (or none), a length,
    /// JSON where JSON is kept, and a time in the one form. No refusal repeats its text.
    #[tokio::test]
    async fn a_clip_needs_an_id_an_installed_model_and_values_that_can_be_kept() {
        let s = Store::open_in_memory().expect("open");
        s.insert_voice_model(model("catalog:a", 1))
            .await
            .expect("a");
        let good = || clip("c1", Some("catalog:a"), 1);
        let bad = [
            VoiceClipRow {
                id: String::new(),
                ..good()
            },
            VoiceClipRow {
                model_id: Some("catalog:gone".into()),
                ..good()
            },
            VoiceClipRow {
                seconds: f64::NAN,
                ..good()
            },
            VoiceClipRow {
                seconds: -2.0,
                ..good()
            },
            VoiceClipRow {
                voice_ids_json: "v1".into(),
                ..good()
            },
            VoiceClipRow {
                notes_json: "No voice called 'Bob'".into(),
                ..good()
            },
            VoiceClipRow {
                error_json: Some("it broke".into()),
                ..good()
            },
            VoiceClipRow {
                created_at: "2026-11-30T09:15:02.123456Z".into(),
                ..good()
            },
        ];
        for row in bad {
            let err = s.insert_voice_clip(row.clone()).await.expect_err("refused");
            assert!(
                matches!(err, StoreError::InvalidInput(_)),
                "{row:?}: {err:?}"
            );
            assert!(!err.to_string().contains("Where were you"), "{err}");
        }
        assert!(s.voice_clips(None, 0).await.expect("list").is_empty());

        s.insert_voice_clip(good()).await.expect("c1");
        let again = s
            .insert_voice_clip(clip("c1", None, 2))
            .await
            .expect_err("the id is taken");
        assert!(matches!(again, StoreError::Conflict(_)), "{again:?}");
        assert!(!again.to_string().contains("Where were you"), "{again}");
        assert_eq!(s.voice_clips(None, 0).await.expect("list"), [good()]);
    }

    /// How SQLite reads `sql`, given `values` for its parameters.
    async fn plan(s: &Store, sql: String, values: Vec<SqlValue>) -> String {
        s.call(move |conn| {
            let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
            let steps = stmt.query_map(rusqlite::params_from_iter(values), |r| r.get(3))?;
            Ok(steps.collect::<Result<Vec<String>, _>>()?.join("; "))
        })
        .await
        .expect("plan")
    }

    /// A page of clips is read through the index on the time and the id, in order, without
    /// reading or sorting every clip; the clips left working are found through their own
    /// index.
    #[tokio::test]
    async fn clips_are_read_through_their_indexes() {
        let s = Store::open_in_memory().expect("open");
        let limit = SqlValue::Integer(30);
        let cursor = || SqlValue::Text(at(1));
        for (after_a_cursor, values) in [
            (false, vec![limit.clone()]),
            (true, vec![cursor(), cursor(), limit.clone()]),
        ] {
            let steps = plan(&s, clips_page_sql(after_a_cursor), values).await;
            assert!(steps.contains("USING INDEX voice_clips_created"), "{steps}");
            assert!(
                !steps.contains("TEMP B-TREE"),
                "the page is sorted: {steps}"
            );
        }
        let steps = plan(&s, working_clips_sql(), Vec::new()).await;
        assert!(steps.contains("USING INDEX voice_clips_working"), "{steps}");
    }
}
