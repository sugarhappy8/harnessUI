//! Installed ESRGAN upscaler models for Studio's Make bigger action (0.7.0 C9.4).

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;
use crate::error::StoreError;
use crate::ids::{now_ms, sql_enum, sql_u64};

sql_enum!(
    /// Where an upscaler file came from.
    UpscalerSource, "upscaler source" {
        /// Downloaded from a Hugging Face search.
        Search => "search",
        /// Imported from a file on this computer.
        Import => "import",
    }
);

/// Input for [`Store::insert_gen_upscaler`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewGenUpscaler {
    /// `hf:<owner>/<repo>:<path>` or `local:<sha256>`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Absolute path of the weights file on disk.
    pub file: String,
    /// Native upscale factor (`2` or `4`).
    pub scale: u8,
    /// Source Hugging Face repository, if downloaded.
    pub repo: Option<String>,
    /// Source commit revision, if downloaded.
    pub revision: Option<String>,
    /// Path in the repository, if downloaded.
    pub path: Option<String>,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Hex SHA-256 of the file.
    pub sha256: String,
    /// Whether searched or imported.
    pub source: UpscalerSource,
}

/// A row of `gen_upscalers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenUpscaler {
    /// Unique identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Absolute path on disk.
    pub file: String,
    /// Native upscale factor (`2` or `4`).
    pub scale: u8,
    /// Source Hugging Face repository, if downloaded.
    pub repo: Option<String>,
    /// Source commit revision, if downloaded.
    pub revision: Option<String>,
    /// Path in the repository, if downloaded.
    pub path: Option<String>,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Hex SHA-256 of the file.
    pub sha256: String,
    /// Whether searched or imported.
    pub source: UpscalerSource,
    /// Unix ms when added.
    pub added_at: i64,
}

const COLS: &str =
    "id, name, file, scale, repo, revision, path, size_bytes, sha256, source, added_at";

fn from_row(r: &Row<'_>) -> rusqlite::Result<GenUpscaler> {
    let scale: i64 = r.get(3)?;
    let size: i64 = r.get(7)?;
    Ok(GenUpscaler {
        id: r.get(0)?,
        name: r.get(1)?,
        file: r.get(2)?,
        scale: u8::try_from(scale).unwrap_or(4),
        repo: r.get(4)?,
        revision: r.get(5)?,
        path: r.get(6)?,
        size_bytes: u64::try_from(size).unwrap_or(0),
        sha256: r.get(8)?,
        source: r.get(9)?,
        added_at: r.get(10)?,
    })
}

fn insert_upscaler(conn: &Connection, u: NewGenUpscaler) -> Result<GenUpscaler, StoreError> {
    if !matches!(u.scale, 2 | 4) {
        return Err(StoreError::InvalidInput(
            "upscaler scale must be 2 or 4".into(),
        ));
    }
    if u.name.trim().is_empty() || u.file.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "upscaler name and file are required".into(),
        ));
    }
    let now = now_ms();
    conn.execute(
        "INSERT INTO gen_upscalers (id, name, file, scale, repo, revision, path, size_bytes, \
         sha256, source, added_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11) \
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, file = excluded.file, \
         scale = excluded.scale, repo = excluded.repo, revision = excluded.revision, \
         path = excluded.path, size_bytes = excluded.size_bytes, sha256 = excluded.sha256, \
         source = excluded.source, added_at = excluded.added_at",
        params![
            u.id,
            u.name.trim(),
            u.file,
            i64::from(u.scale),
            u.repo,
            u.revision,
            u.path,
            sql_u64("size_bytes", u.size_bytes)?,
            u.sha256,
            u.source,
            now
        ],
    )?;
    get_upscaler(conn, &u.id)?.ok_or_else(|| StoreError::not_found_key("upscaler", &u.id))
}

fn get_upscaler(conn: &Connection, id: &str) -> Result<Option<GenUpscaler>, StoreError> {
    let sql = format!("SELECT {COLS} FROM gen_upscalers WHERE id = ?1");
    Ok(conn.query_row(&sql, [id], from_row).optional()?)
}

fn list_upscalers(conn: &Connection) -> Result<Vec<GenUpscaler>, StoreError> {
    let sql = format!("SELECT {COLS} FROM gen_upscalers ORDER BY added_at DESC, id ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn delete_upscaler(conn: &Connection, id: &str) -> Result<Option<GenUpscaler>, StoreError> {
    let row = get_upscaler(conn, id)?;
    if row.is_some() {
        conn.execute("DELETE FROM gen_upscalers WHERE id = ?1", [id])?;
    }
    Ok(row)
}

impl Store {
    /// Inserts or updates an installed ESRGAN upscaler.
    pub async fn insert_gen_upscaler(
        &self,
        upscaler: NewGenUpscaler,
    ) -> Result<GenUpscaler, StoreError> {
        self.call(move |c| insert_upscaler(c, upscaler)).await
    }

    /// Returns one installed upscaler by id.
    pub async fn get_gen_upscaler(&self, id: String) -> Result<Option<GenUpscaler>, StoreError> {
        self.call(move |c| get_upscaler(c, &id)).await
    }

    /// Lists all installed upscalers, newest first.
    pub async fn list_gen_upscalers(&self) -> Result<Vec<GenUpscaler>, StoreError> {
        self.call(|c| list_upscalers(c)).await
    }

    /// Removes an installed upscaler row and returns it if it existed.
    pub async fn delete_gen_upscaler(&self, id: String) -> Result<Option<GenUpscaler>, StoreError> {
        self.call(move |c| delete_upscaler(c, &id)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn upscaler_crud_roundtrip() {
        let store = Store::open_in_memory().unwrap();
        let u = store
            .insert_gen_upscaler(NewGenUpscaler {
                id: "local:abc".into(),
                name: "RealESRGAN 4x".into(),
                file: "/models/@upscalers/realesrgan-x4.safetensors".into(),
                scale: 4,
                repo: None,
                revision: None,
                path: None,
                size_bytes: 67_000_000,
                sha256: "abc".into(),
                source: UpscalerSource::Import,
            })
            .await
            .unwrap();
        assert_eq!(u.scale, 4);
        assert_eq!(store.list_gen_upscalers().await.unwrap().len(), 1);
        assert!(
            store
                .delete_gen_upscaler("local:abc".into())
                .await
                .unwrap()
                .is_some()
        );
        assert!(store.list_gen_upscalers().await.unwrap().is_empty());
    }
}
