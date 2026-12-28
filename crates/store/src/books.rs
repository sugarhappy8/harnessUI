//! Long documents read aloud (audiobooks), chapters, and resumable parts (0.7.0 C21.3).

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;
use crate::error::StoreError;
use crate::ids::sql_enum;

sql_enum!(
    /// Lifecycle state of an audiobook project.
    BookState, "book state" {
        /// Imported and editable before synthesis begins.
        Draft => "draft",
        /// Actively synthesizing parts in the background.
        Working => "working",
        /// Paused by the user (resumable from the next pending part).
        Paused => "paused",
        /// Every non-skipped chapter finished cleanly.
        Done => "done",
        /// Stopped cleanly by the user.
        Stopped => "stopped",
        /// Synthesis encountered an error.
        Failed => "failed",
    }
);

sql_enum!(
    /// Lifecycle state of a single chapter.
    ChapterState, "chapter state" {
        /// Not yet started.
        Pending => "pending",
        /// Currently synthesizing.
        Working => "working",
        /// Chapter WAV assembled.
        Done => "done",
        /// Failed to synthesize.
        Failed => "failed",
    }
);

sql_enum!(
    /// Lifecycle state of a 2,000-character part inside a chapter.
    PartState, "part state" {
        /// Not yet spoken.
        Pending => "pending",
        /// Spoken to its temporary part WAV.
        Done => "done",
        /// Failed.
        Failed => "failed",
    }
);

/// One "Say it this way" pronunciation replacement rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PronunciationRule {
    /// Word or phrase as written in the document.
    pub from: String,
    /// Phonetic / spoken spelling passed to the voice engine.
    pub to: String,
}

/// A row of `voice_books`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceBookRow {
    /// Book id.
    pub id: String,
    /// Display title.
    pub title: String,
    /// Original file name (basename only).
    pub source_name: String,
    /// Installed voice model id (`None` if the model was later deleted).
    pub model_id: Option<String>,
    /// Voice model display name at creation time.
    pub model_name: String,
    /// Human-readable voice label.
    pub voice_label: String,
    /// JSON array of custom voice ids used.
    pub voice_ids_json: String,
    /// JSON array of [`PronunciationRule`] entries.
    pub pronunciations_json: String,
    /// Current lifecycle state.
    pub state: BookState,
    /// Output sample rate in Hz (`0` until the first part succeeds).
    pub rate: u32,
    /// Optional structured error JSON.
    pub error_json: Option<String>,
    /// RFC 3339 UTC timestamp.
    pub created_at: String,
    /// RFC 3339 UTC timestamp.
    pub updated_at: String,
}

/// A row of `voice_book_chapters`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceBookChapterRow {
    /// Chapter id.
    pub id: String,
    /// Owning book id.
    pub book_id: String,
    /// 0-based chapter index.
    pub idx: u32,
    /// Editable chapter title.
    pub title: String,
    /// Editable chapter body text.
    pub text: String,
    /// True when the user chose to skip this chapter.
    pub skipped: bool,
    /// Current state.
    pub state: ChapterState,
    /// Relative path to assembled chapter WAV under the Voice folder, when done.
    pub file: Option<String>,
    /// Spoken duration in seconds.
    pub seconds: f64,
}

/// A row of `voice_book_parts`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceBookPartRow {
    /// Part id.
    pub id: String,
    /// Owning chapter id.
    pub chapter_id: String,
    /// 0-based part index inside the chapter.
    pub idx: u32,
    /// Text spoken for this part.
    pub text: String,
    /// Current state.
    pub state: PartState,
    /// Relative path to part WAV, when done.
    pub file: Option<String>,
    /// Spoken duration in seconds.
    pub seconds: f64,
}

/// Book together with all its chapters and parts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceBookFull {
    /// Book header.
    pub book: VoiceBookRow,
    /// Ordered chapters.
    pub chapters: Vec<VoiceBookChapterRow>,
    /// Ordered parts across all chapters.
    pub parts: Vec<VoiceBookPartRow>,
}

const BOOK_COLS: &str = "id, title, source_name, model_id, model_name, voice_label, \
     voice_ids_json, pronunciations_json, state, rate, error_json, created_at, updated_at";
const CHAPTER_COLS: &str = "id, book_id, idx, title, text, skipped, state, file, seconds";

fn book_from_row(r: &Row<'_>) -> rusqlite::Result<VoiceBookRow> {
    let rate: i64 = r.get(9)?;
    Ok(VoiceBookRow {
        id: r.get(0)?,
        title: r.get(1)?,
        source_name: r.get(2)?,
        model_id: r.get(3)?,
        model_name: r.get(4)?,
        voice_label: r.get(5)?,
        voice_ids_json: r.get(6)?,
        pronunciations_json: r.get(7)?,
        state: r.get(8)?,
        rate: u32::try_from(rate).unwrap_or(0),
        error_json: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

fn chapter_from_row(r: &Row<'_>) -> rusqlite::Result<VoiceBookChapterRow> {
    let idx: i64 = r.get(2)?;
    let skipped: i64 = r.get(5)?;
    Ok(VoiceBookChapterRow {
        id: r.get(0)?,
        book_id: r.get(1)?,
        idx: u32::try_from(idx).unwrap_or(0),
        title: r.get(3)?,
        text: r.get(4)?,
        skipped: skipped != 0,
        state: r.get(6)?,
        file: r.get(7)?,
        seconds: r.get(8)?,
    })
}

fn part_from_row(r: &Row<'_>) -> rusqlite::Result<VoiceBookPartRow> {
    let idx: i64 = r.get(2)?;
    Ok(VoiceBookPartRow {
        id: r.get(0)?,
        chapter_id: r.get(1)?,
        idx: u32::try_from(idx).unwrap_or(0),
        text: r.get(3)?,
        state: r.get(4)?,
        file: r.get(5)?,
        seconds: r.get(6)?,
    })
}

fn list_books(conn: &Connection) -> Result<Vec<VoiceBookRow>, StoreError> {
    let sql = format!("SELECT {BOOK_COLS} FROM voice_books ORDER BY created_at DESC, id DESC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], book_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn get_book_full(conn: &Connection, id: &str) -> Result<Option<VoiceBookFull>, StoreError> {
    let sql = format!("SELECT {BOOK_COLS} FROM voice_books WHERE id = ?1");
    let Some(book) = conn.query_row(&sql, [id], book_from_row).optional()? else {
        return Ok(None);
    };
    let csql = format!(
        "SELECT {CHAPTER_COLS} FROM voice_book_chapters WHERE book_id = ?1 ORDER BY idx ASC"
    );
    let mut cstmt = conn.prepare(&csql)?;
    let chapters: Vec<VoiceBookChapterRow> = cstmt
        .query_map([id], chapter_from_row)?
        .collect::<Result<_, _>>()?;
    let psql = "SELECT p.id, p.chapter_id, p.idx, p.text, p.state, p.file, p.seconds \
         FROM voice_book_parts p \
         JOIN voice_book_chapters c ON c.id = p.chapter_id \
         WHERE c.book_id = ?1 ORDER BY c.idx ASC, p.idx ASC";
    let mut pstmt = conn.prepare(psql)?;
    let parts: Vec<VoiceBookPartRow> = pstmt
        .query_map([id], part_from_row)?
        .collect::<Result<_, _>>()?;
    Ok(Some(VoiceBookFull {
        book,
        chapters,
        parts,
    }))
}

fn create_book(
    conn: &mut Connection,
    book: VoiceBookRow,
    chapters: Vec<VoiceBookChapterRow>,
) -> Result<(), StoreError> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO voice_books (id, title, source_name, model_id, model_name, voice_label, \
         voice_ids_json, pronunciations_json, state, rate, error_json, created_at, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            book.id,
            book.title,
            book.source_name,
            book.model_id,
            book.model_name,
            book.voice_label,
            book.voice_ids_json,
            book.pronunciations_json,
            book.state,
            i64::from(book.rate),
            book.error_json,
            book.created_at,
            book.updated_at
        ],
    )?;
    for ch in chapters {
        tx.execute(
            "INSERT INTO voice_book_chapters (id, book_id, idx, title, text, skipped, state, file, seconds) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                ch.id,
                ch.book_id,
                i64::from(ch.idx),
                ch.title,
                ch.text,
                i64::from(ch.skipped),
                ch.state,
                ch.file,
                ch.seconds
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

fn replace_chapter_parts(
    conn: &mut Connection,
    chapter_id: &str,
    parts: Vec<VoiceBookPartRow>,
) -> Result<(), StoreError> {
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM voice_book_parts WHERE chapter_id = ?1",
        [chapter_id],
    )?;
    for p in parts {
        tx.execute(
            "INSERT INTO voice_book_parts (id, chapter_id, idx, text, state, file, seconds) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                p.id,
                p.chapter_id,
                i64::from(p.idx),
                p.text,
                p.state,
                p.file,
                p.seconds
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

impl Store {
    /// Lists all audiobook projects, newest first.
    pub async fn list_voice_books(&self) -> Result<Vec<VoiceBookRow>, StoreError> {
        self.call(|c| list_books(c)).await
    }

    /// Loads one audiobook with all chapters and parts.
    pub async fn get_voice_book(&self, id: String) -> Result<Option<VoiceBookFull>, StoreError> {
        self.call(move |c| get_book_full(c, &id)).await
    }

    /// Inserts a new audiobook and its chapters in one transaction.
    pub async fn create_voice_book(
        &self,
        book: VoiceBookRow,
        chapters: Vec<VoiceBookChapterRow>,
    ) -> Result<(), StoreError> {
        self.call(move |c| create_book(c, book, chapters)).await
    }

    /// Updates a book's state, sample rate, error JSON, and `updated_at`.
    pub async fn update_voice_book_state(
        &self,
        id: String,
        state: BookState,
        rate: Option<u32>,
        error_json: Option<Option<String>>,
        updated_at: String,
    ) -> Result<(), StoreError> {
        self.call(move |c| {
            let n = match (rate, error_json) {
                (Some(r), Some(err)) => c.execute(
                    "UPDATE voice_books SET state = ?1, rate = ?2, error_json = ?3, updated_at = ?4 WHERE id = ?5",
                    params![state, i64::from(r), err, updated_at, id],
                )?,
                (Some(r), None) => c.execute(
                    "UPDATE voice_books SET state = ?1, rate = ?2, updated_at = ?3 WHERE id = ?4",
                    params![state, i64::from(r), updated_at, id],
                )?,
                (None, Some(err)) => c.execute(
                    "UPDATE voice_books SET state = ?1, error_json = ?2, updated_at = ?3 WHERE id = ?4",
                    params![state, err, updated_at, id],
                )?,
                (None, None) => c.execute(
                    "UPDATE voice_books SET state = ?1, updated_at = ?2 WHERE id = ?3",
                    params![state, updated_at, id],
                )?,
            };
            if n == 0 {
                Err(StoreError::not_found_key("voice book", &id))
            } else {
                Ok(())
            }
        })
        .await
    }

    /// Saves updated pronunciation rules JSON on a book.
    pub async fn update_voice_book_pronunciations(
        &self,
        id: String,
        pronunciations_json: String,
        updated_at: String,
    ) -> Result<(), StoreError> {
        self.call(move |c| {
            let n = c.execute(
                "UPDATE voice_books SET pronunciations_json = ?1, updated_at = ?2 WHERE id = ?3",
                params![pronunciations_json, updated_at, id],
            )?;
            if n == 0 {
                Err(StoreError::not_found_key("voice book", &id))
            } else {
                Ok(())
            }
        })
        .await
    }

    /// Updates a book's editable title, model, and voice selection.
    #[allow(clippy::too_many_arguments)]
    pub async fn update_voice_book_config(
        &self,
        id: String,
        title: String,
        model_id: Option<String>,
        model_name: String,
        voice_label: String,
        voice_ids_json: String,
        updated_at: String,
    ) -> Result<(), StoreError> {
        self.call(move |c| {
            let n = c.execute(
                "UPDATE voice_books SET title = ?1, model_id = ?2, model_name = ?3, \
                 voice_label = ?4, voice_ids_json = ?5, updated_at = ?6 WHERE id = ?7",
                params![
                    title,
                    model_id,
                    model_name,
                    voice_label,
                    voice_ids_json,
                    updated_at,
                    id
                ],
            )?;
            if n == 0 {
                Err(StoreError::not_found_key("voice book", &id))
            } else {
                Ok(())
            }
        })
        .await
    }

    /// Updates a chapter's title, body text, and skip flag.
    pub async fn update_voice_book_chapter_edit(
        &self,
        chapter_id: String,
        title: String,
        text: String,
        skipped: bool,
    ) -> Result<(), StoreError> {
        self.call(move |c| {
            let n = c.execute(
                "UPDATE voice_book_chapters SET title = ?1, text = ?2, skipped = ?3 WHERE id = ?4",
                params![title, text, i64::from(skipped), chapter_id],
            )?;
            if n == 0 {
                Err(StoreError::not_found_key("chapter", &chapter_id))
            } else {
                Ok(())
            }
        })
        .await
    }

    /// Updates a chapter's synthesis state, assembled file path, and duration.
    pub async fn update_voice_book_chapter_state(
        &self,
        chapter_id: String,
        state: ChapterState,
        file: Option<String>,
        seconds: f64,
    ) -> Result<(), StoreError> {
        self.call(move |c| {
            let n = c.execute(
                "UPDATE voice_book_chapters SET state = ?1, file = ?2, seconds = ?3 WHERE id = ?4",
                params![state, file, seconds, chapter_id],
            )?;
            if n == 0 {
                Err(StoreError::not_found_key("chapter", &chapter_id))
            } else {
                Ok(())
            }
        })
        .await
    }

    /// Replaces all parts for a chapter in one transaction.
    pub async fn replace_voice_book_parts(
        &self,
        chapter_id: String,
        parts: Vec<VoiceBookPartRow>,
    ) -> Result<(), StoreError> {
        self.call(move |c| replace_chapter_parts(c, &chapter_id, parts))
            .await
    }

    /// Updates a single part's synthesis state, file path, and duration.
    pub async fn update_voice_book_part_state(
        &self,
        part_id: String,
        state: PartState,
        file: Option<String>,
        seconds: f64,
    ) -> Result<(), StoreError> {
        self.call(move |c| {
            let n = c.execute(
                "UPDATE voice_book_parts SET state = ?1, file = ?2, seconds = ?3 WHERE id = ?4",
                params![state, file, seconds, part_id],
            )?;
            if n == 0 {
                Err(StoreError::not_found_key("part", &part_id))
            } else {
                Ok(())
            }
        })
        .await
    }

    /// Deletes a book and all its chapters/parts.
    pub async fn delete_voice_book(&self, id: String) -> Result<Option<VoiceBookFull>, StoreError> {
        self.call(move |c| {
            let full = get_book_full(c, &id)?;
            if full.is_some() {
                c.execute("DELETE FROM voice_books WHERE id = ?1", [&id])?;
            }
            Ok(full)
        })
        .await
    }

    /// Marks any book left in `working` state after a crash/restart as `paused`.
    pub async fn pause_interrupted_voice_books(
        &self,
        updated_at: String,
    ) -> Result<u64, StoreError> {
        self.call(move |c| {
            let n = c.execute(
                "UPDATE voice_books SET state = 'paused', updated_at = ?1 WHERE state = 'working'",
                [updated_at],
            )?;
            c.execute(
                "UPDATE voice_book_chapters SET state = 'pending' WHERE state = 'working'",
                [],
            )?;
            Ok(n as u64)
        })
        .await
    }

    /// Every finished chapter that names a file.
    pub async fn finished_voice_book_chapters(
        &self,
    ) -> Result<Vec<FinishedVoiceBookChapter>, StoreError> {
        self.call(|c| {
            let mut stmt = c.prepare(
                "SELECT book_id, id, file FROM voice_book_chapters \
                 WHERE state = 'done' AND file IS NOT NULL ORDER BY book_id, idx",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(FinishedVoiceBookChapter {
                    book_id: r.get(0)?,
                    id: r.get(1)?,
                    file: r.get(2)?,
                })
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
        .await
    }

    /// Every chapter that was finished and still names the file it lost
    /// ([`Self::lose_voice_book_chapter_file`]).
    pub async fn lost_voice_book_chapters(
        &self,
    ) -> Result<Vec<FinishedVoiceBookChapter>, StoreError> {
        self.call(|c| {
            let mut stmt = c.prepare(
                "SELECT book_id, id, file FROM voice_book_chapters \
                 WHERE state <> 'done' AND file IS NOT NULL ORDER BY book_id, idx",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(FinishedVoiceBookChapter {
                    book_id: r.get(0)?,
                    id: r.get(1)?,
                    file: r.get(2)?,
                })
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
        .await
    }

    /// The file of a finished chapter is gone: the chapter is to be made again, and its book
    /// is paused if it was finished. The chapter still names the file, which may be in another
    /// Voice folder ([`Self::find_voice_book_chapter_file`]). Nothing if the chapter has changed
    /// since.
    pub async fn lose_voice_book_chapter_file(
        &self,
        chapter: FinishedVoiceBookChapter,
        updated_at: String,
    ) -> Result<bool, StoreError> {
        self.call(move |c| {
            let tx = c.transaction()?;
            let n = tx.execute(
                "UPDATE voice_book_chapters SET state = 'pending' \
                 WHERE id = ?1 AND state = 'done' AND file = ?2",
                params![chapter.id, chapter.file],
            )?;
            if n > 0 {
                tx.execute(
                    "UPDATE voice_books SET state = 'paused', updated_at = ?2 \
                     WHERE state = 'done' AND id = ( \
                         SELECT book_id FROM voice_book_chapters WHERE id = ?1 AND skipped = 0)",
                    params![chapter.id, updated_at],
                )?;
            }
            tx.commit()?;
            Ok(n > 0)
        })
        .await
    }

    /// The file a chapter had lost is there again: the chapter is finished, and so is its book
    /// once no chapter of it is left to make. Nothing if the chapter has changed since.
    pub async fn find_voice_book_chapter_file(
        &self,
        chapter: FinishedVoiceBookChapter,
        updated_at: String,
    ) -> Result<bool, StoreError> {
        self.call(move |c| {
            let tx = c.transaction()?;
            let n = tx.execute(
                "UPDATE voice_book_chapters SET state = 'done' \
                 WHERE id = ?1 AND state <> 'done' AND file = ?2",
                params![chapter.id, chapter.file],
            )?;
            if n > 0 {
                tx.execute(
                    "UPDATE voice_books SET state = 'done', error_json = NULL, updated_at = ?2 \
                     WHERE state IN ('paused', 'failed') AND id = ?1 AND NOT EXISTS ( \
                         SELECT 1 FROM voice_book_chapters \
                         WHERE book_id = ?1 AND skipped = 0 AND state <> 'done')",
                    params![chapter.book_id, updated_at],
                )?;
            }
            tx.commit()?;
            Ok(n > 0)
        })
        .await
    }
}

/// A finished chapter and the sound file it names, from the Voice folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinishedVoiceBookChapter {
    /// Owning book id.
    pub book_id: String,
    /// Chapter id.
    pub id: String,
    /// The file, relative to the Voice folder.
    pub file: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn voice_book_lifecycle_and_resume() {
        let store = Store::open_in_memory().unwrap();
        let ts = "2026-12-18T12:00:00.000Z".to_owned();
        store
            .create_voice_book(
                VoiceBookRow {
                    id: "b1".into(),
                    title: "Sample Book".into(),
                    source_name: "sample.epub".into(),
                    model_id: None,
                    model_name: "Kokoro".into(),
                    voice_label: "Heart".into(),
                    voice_ids_json: "[]".into(),
                    pronunciations_json: "[]".into(),
                    state: BookState::Working,
                    rate: 24000,
                    error_json: None,
                    created_at: ts.clone(),
                    updated_at: ts.clone(),
                },
                vec![VoiceBookChapterRow {
                    id: "c1".into(),
                    book_id: "b1".into(),
                    idx: 0,
                    title: "Chapter 1".into(),
                    text: "Hello world.".into(),
                    skipped: false,
                    state: ChapterState::Working,
                    file: None,
                    seconds: 0.0,
                }],
            )
            .await
            .unwrap();

        let paused = store.pause_interrupted_voice_books(ts).await.unwrap();
        assert_eq!(paused, 1);
        let full = store.get_voice_book("b1".into()).await.unwrap().unwrap();
        assert_eq!(full.book.state, BookState::Paused);
        assert_eq!(full.chapters[0].state, ChapterState::Pending);
        assert!(
            store
                .delete_voice_book("b1".into())
                .await
                .unwrap()
                .is_some()
        );
    }
}
