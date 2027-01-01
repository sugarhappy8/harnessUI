//! Local storage for the app (ARCHITECTURE.md section 12).
//!
//! - [`Store`]: the SQLite database (chats and the message tree, history search, tool calls,
//!   compaction summaries, attachments, the append-only audit log, models, downloads,
//!   configuration, Studio's runs, their files, the installed picture and video models,
//!   their LoRAs and the accepted model licences, and Voice's installed voice models, the
//!   voices a person made and the clips of speech). One dedicated OS thread owns the
//!   connection; every method is async and talks to that thread over a channel, so no
//!   async task blocks on disk.
//! - [`secrets`]: OS keychain storage for API keys and tokens. SQLite holds only
//!   [`SecretRef`]s.
//!
//! The database lives in the app's *local* data folder (never the roaming one) in WAL mode.

#![warn(missing_docs)]

mod actor;
mod artifacts;
mod audit;
mod books;
mod chat_usage;
mod chats;
mod config;
pub mod copy;
mod creations;
mod error;
mod gen_loras;
mod gen_models;
mod gen_upscalers;
mod ids;
mod library;
mod models;
mod outputs;
mod pinned;
mod projects;
mod remix;
pub mod restore;
pub mod restore_check;
mod schedules;
mod schema;
pub mod secrets;
mod sources;
mod tasks;
mod tools;
mod voice;

pub use actor::{FreeBytesFn, OpenOptions, Store, UpgradeCopy};
pub use artifacts::{
    Artifact, ArtifactAuthor, ArtifactId, ArtifactKind, ArtifactVersion, ArtifactVersionInfo,
    MAX_ARTIFACT_BYTES, MAX_ARTIFACT_TITLE_CHARS, MAX_ARTIFACT_VERSIONS, MAX_ARTIFACTS_PER_CHAT,
    NewArtifact, Provenance,
};
pub use audit::{
    AUDIT_CSV_COLUMNS, AuditDecision, AuditEntry, AuditQuery, AuditResult, AuditRow,
    KEEP_FINGERPRINT, MAX_AUDIT_ARGS_BYTES, MAX_AUDIT_STRING_CHARS, audit_rows_to_csv,
    audit_rows_to_jsonl,
};
pub use books::{
    BookState, ChapterState, FinishedVoiceBookChapter, PartState, PronunciationRule,
    VoiceBookChapterRow, VoiceBookFull, VoiceBookPartRow, VoiceBookRow,
};
pub use chat_usage::{ChatUsageStats, ModelUsage};
pub use chats::{
    Chat, ChatPatch, ChatSummary, ListChats, Message, MessagePatch, MessageStatus, MessagesAfter,
    NewChat, NewMessage, Role,
};
pub use config::{
    ApprovedFolder, McpServer, McpServerInput, McpToolPref, Provider, ProviderInput, Skill,
    SkillInput,
};
pub use creations::{
    CreationKind, CreationOutput, CreationPatch, CreationQuery, CreationRun, CreationStatus,
    CreationUsage, Deleted, LocalRunTime, MAX_CREATION_RUNS, NewCreationOutput, NewCreationRun,
    RunCursor, RunsOn,
};
pub use error::{ParseEnumError, StoreError};
pub use gen_loras::{GenLora, LoraFileFormat, LoraSource, NewGenLora};
pub use gen_models::{GenModel, GenSource, LicenseAcceptance, NewGenModel};
pub use gen_upscalers::{GenUpscaler, NewGenUpscaler, UpscalerSource};
pub use ids::{
    AttachmentId, AuditId, ChatId, DownloadId, FolderId, McpServerId, MessageId, ModelId,
    ProjectId, ProviderId, SkillId, SummaryId, ToolCallId, double_option,
};
pub use library::{
    DEFAULT_LIBRARY_ID, DocLocation, FolderCounts, Library, LibraryChunkDetail, LibraryCounts,
    LibraryDocKind, LibraryDocState, LibraryFileFilter, LibraryFileRow, LibraryFolder,
    LibraryFtsHit, LibrarySkipReason, MAX_LIBRARY_FILES_PAGE, NewLibraryChunk, PendingLibraryDoc,
};
pub use models::{
    Download, DownloadPatch, DownloadStatus, ModelInput, ModelRecord, ModelSource, NewDownload,
};
pub use outputs::{
    MAX_LINE_CHARS, MAX_OUTPUT_BYTES, MAX_OUTPUTS_PER_CHAT, NewToolOutput, OutputLine,
    StoredToolOutput, ToolOutputInfo, output_lines,
};
pub use pinned::{MAX_PIN_CHARS, MAX_PINS_PER_CHAT, Pin, PinScope, clean_pin_text};
pub use projects::{MAX_PROJECT_NAME_CHARS, MAX_PROJECTS, Project, ProjectPatch};
pub use remix::{
    MAX_REMIX_INGREDIENT_NAME, MAX_REMIX_PROJECT_NAME, NewRemixClip, NewRemixIngredient,
    NewRemixProject, REMIX_ASPECT_RATIOS, RemixClip, RemixClipPatch, RemixIngredient,
    RemixIngredientKind, RemixIngredientPatch, RemixIngredientRole, RemixProject, RemixProjectFull,
    RemixProjectPatch,
};
pub use schedules::{
    MAX_RUNS_PER_SCHEDULE, MAX_SCHEDULE_NAME_CHARS, MAX_SCHEDULE_PROMPT_CHARS, MAX_SCHEDULES,
    NewSchedule, RecordRunOutcome, Schedule, SchedulePatch, ScheduleRule, ScheduleRuleKind,
    ScheduleRun, ScheduleRunKind, ScheduleRunState, parse_hm, validate_schedule,
};
pub use schema::{MIGRATIONS, MigrationError};
pub use secrets::{
    ChunkedSecretStore, KeychainSecretStore, MemorySecretStore, SecretError, SecretRef,
    SecretStore, platform_default,
};
pub use sources::{
    EXCERPT_FULL_NOTE, EXCERPT_GAP, MAX_EXCERPT_CHARS, MAX_SNIPPET_CHARS, MAX_SOURCE_TITLE_CHARS,
    MAX_SOURCE_URL_CHARS, MAX_SOURCES_PER_CHAT, NewSource, Source, SourceKind, merge_text,
};
pub use tasks::{
    ChangedFile, FileChange, MAX_CHANGED_FILES, MAX_CHECKS, StepStatus, Task, TaskCheck, TaskNote,
    TaskState, TaskStatus, TaskStep, UserMarks,
};
pub use tools::{
    Attachment, NewAttachment, NewSummary, NewToolCall, Summary, ToolCall, ToolCallFinish,
    ToolCallStatus,
};
pub use voice::{ClipState, VoiceClipRow, VoiceFile, VoiceModelRow, VoiceRow, VoiceSource};

/// Current SQLite schema version (`PRAGMA user_version`) after all shipped migrations.
pub fn latest_schema_version() -> u32 {
    MIGRATIONS.len() as u32
}
