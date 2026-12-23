//! Error types for the database side of the crate.

use crate::ids::AuditId;

/// Everything that can go wrong in a [`Store`](crate::Store) call.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StoreError {
    /// SQLite reported an error.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// Bringing the schema up to date failed (or the database was written by a newer app).
    #[error("database migration failed: {0}")]
    Migration(Box<crate::schema::MigrationError>),

    /// Creating the database folder or the database thread failed.
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),

    /// A value could not be converted to or from JSON.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// The row the call refers to does not exist.
    #[error("{what} {id} not found")]
    NotFound {
        /// Which kind of row, e.g. "chat" or "message".
        what: &'static str,
        /// The id that was looked up.
        id: i64,
    },

    /// The string-keyed row the call refers to does not exist.
    #[error("{what} {key} not found")]
    NotFoundKey {
        /// Which kind of row, e.g. "voice book" or "upscaler".
        what: &'static str,
        /// The key that was looked up.
        key: String,
    },

    /// The caller passed a value the store refuses (for example a parent message from
    /// another chat, or `tool_prefs` that are not a JSON object).
    #[error("invalid input: {0}")]
    InvalidInput(String),

    /// The write would break a uniqueness rule (for example a duplicate MCP server name).
    #[error("conflict: {0}")]
    Conflict(String),

    /// [`Store::complete_audit`](crate::Store::complete_audit) was called on a row that
    /// already has a result. The audit log is append-only.
    #[error("audit row {0} already has a result; the audit log is append-only")]
    AuditAlreadyCompleted(AuditId),

    /// Studio already keeps [`MAX_CREATION_RUNS`](crate::MAX_CREATION_RUNS) runs, so a new
    /// one is not recorded (spending stubs do not count).
    #[error(
        "Studio already keeps {} runs, the most it can hold; delete some to make room",
        crate::MAX_CREATION_RUNS
    )]
    TooManyCreations,

    /// A stored value does not have the shape this version of the app expects.
    #[error("stored data is invalid: {0}")]
    Corrupt(String),

    /// The database thread has stopped, so the call could not be delivered or answered.
    #[error("the database thread has stopped")]
    Closed,

    /// The query panicked on the database thread. The thread is still running.
    #[error("the database thread panicked while running a query")]
    Panicked,
}

impl From<crate::schema::MigrationError> for StoreError {
    fn from(value: crate::schema::MigrationError) -> Self {
        Self::Migration(Box::new(value))
    }
}

impl StoreError {
    /// Shorthand for [`StoreError::NotFound`].
    pub(crate) fn not_found(what: &'static str, id: i64) -> Self {
        Self::NotFound { what, id }
    }

    /// Shorthand for [`StoreError::NotFoundKey`].
    pub(crate) fn not_found_key(what: &'static str, key: impl Into<String>) -> Self {
        Self::NotFoundKey {
            what,
            key: key.into(),
        }
    }

    /// True when the error is SQLite reporting a `UNIQUE` constraint failure.
    pub(crate) fn is_unique_violation(err: &rusqlite::Error) -> bool {
        matches!(
            err,
            rusqlite::Error::SqliteFailure(e, _)
                if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
                    || e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
        )
    }

    /// True when SQLite reported that the database file is corrupt or not a database.
    pub(crate) fn sqlite_err_is_damaged(err: &rusqlite::Error) -> bool {
        matches!(
            err,
            rusqlite::Error::SqliteFailure(e, _)
                if matches!(
                    e.code,
                    rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase
                )
        )
    }

    /// True when opening or migrating the database failed because the file is damaged
    /// (corrupt pages or not a SQLite database). False for newer-version, lock, I/O,
    /// foreign-key, or constraint errors.
    pub fn is_damaged(&self) -> bool {
        match self {
            Self::Sqlite(err) => Self::sqlite_err_is_damaged(err),
            Self::Migration(m) => match m.as_ref() {
                crate::schema::MigrationError::Sqlite(err)
                | crate::schema::MigrationError::Step { source: err, .. } => {
                    Self::sqlite_err_is_damaged(err)
                }
                crate::schema::MigrationError::TooNew { .. }
                | crate::schema::MigrationError::ForeignKeys { .. } => false,
            },
            _ => false,
        }
    }
}

/// A string stored in an enum column did not match any known variant.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown {kind} value {value:?}")]
pub struct ParseEnumError {
    /// The enum's name, e.g. "role".
    pub kind: &'static str,
    /// The text that failed to parse.
    pub value: String,
}

impl From<ParseEnumError> for StoreError {
    fn from(value: ParseEnumError) -> Self {
        Self::Corrupt(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::MigrationError;

    fn sqlite_err(code: rusqlite::ErrorCode) -> rusqlite::Error {
        rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error {
                code,
                extended_code: 0,
            },
            None,
        )
    }

    #[test]
    fn is_damaged_only_for_corruption() {
        assert!(StoreError::Sqlite(sqlite_err(rusqlite::ErrorCode::DatabaseCorrupt)).is_damaged());
        assert!(StoreError::Sqlite(sqlite_err(rusqlite::ErrorCode::NotADatabase)).is_damaged());
        assert!(
            StoreError::Migration(Box::new(MigrationError::Step {
                step: 3,
                source: sqlite_err(rusqlite::ErrorCode::DatabaseCorrupt),
            }))
            .is_damaged()
        );
        assert!(
            !StoreError::Migration(Box::new(MigrationError::TooNew {
                found: 99,
                known: 11
            }))
            .is_damaged()
        );
        assert!(
            !StoreError::Migration(Box::new(MigrationError::Step {
                step: 3,
                source: sqlite_err(rusqlite::ErrorCode::ConstraintViolation),
            }))
            .is_damaged()
        );
        assert!(!StoreError::Sqlite(sqlite_err(rusqlite::ErrorCode::DiskFull)).is_damaged());
        assert!(!StoreError::Sqlite(sqlite_err(rusqlite::ErrorCode::DatabaseBusy)).is_damaged());
        assert!(!StoreError::Io(std::io::Error::other("io")).is_damaged());
    }
}
