//! Voice (app 0.3.0): the voice models installed for the voice engine.
//!
//! - A **voice model** is one row of `voice_models`: a backbone and the mmproj it speaks
//!   through, each a file checked by its size and SHA-256. It is never in `models`, which
//!   feeds the chat picker, or in `gen_models`. [`Store::voice_model_files`] lists both
//!   files of every model, so a delete in the models folder never removes one a voice model
//!   uses.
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
}
