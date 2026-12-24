//! Schema migrations, tracked in `PRAGMA user_version`.
//!
//! Rules for later milestones: never edit a migration that has shipped; append a new
//! entry to [`MIGRATIONS`] instead. Pragmas (WAL, synchronous, foreign keys, busy timeout)
//! are set at open time in [`crate::actor`], outside migrations.
//!
//! A small runner instead of `rusqlite_migration`: that crate pins rusqlite 0.40, whose
//! bundled SQLite has RUSTSEC-2026-0459, and the runner is a few lines.

use rusqlite::Connection;

/// Version 1: every table listed in ARCHITECTURE.md section 12.
///
/// Every table whose rows can be deleted uses `AUTOINCREMENT`, so an id is never handed out
/// twice. Without it SQLite reuses the highest deleted rowid: audit rows of a deleted chat
/// (`audit_log.chat_id` deliberately outlives the chat) would be attributed to the next
/// chat, and a stale id held by a running turn, tool or dialog could hit a different row.
const V1: &str = r#"
CREATE TABLE chats (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    title            TEXT    NOT NULL,
    model_ref        TEXT,
    system_prompt    TEXT,
    leaf_message_id  INTEGER REFERENCES messages(id) ON DELETE SET NULL,
    tool_prefs       TEXT    NOT NULL DEFAULT '{}' CHECK (json_valid(tool_prefs)),
    working_folder   TEXT,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL,
    archived         INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1))
);
CREATE INDEX chats_updated ON chats(updated_at DESC, id DESC);
CREATE INDEX chats_leaf ON chats(leaf_message_id);

CREATE TABLE messages (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    chat_id            INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    parent_id          INTEGER REFERENCES messages(id) ON DELETE CASCADE,
    role               TEXT    NOT NULL CHECK (role IN ('system', 'user', 'assistant', 'tool')),
    content            TEXT    NOT NULL CHECK (json_valid(content)),
    reasoning          TEXT,
    status             TEXT    NOT NULL DEFAULT 'complete'
                               CHECK (status IN ('streaming', 'complete', 'stopped', 'error')),
    model_ref          TEXT,
    prompt_tokens      INTEGER,
    completion_tokens  INTEGER,
    tokens_per_second  REAL,
    error              TEXT    CHECK (error IS NULL OR json_valid(error)),
    search_text        TEXT    NOT NULL DEFAULT '',
    created_at         INTEGER NOT NULL
);
CREATE INDEX messages_chat ON messages(chat_id, id);
CREATE INDEX messages_parent ON messages(parent_id);

-- A message's parent must be in the same chat.
CREATE TRIGGER messages_parent_same_chat BEFORE INSERT ON messages
WHEN NEW.parent_id IS NOT NULL
 AND (SELECT chat_id FROM messages WHERE id = NEW.parent_id) IS NOT NEW.chat_id
BEGIN
    SELECT RAISE(ABORT, 'parent message belongs to another chat');
END;

-- Full-text index over the plain-text projection callers store in messages.search_text.
-- External content: the text lives once, in messages. Trigram: substring and CJK search.
CREATE VIRTUAL TABLE messages_fts USING fts5(
    search_text,
    content = 'messages',
    content_rowid = 'id',
    tokenize = 'trigram'
);
CREATE TRIGGER messages_fts_insert AFTER INSERT ON messages BEGIN
    INSERT INTO messages_fts(rowid, search_text) VALUES (NEW.id, NEW.search_text);
END;
CREATE TRIGGER messages_fts_delete AFTER DELETE ON messages BEGIN
    INSERT INTO messages_fts(messages_fts, rowid, search_text)
        VALUES ('delete', OLD.id, OLD.search_text);
END;
CREATE TRIGGER messages_fts_update AFTER UPDATE OF search_text ON messages BEGIN
    INSERT INTO messages_fts(messages_fts, rowid, search_text)
        VALUES ('delete', OLD.id, OLD.search_text);
    INSERT INTO messages_fts(rowid, search_text) VALUES (NEW.id, NEW.search_text);
END;

CREATE TABLE tool_calls (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    message_id      INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    call_id         TEXT    NOT NULL,
    server          TEXT    NOT NULL,
    tool            TEXT    NOT NULL,
    arguments       TEXT    NOT NULL CHECK (json_valid(arguments)),
    status          TEXT    NOT NULL CHECK (status IN
                        ('pending', 'running', 'ok', 'error', 'denied', 'cancelled', 'not_run', 'interrupted')),
    started_at      INTEGER NOT NULL,
    finished_at     INTEGER,
    duration_ms     INTEGER,
    result_summary  TEXT,
    result_ref      TEXT,
    UNIQUE (message_id, call_id)
);

CREATE TABLE summaries (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    chat_id          INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    last_message_id  INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    text             TEXT    NOT NULL,
    created_at       INTEGER NOT NULL
);
CREATE INDEX summaries_chat ON summaries(chat_id, last_message_id);
CREATE INDEX summaries_last_message ON summaries(last_message_id);

CREATE TABLE attachments (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    chat_id         INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    sha256          TEXT    NOT NULL,
    mime            TEXT    NOT NULL,
    file_name       TEXT    NOT NULL,
    size_bytes      INTEGER NOT NULL CHECK (size_bytes >= 0),
    bytes_path      TEXT    NOT NULL,
    extracted_text  TEXT,
    created_at      INTEGER NOT NULL
);
CREATE INDEX attachments_chat ON attachments(chat_id);
CREATE INDEX attachments_bytes_path ON attachments(bytes_path);

-- Append-only: one row per tool call or held-navigation decision (section 13.7).
-- chat_id is deliberately not a foreign key: deleting a chat must not erase its audit trail.
CREATE TABLE audit_log (
    id               INTEGER PRIMARY KEY,
    ts               INTEGER NOT NULL,
    chat_id          INTEGER,
    server           TEXT    NOT NULL,
    tool             TEXT    NOT NULL,
    arguments        TEXT    NOT NULL CHECK (json_valid(arguments)),
    preview          TEXT    NOT NULL,
    risk             TEXT    NOT NULL,
    decision         TEXT    NOT NULL CHECK (decision IN
                        ('allow_once', 'allow_for_chat', 'allowed_by_grant', 'allowed_without_prompt',
                         'denied', 'cancelled', 'refused_by_policy')),
    decided_by       TEXT    NOT NULL,
    note             TEXT,
    result_status    TEXT,
    result_summary   TEXT,
    duration_ms      INTEGER,
    parent_audit_id  INTEGER REFERENCES audit_log(id)
);
CREATE INDEX audit_log_ts ON audit_log(ts, id);
CREATE INDEX audit_log_chat ON audit_log(chat_id, ts);
CREATE INDEX audit_log_parent ON audit_log(parent_audit_id);

CREATE TRIGGER audit_log_no_delete BEFORE DELETE ON audit_log BEGIN
    SELECT RAISE(ABORT, 'audit_log is append-only');
END;
-- The only permitted update fills in the result of a row that has none yet.
CREATE TRIGGER audit_log_no_rewrite BEFORE UPDATE ON audit_log
WHEN OLD.result_status IS NOT NULL
  OR NEW.id IS NOT OLD.id
  OR NEW.ts IS NOT OLD.ts
  OR NEW.chat_id IS NOT OLD.chat_id
  OR NEW.server IS NOT OLD.server
  OR NEW.tool IS NOT OLD.tool
  OR NEW.arguments IS NOT OLD.arguments
  OR NEW.preview IS NOT OLD.preview
  OR NEW.risk IS NOT OLD.risk
  OR NEW.decision IS NOT OLD.decision
  OR NEW.decided_by IS NOT OLD.decided_by
  OR NEW.note IS NOT OLD.note
  OR NEW.parent_audit_id IS NOT OLD.parent_audit_id
BEGIN
    SELECT RAISE(ABORT, 'audit_log is append-only');
END;

CREATE TABLE models (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    path          TEXT    NOT NULL UNIQUE,
    repo          TEXT,
    file_name     TEXT    NOT NULL,
    size_bytes    INTEGER NOT NULL CHECK (size_bytes >= 0),
    sha256        TEXT,
    gguf_summary  TEXT    NOT NULL DEFAULT '{}' CHECK (json_valid(gguf_summary)),
    added_at      INTEGER NOT NULL,
    source        TEXT    NOT NULL CHECK (source IN ('download', 'import'))
);

CREATE TABLE downloads (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    group_id    TEXT    NOT NULL,
    repo        TEXT    NOT NULL,
    file        TEXT    NOT NULL,
    url         TEXT    NOT NULL,
    dest_path   TEXT    NOT NULL,
    size_bytes  INTEGER NOT NULL CHECK (size_bytes >= 0),
    sha256      TEXT    NOT NULL,
    bytes_done  INTEGER NOT NULL DEFAULT 0 CHECK (bytes_done >= 0),
    status      TEXT    NOT NULL CHECK (status IN
                    ('queued', 'downloading', 'paused', 'verifying', 'completed', 'failed', 'cancelled')),
    etag        TEXT,
    error       TEXT,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE INDEX downloads_group ON downloads(group_id);

CREATE TABLE providers (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT    NOT NULL,
    kind        TEXT    NOT NULL,
    base_url    TEXT    NOT NULL,
    secret_ref  TEXT,
    enabled     INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_at  INTEGER NOT NULL
);

CREATE TABLE mcp_servers (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    name             TEXT    NOT NULL UNIQUE,
    config           TEXT    NOT NULL CHECK (json_valid(config)),
    enabled          INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    acknowledged_at  INTEGER,
    protocol_era     TEXT,
    created_at       INTEGER NOT NULL
);

CREATE TABLE mcp_tool_prefs (
    server_id       INTEGER NOT NULL REFERENCES mcp_servers(id) ON DELETE CASCADE,
    tool_name       TEXT    NOT NULL,
    enabled         INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    allow_any_args  INTEGER NOT NULL DEFAULT 0 CHECK (allow_any_args IN (0, 1)),
    always_ask      INTEGER NOT NULL DEFAULT 0 CHECK (always_ask IN (0, 1)),
    fingerprint     TEXT,
    PRIMARY KEY (server_id, tool_name)
);

CREATE TABLE skills (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    name         TEXT    NOT NULL UNIQUE,
    dir          TEXT    NOT NULL,
    enabled      INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    imported_at  INTEGER NOT NULL
);

CREATE TABLE approved_folders (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    path        TEXT    NOT NULL,
    chat_id     INTEGER REFERENCES chats(id) ON DELETE CASCADE,
    created_at  INTEGER NOT NULL
);
-- NULL chat_id means global; ifnull() makes two global rows for one path collide.
CREATE UNIQUE INDEX approved_folders_unique ON approved_folders(path, ifnull(chat_id, 0));
CREATE INDEX approved_folders_chat ON approved_folders(chat_id);

CREATE TABLE settings (
    key         TEXT    PRIMARY KEY,
    value       TEXT    NOT NULL CHECK (json_valid(value)),
    updated_at  INTEGER NOT NULL
);
"#;

/// Version 2 (app 0.0.4): artifacts, sources, task state, pinned instructions and stored
/// tool output. Not shipped until 0.0.4 is released; until then each block may still be
/// changed by the feature that owns it (the name in brackets), and only by that feature.
const V2: &str = r#"
-- [artifacts] Documents, pages, diagrams and small tools the model made, shown beside the chat.
CREATE TABLE artifacts (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    chat_id     INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    title       TEXT    NOT NULL,
    kind        TEXT    NOT NULL CHECK (kind IN ('markdown', 'html', 'svg', 'mermaid')),
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE INDEX artifacts_chat ON artifacts(chat_id, updated_at DESC, id DESC);

CREATE TABLE artifact_versions (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    artifact_id  INTEGER NOT NULL REFERENCES artifacts(id) ON DELETE CASCADE,
    version      INTEGER NOT NULL CHECK (version >= 1),
    content      TEXT    NOT NULL,
    author       TEXT    NOT NULL CHECK (author IN ('model', 'user')),
    note         TEXT,
    created_at   INTEGER NOT NULL,
    -- 1 when content from outside the conversation (files, web pages, tool results) had
    -- entered the chat before this version was written, or when the version it was made
    -- from has the mark. A page with the mark runs no script until the user allows it.
    after_outside INTEGER NOT NULL DEFAULT 0 CHECK (after_outside IN (0, 1)),
    UNIQUE (artifact_id, version)
);
-- [/artifacts]

-- [sources] What a web search retrieved, numbered per chat so an answer can cite [n].
CREATE TABLE sources (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    chat_id         INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    n               INTEGER NOT NULL CHECK (n >= 1),
    url             TEXT    NOT NULL,
    title           TEXT    NOT NULL,
    site            TEXT    NOT NULL,
    snippet         TEXT    NOT NULL DEFAULT '',
    excerpt         TEXT    NOT NULL DEFAULT '',
    content_sha256  TEXT,
    official        INTEGER NOT NULL DEFAULT 0 CHECK (official IN (0, 1)),
    version_note    TEXT,
    query           TEXT    NOT NULL DEFAULT '',
    fetched_at      INTEGER,
    created_at      INTEGER NOT NULL,
    UNIQUE (chat_id, n)
);
-- An address is one source in a chat: found again, it keeps its number.
CREATE UNIQUE INDEX sources_chat_url ON sources(chat_id, url);
-- [/sources]

-- [task] One task record per chat: goal, constraints, steps, changed files, checks, next action.
CREATE TABLE tasks (
    chat_id     INTEGER PRIMARY KEY REFERENCES chats(id) ON DELETE CASCADE,
    state       TEXT    NOT NULL CHECK (json_valid(state)),
    status      TEXT    NOT NULL CHECK (status IN ('active', 'paused', 'done')),
    updated_at  INTEGER NOT NULL
);
-- [/task]

-- [pinned] Instructions the user pinned. chat_id NULL: every chat. The text is plain text,
-- 1 to 1,000 characters (pinned.rs checks it first and says why; this is the backstop).
CREATE TABLE pinned_instructions (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    chat_id     INTEGER REFERENCES chats(id) ON DELETE CASCADE,
    text        TEXT    NOT NULL CHECK (length(text) BETWEEN 1 AND 1000),
    position    INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL
);
CREATE INDEX pinned_instructions_chat ON pinned_instructions(chat_id, position, id);
-- [/pinned]

-- [outputs] The full text of tool results the model saw shortened, for read_output.
CREATE TABLE tool_outputs (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    chat_id     INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    call_id     TEXT    NOT NULL,
    tool        TEXT    NOT NULL,
    content     TEXT    NOT NULL,
    bytes       INTEGER NOT NULL CHECK (bytes >= 0),
    lines       INTEGER NOT NULL CHECK (lines >= 0),
    created_at  INTEGER NOT NULL
);
CREATE INDEX tool_outputs_chat ON tool_outputs(chat_id, id);
-- [/outputs]

-- [allow all] The audit log learns one more decision, 'allowed_by_mode': a call that the
-- chat's Allow all mode let through without a card. SQLite cannot change a CHECK in place,
-- so the table is rebuilt: every row is copied with its id, then the indexes and the
-- append-only triggers are created again exactly as in version 1. Dropping a table fires no
-- triggers, and renaming the new table carries its own parent reference along.
CREATE TABLE audit_log_v2 (
    id               INTEGER PRIMARY KEY,
    ts               INTEGER NOT NULL,
    chat_id          INTEGER,
    server           TEXT    NOT NULL,
    tool             TEXT    NOT NULL,
    arguments        TEXT    NOT NULL CHECK (json_valid(arguments)),
    preview          TEXT    NOT NULL,
    risk             TEXT    NOT NULL,
    decision         TEXT    NOT NULL CHECK (decision IN
                        ('allow_once', 'allow_for_chat', 'allowed_by_grant', 'allowed_without_prompt',
                         'allowed_by_mode', 'denied', 'cancelled', 'refused_by_policy')),
    decided_by       TEXT    NOT NULL,
    note             TEXT,
    result_status    TEXT,
    result_summary   TEXT,
    duration_ms      INTEGER,
    parent_audit_id  INTEGER REFERENCES audit_log_v2(id)
);
INSERT INTO audit_log_v2 (id, ts, chat_id, server, tool, arguments, preview, risk, decision,
    decided_by, note, result_status, result_summary, duration_ms, parent_audit_id)
SELECT id, ts, chat_id, server, tool, arguments, preview, risk, decision,
    decided_by, note, result_status, result_summary, duration_ms, parent_audit_id
FROM audit_log ORDER BY id;
DROP TABLE audit_log;
ALTER TABLE audit_log_v2 RENAME TO audit_log;
CREATE INDEX audit_log_ts ON audit_log(ts, id);
CREATE INDEX audit_log_chat ON audit_log(chat_id, ts);
CREATE INDEX audit_log_parent ON audit_log(parent_audit_id);

CREATE TRIGGER audit_log_no_delete BEFORE DELETE ON audit_log BEGIN
    SELECT RAISE(ABORT, 'audit_log is append-only');
END;
CREATE TRIGGER audit_log_no_rewrite BEFORE UPDATE ON audit_log
WHEN OLD.result_status IS NOT NULL
  OR NEW.id IS NOT OLD.id
  OR NEW.ts IS NOT OLD.ts
  OR NEW.chat_id IS NOT OLD.chat_id
  OR NEW.server IS NOT OLD.server
  OR NEW.tool IS NOT OLD.tool
  OR NEW.arguments IS NOT OLD.arguments
  OR NEW.preview IS NOT OLD.preview
  OR NEW.risk IS NOT OLD.risk
  OR NEW.decision IS NOT OLD.decision
  OR NEW.decided_by IS NOT OLD.decided_by
  OR NEW.note IS NOT OLD.note
  OR NEW.parent_audit_id IS NOT OLD.parent_audit_id
BEGIN
    SELECT RAISE(ABORT, 'audit_log is append-only');
END;
-- [/allow all]
"#;

/// Version 3 (app 0.1.0): Studio. The pictures and videos made in Studio, by a company's
/// computers through an endpoint or by the Studio engine on this computer, the files they
/// made, the picture and video models installed for the engine, and the model licences the
/// user accepted. Not shipped until 0.1.0 is released.
const V3: &str = r#"
-- One press of Create. A run whose endpoint is deleted keeps the endpoint's name and host;
-- a run on this computer has no endpoint (runs_on keeps the two apart). A run deleted on the
-- day it was made stays as a spending stub (deleted_at set; prompt, settings and added
-- pictures cleared) until the next day, so deleting a result never lowers today's spending.
CREATE TABLE creation_runs (
    id             TEXT    PRIMARY KEY,
    kind           TEXT    NOT NULL CHECK (kind IN ('image', 'video')),
    runs_on        TEXT    NOT NULL DEFAULT 'cloud' CHECK (runs_on IN ('cloud', 'local')),
    provider_id    INTEGER REFERENCES providers(id) ON DELETE SET NULL,
    provider_name  TEXT    NOT NULL,
    provider_host  TEXT    NOT NULL,
    model          TEXT    NOT NULL,
    model_label    TEXT    NOT NULL,
    prompt         TEXT    NOT NULL,
    -- Exactly what was sent, never a key.
    params_json    TEXT    NOT NULL CHECK (json_valid(params_json)),
    -- The added pictures: sha256 and role of each.
    refs_json      TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(refs_json)),
    status         TEXT    NOT NULL CHECK (status IN
                       ('queued', 'sending', 'waiting', 'running', 'downloading',
                        'done', 'failed', 'blocked', 'cancelled', 'interrupted')),
    remote_id      TEXT,
    progress       REAL,
    estimate_usd   REAL,
    cost_usd       REAL,
    -- The error and the company's code, and whether the run was charged.
    error_json     TEXT    CHECK (error_json IS NULL OR json_valid(error_json)),
    -- The run's audit row, completed when the run ends (also after a restart).
    audit_id       INTEGER,
    -- The company OpenRouter ran it at, when known.
    upstream       TEXT,
    -- A run on this computer: the installed model, the engine's build number, the device
    -- it ran on and how long it took.
    gen_model_id   TEXT,
    engine_build   INTEGER,
    device         TEXT,
    elapsed_ms     INTEGER,
    created_at     INTEGER NOT NULL,
    started_at     INTEGER,
    finished_at    INTEGER,
    deleted_at     INTEGER
);
CREATE INDEX creation_runs_created ON creation_runs(created_at);
CREATE INDEX creation_runs_live ON creation_runs(status)
    WHERE status IN ('queued', 'sending', 'waiting', 'running', 'downloading');

-- One file a run made, in the gallery folder.
CREATE TABLE creation_outputs (
    id           TEXT    PRIMARY KEY,
    run_id       TEXT    NOT NULL REFERENCES creation_runs(id) ON DELETE CASCADE,
    idx          INTEGER NOT NULL,
    path         TEXT    NOT NULL,
    thumb_path   TEXT,
    mime         TEXT    NOT NULL,
    size_bytes   INTEGER NOT NULL CHECK (size_bytes >= 0),
    width        INTEGER,
    height       INTEGER,
    duration_ms  INTEGER,
    seed         INTEGER,
    starred      INTEGER NOT NULL DEFAULT 0 CHECK (starred IN (0, 1)),
    created_at   INTEGER NOT NULL
);
CREATE INDEX creation_outputs_run ON creation_outputs(run_id, idx);

-- Picture and video models installed for the Studio engine. Never in `models`, which feeds
-- the chat picker.
CREATE TABLE gen_models (
    -- The catalog id, or "hf:<owner>/<repo>:<file>" for a searched model.
    id          TEXT    PRIMARY KEY,
    catalog_id  TEXT,
    name        TEXT    NOT NULL,
    kind        TEXT    NOT NULL CHECK (kind IN ('image', 'image-edit', 'video')),
    family      TEXT    NOT NULL,
    -- [{role, repo, revision, path, file, size, sha256, license}]
    parts_json  TEXT    NOT NULL CHECK (json_valid(parts_json)),
    size_bytes  INTEGER NOT NULL CHECK (size_bytes >= 0),
    source      TEXT    NOT NULL CHECK (source IN ('catalog', 'search')),
    added_at    INTEGER NOT NULL
);

-- Model licences the user accepted before a download: one row per licence text (its
-- SHA-256). catalog_id records which model it was accepted for (NULL: a searched model or
-- the engine).
CREATE TABLE license_acceptances (
    sha256       TEXT    PRIMARY KEY,
    license_id   TEXT    NOT NULL,
    catalog_id   TEXT,
    accepted_at  INTEGER NOT NULL
);
"#;

/// Version 4 (app 0.2.0): Studio runs any picture or video model the pinned engine
/// supports. Each installed model names the engine recipe it runs with (`recipe_id`), a
/// model can be imported from a file on this computer (source `import`), and LoRAs get
/// their own table. Not shipped until 0.2.0 is released.
///
/// SQLite cannot change a CHECK in place, so `gen_models` is rebuilt, as version 2 rebuilt
/// the audit log: every row is copied as it was, and each of 0.1.x's six families (the only
/// ones 0.1.x wrote, catalog or searched) gets its recipe, as `GenFamily::recipe_id` gives
/// it. Nothing references `gen_models` (`creation_runs.gen_model_id` is not a foreign key),
/// and it has no index, trigger or view to create again.
const V4: &str = r#"
CREATE TABLE gen_models_v4 (
    id TEXT PRIMARY KEY, catalog_id TEXT, name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('image', 'image-edit', 'video')),
    -- a 0.1.x family word, an engine version word (models::sd::SdVersion), or 'unknown'
    family TEXT NOT NULL,
    -- an engine recipe id (catalog/sd-recipes.json); NULL: the model needs Set it up yourself
    recipe_id TEXT,
    parts_json TEXT NOT NULL CHECK (json_valid(parts_json)),
    size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
    source TEXT NOT NULL CHECK (source IN ('catalog', 'search', 'import')),
    added_at INTEGER NOT NULL);
INSERT INTO gen_models_v4 SELECT id, catalog_id, name, kind, family,
    CASE family WHEN 'flux2-klein-4b' THEN 'flux2-klein-4b' WHEN 'flux3-image-klein' THEN 'flux3-klein'
        WHEN 'z-image-turbo' THEN 'z-image-turbo' WHEN 'wan2.2-ti2v-5b' THEN 'wan22-ti2v-5b'
        WHEN 'wan2.2-ti2v-5b-fast' THEN 'wan22-ti2v-5b' WHEN 'wan2.1-t2v-1.3b' THEN 'wan21-t2v' ELSE NULL END,
    parts_json, size_bytes, source, added_at FROM gen_models;
DROP TABLE gen_models;
ALTER TABLE gen_models_v4 RENAME TO gen_models;
CREATE TABLE gen_loras (
    id TEXT PRIMARY KEY,                -- "hf:<owner>/<repo>:<path>" or "local:<sha256>"
    name TEXT NOT NULL,
    file TEXT NOT NULL,                 -- absolute, under <models>/@loras
    rel_name TEXT NOT NULL UNIQUE,      -- relative to <models>/@loras, '/' separators, no extension
    repo TEXT, revision TEXT, path TEXT,
    size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
    sha256 TEXT NOT NULL,
    base_hint TEXT,                     -- an engine version word
    format TEXT NOT NULL CHECK (format IN ('kohya', 'peft', 'lycoris', 'diff')),
    source TEXT NOT NULL CHECK (source IN ('search', 'import')),
    added_at INTEGER NOT NULL);
"#;

/// Version 5 (app 0.3.0): Voice. The voice models installed for the voice engine, the
/// voices a person made from their own audio, and the clips of speech made in Voice.
///
/// It only adds tables and indexes, so a 0.2.x database upgrades by this one step and
/// keeps every row it has; an older one takes version 4 first. Not shipped until 0.3.0 is
/// released.
///
/// Times here are text, not Unix milliseconds: RFC 3339 in UTC with milliseconds
/// (`2026-11-30T09:15:02.123Z`), the form the audit export writes. Every time has the same
/// width, so their order as text is their order in time.
const V5: &str = r#"
-- Voice models installed for the voice engine: a backbone and the mmproj it speaks
-- through. Never in `models`, which feeds the chat picker, or in `gen_models`.
CREATE TABLE voice_models (
    -- "catalog:<id>", "repo:<sha16>" or "local:<sha16>"
    id               TEXT    NOT NULL PRIMARY KEY,
    catalog_id       TEXT,
    name             TEXT    NOT NULL,
    -- the mmproj's projector type, for example 'kokoro'
    family           TEXT    NOT NULL,
    clones           INTEGER NOT NULL CHECK (clones IN (0, 1)),
    -- 1: a family this app's tests have run
    tried            INTEGER NOT NULL CHECK (tried IN (0, 1)),
    -- the names of its built-in voices, a JSON array; NULL until it has been loaded once
    voices_json      TEXT    CHECK (voices_json IS NULL OR json_valid(voices_json)),
    default_voice    TEXT,
    -- language codes, a JSON array; empty when unknown
    languages_json   TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(languages_json)),
    size_bytes       INTEGER NOT NULL CHECK (size_bytes >= 0),
    source           TEXT    NOT NULL CHECK (source IN ('catalog', 'search', 'import')),
    repo             TEXT,
    revision         TEXT,
    -- Each file's path is relative to the models folder. With local = 1 it is absolute: a
    -- file the person brought, used where it is.
    backbone_path    TEXT    NOT NULL,
    backbone_size    INTEGER NOT NULL CHECK (backbone_size >= 0),
    backbone_sha256  TEXT    NOT NULL,
    backbone_local   INTEGER NOT NULL CHECK (backbone_local IN (0, 1)),
    mmproj_path      TEXT    NOT NULL,
    mmproj_size      INTEGER NOT NULL CHECK (mmproj_size >= 0),
    mmproj_sha256    TEXT    NOT NULL,
    mmproj_local     INTEGER NOT NULL CHECK (mmproj_local IN (0, 1)),
    licence_json     TEXT    CHECK (licence_json IS NULL OR json_valid(licence_json)),
    added_at         TEXT    NOT NULL
);

-- Voices a person made from their own audio. The reference recording is a file under the
-- Voice folder's voices/<id>/; no path or file name of the audio it came from is kept.
CREATE TABLE voices (
    id                TEXT    NOT NULL PRIMARY KEY,
    name              TEXT    NOT NULL,
    -- The name lower-cased by the app, which knows every alphabet (SQLite's lower() changes
    -- A to Z only). Unique: a "Name:" line means one voice, however it is typed.
    name_key          TEXT    NOT NULL,
    language          TEXT,
    -- what the reference says, when the person wrote it down
    transcript        TEXT,
    kind              TEXT    NOT NULL CHECK (kind IN ('reference')),
    reference_sha256  TEXT    NOT NULL,
    seconds           REAL    NOT NULL CHECK (seconds >= 0),
    -- the audio files it was made from: the SHA-256 and length of each
    sources_json      TEXT    NOT NULL CHECK (json_valid(sources_json)),
    -- the consent statement the person ticked: its version, its words and when
    consent_version   INTEGER NOT NULL CHECK (consent_version >= 1),
    consent_text      TEXT    NOT NULL,
    consent_at        TEXT    NOT NULL,
    created_at        TEXT    NOT NULL
);
CREATE UNIQUE INDEX voices_name ON voices(name_key);

-- Clips of speech made in Voice: one WAV each, under the Voice folder. A clip outlives
-- its model (model_id becomes NULL, model_name stays) and the voices it was spoken in
-- (voice_label and voice_ids_json are a record, not links).
CREATE TABLE voice_clips (
    id              TEXT    NOT NULL PRIMARY KEY,
    model_id        TEXT    REFERENCES voice_models(id) ON DELETE SET NULL,
    model_name      TEXT    NOT NULL,
    -- the voice as shown ('Mira', 'af_heart', 'Mira, Tom') and the ids of the person's own
    -- voices it used, a JSON array
    voice_label     TEXT    NOT NULL,
    voice_ids_json  TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(voice_ids_json)),
    seed            INTEGER NOT NULL,
    -- samples a second; 0 until the first piece has been spoken
    rate            INTEGER NOT NULL CHECK (rate >= 0),
    seconds         REAL    NOT NULL CHECK (seconds >= 0),
    state           TEXT    NOT NULL CHECK (state IN ('working', 'done', 'stopped', 'failed')),
    pieces_done     INTEGER NOT NULL CHECK (pieces_done >= 0),
    pieces_total    INTEGER NOT NULL CHECK (pieces_total >= 0),
    error_json      TEXT    CHECK (error_json IS NULL OR json_valid(error_json)),
    -- what the card notes ("No voice called 'Bob'"), a JSON array
    notes_json      TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(notes_json)),
    -- relative to the Voice folder; NULL while no file is kept
    file            TEXT,
    created_at      TEXT    NOT NULL,
    -- What was spoken, of any length. Last, so that reading the columns before it never
    -- walks a long text.
    text            TEXT    NOT NULL
);
CREATE INDEX voice_clips_created ON voice_clips(created_at DESC, id DESC);
CREATE INDEX voice_clips_model ON voice_clips(model_id);
CREATE INDEX voice_clips_working ON voice_clips(state) WHERE state = 'working';
"#;

/// 0.5.0 C18.2: how long the model thought before it answered, in milliseconds, kept with
/// each message (`messages.thinking_ms`). NULL means nobody timed it: every message written
/// before this step, a message with no thinking, and a person's own messages.
///
/// It only adds a nullable column at the end of `messages`, so every row is kept as it is.
/// SQLite checks the new CHECK against each row, which is quick because every row holds
/// NULL. An older app refuses the upgraded database as too new.
const MESSAGES_THINKING_MS: &str = r#"
ALTER TABLE messages ADD COLUMN thinking_ms INTEGER CHECK (thinking_ms IS NULL OR thinking_ms >= 0);
"#;

/// 0.6.5 (B13.2): pin chats to the top of the sidebar (`chats.pinned_at`).
const CHATS_PINNED_AT: &str = r#"
ALTER TABLE chats ADD COLUMN pinned_at INTEGER;
CREATE INDEX chats_pinned ON chats(pinned_at DESC, id DESC) WHERE pinned_at IS NOT NULL;
"#;

/// 0.6.5 (E2.2): one-way redaction of audit rows when their chat is deleted, plus FTS5
/// secure-delete so removed message text does not linger in the index.
const AUDIT_REDACTION: &str = r#"
ALTER TABLE audit_log ADD COLUMN redacted_at INTEGER;

DROP TRIGGER audit_log_no_rewrite;

-- 1. Live row (not redacted before or after): only result fields may be filled once.
CREATE TRIGGER audit_log_no_rewrite_live BEFORE UPDATE ON audit_log
WHEN OLD.redacted_at IS NULL AND NEW.redacted_at IS NULL
 AND (OLD.result_status IS NOT NULL
   OR NEW.id IS NOT OLD.id
   OR NEW.ts IS NOT OLD.ts
   OR NEW.chat_id IS NOT OLD.chat_id
   OR NEW.server IS NOT OLD.server
   OR NEW.tool IS NOT OLD.tool
   OR NEW.arguments IS NOT OLD.arguments
   OR NEW.preview IS NOT OLD.preview
   OR NEW.risk IS NOT OLD.risk
   OR NEW.decision IS NOT OLD.decision
   OR NEW.decided_by IS NOT OLD.decided_by
   OR NEW.note IS NOT OLD.note
   OR NEW.parent_audit_id IS NOT OLD.parent_audit_id)
BEGIN
    SELECT RAISE(ABORT, 'audit_log is append-only');
END;

-- 2. One-way redaction (OLD.redacted_at IS NULL -> NOT NULL):
--    only arguments, preview, note, result_summary, redacted_at may change, and arguments
--    must be a JSON object with $.redacted = true (1), preview = '', note/result_summary = NULL.
CREATE TRIGGER audit_log_no_rewrite_redact BEFORE UPDATE ON audit_log
WHEN OLD.redacted_at IS NULL AND NEW.redacted_at IS NOT NULL
 AND (NEW.id IS NOT OLD.id
   OR NEW.ts IS NOT OLD.ts
   OR NEW.chat_id IS NOT OLD.chat_id
   OR NEW.server IS NOT OLD.server
   OR NEW.tool IS NOT OLD.tool
   OR NEW.risk IS NOT OLD.risk
   OR NEW.decision IS NOT OLD.decision
   OR NEW.decided_by IS NOT OLD.decided_by
   OR NEW.result_status IS NOT OLD.result_status
   OR NEW.duration_ms IS NOT OLD.duration_ms
   OR NEW.parent_audit_id IS NOT OLD.parent_audit_id
   OR json_type(NEW.arguments) IS NOT 'object'
   OR json_extract(NEW.arguments, '$.redacted') IS NOT 1
   OR NEW.preview IS NOT ''
   OR NEW.note IS NOT NULL
   OR NEW.result_summary IS NOT NULL)
BEGIN
    SELECT RAISE(ABORT, 'audit_log is append-only');
END;

-- 3. Already redacted (OLD.redacted_at IS NOT NULL): cannot un-redact or re-redact;
--    only a late result_status + duration_ms may be filled once, keeping result_summary NULL.
CREATE TRIGGER audit_log_no_rewrite_redacted BEFORE UPDATE ON audit_log
WHEN OLD.redacted_at IS NOT NULL
 AND (NEW.redacted_at IS NOT OLD.redacted_at
   OR OLD.result_status IS NOT NULL
   OR NEW.id IS NOT OLD.id
   OR NEW.ts IS NOT OLD.ts
   OR NEW.chat_id IS NOT OLD.chat_id
   OR NEW.server IS NOT OLD.server
   OR NEW.tool IS NOT OLD.tool
   OR NEW.arguments IS NOT OLD.arguments
   OR NEW.preview IS NOT OLD.preview
   OR NEW.risk IS NOT OLD.risk
   OR NEW.decision IS NOT OLD.decision
   OR NEW.decided_by IS NOT OLD.decided_by
   OR NEW.note IS NOT OLD.note
   OR NEW.result_summary IS NOT NULL
   OR NEW.parent_audit_id IS NOT OLD.parent_audit_id)
BEGIN
    SELECT RAISE(ABORT, 'audit_log is append-only');
END;

INSERT INTO messages_fts(messages_fts, rank) VALUES('secure-delete', 1);
"#;

/// 0.6.5 (C1.3): Ask my folder local library tables, FTS5 index, and library source columns.
const LIBRARY: &str = r#"
CREATE TABLE libraries (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT    NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    model_id    TEXT,
    dims        INTEGER CHECK (dims IS NULL OR dims BETWEEN 32 AND 4096),
    created_at  INTEGER NOT NULL
);
INSERT INTO libraries (id, name, created_at)
    VALUES (1, 'Your library', CAST(strftime('%s', 'now') AS INTEGER) * 1000);

CREATE TABLE library_folders (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    library_id  INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
    path        TEXT    NOT NULL,
    added_at    INTEGER NOT NULL,
    scanned_at  INTEGER,
    UNIQUE (library_id, path)
);

CREATE TABLE library_docs (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    folder_id   INTEGER NOT NULL REFERENCES library_folders(id) ON DELETE CASCADE,
    rel_path    TEXT    NOT NULL,
    kind        TEXT    NOT NULL CHECK (kind IN ('pdf', 'docx', 'md', 'txt')),
    size_bytes  INTEGER NOT NULL CHECK (size_bytes >= 0),
    mtime_ms    INTEGER NOT NULL,
    state       TEXT    NOT NULL CHECK (state IN ('pending', 'ready', 'skipped', 'failed')),
    reason      TEXT    CHECK (reason IS NULL OR reason IN ('scanned', 'too_big', 'locked', 'unreadable', 'full', 'online_only')),
    tries       INTEGER NOT NULL DEFAULT 0 CHECK (tries >= 0),
    indexed_at  INTEGER,
    UNIQUE (folder_id, rel_path)
);
CREATE INDEX library_docs_pending ON library_docs(id) WHERE state = 'pending';

CREATE TABLE library_chunks (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_id      INTEGER NOT NULL REFERENCES library_docs(id) ON DELETE CASCADE,
    ordinal     INTEGER NOT NULL CHECK (ordinal >= 0),
    page        INTEGER CHECK (page IS NULL OR page >= 1),
    text        TEXT    NOT NULL,
    vector      BLOB    NOT NULL,
    UNIQUE (doc_id, ordinal)
);

CREATE VIRTUAL TABLE library_chunks_fts USING fts5(
    text, content = 'library_chunks', content_rowid = 'id',
    tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER library_chunks_fts_insert AFTER INSERT ON library_chunks BEGIN
    INSERT INTO library_chunks_fts(rowid, text) VALUES (NEW.id, NEW.text);
END;
CREATE TRIGGER library_chunks_fts_delete AFTER DELETE ON library_chunks BEGIN
    INSERT INTO library_chunks_fts(library_chunks_fts, rowid, text)
        VALUES ('delete', OLD.id, OLD.text);
END;
CREATE TRIGGER library_chunks_fts_update AFTER UPDATE OF text ON library_chunks BEGIN
    INSERT INTO library_chunks_fts(library_chunks_fts, rowid, text)
        VALUES ('delete', OLD.id, OLD.text);
    INSERT INTO library_chunks_fts(rowid, text) VALUES (NEW.id, NEW.text);
END;

ALTER TABLE sources ADD COLUMN kind TEXT NOT NULL DEFAULT 'web' CHECK (kind IN ('web', 'library'));
ALTER TABLE sources ADD COLUMN chunk_id INTEGER;
ALTER TABLE sources ADD COLUMN page INTEGER CHECK (page IS NULL OR page >= 1);
"#;

/// 0.6.5 (C3.2a): Projects and project-scoped chats, pinned instructions, and approved folders.
const PROJECTS: &str = r#"
CREATE TABLE projects (
    id                INTEGER PRIMARY KEY AUTOINCREMENT,
    name              TEXT    NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    folder            TEXT,
    default_model_ref TEXT,
    tool_prefs        TEXT    NOT NULL DEFAULT '{}' CHECK (json_valid(tool_prefs)),
    position          INTEGER NOT NULL DEFAULT 0,
    folded            INTEGER NOT NULL DEFAULT 0 CHECK (folded IN (0, 1)),
    created_at        INTEGER NOT NULL,
    updated_at        INTEGER NOT NULL
);

ALTER TABLE chats ADD COLUMN project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL;
CREATE INDEX chats_project ON chats(project_id, updated_at DESC, id DESC);

ALTER TABLE pinned_instructions ADD COLUMN project_id INTEGER REFERENCES projects(id) ON DELETE CASCADE;
CREATE INDEX pinned_instructions_project ON pinned_instructions(project_id, position, id);

ALTER TABLE approved_folders ADD COLUMN project_id INTEGER REFERENCES projects(id) ON DELETE CASCADE;
DROP INDEX approved_folders_unique;
CREATE UNIQUE INDEX approved_folders_unique
    ON approved_folders(path, ifnull(chat_id, 0), ifnull(project_id, 0));
CREATE INDEX approved_folders_project ON approved_folders(project_id);

CREATE TRIGGER pinned_instructions_one_scope_insert
BEFORE INSERT ON pinned_instructions
WHEN NEW.chat_id IS NOT NULL AND NEW.project_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'pin cannot belong to both a chat and a project');
END;

CREATE TRIGGER pinned_instructions_one_scope_update
BEFORE UPDATE ON pinned_instructions
WHEN NEW.chat_id IS NOT NULL AND NEW.project_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'pin cannot belong to both a chat and a project');
END;

CREATE TRIGGER approved_folders_one_scope_insert
BEFORE INSERT ON approved_folders
WHEN NEW.chat_id IS NOT NULL AND NEW.project_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'approved folder cannot belong to both a chat and a project');
END;

CREATE TRIGGER approved_folders_one_scope_update
BEFORE UPDATE ON approved_folders
WHEN NEW.chat_id IS NOT NULL AND NEW.project_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'approved folder cannot belong to both a chat and a project');
END;
"#;

/// 0.6.5 (C3.9): optional per-project library link.
const PROJECTS_LIBRARY: &str = r#"
ALTER TABLE projects ADD COLUMN library_id INTEGER REFERENCES libraries(id) ON DELETE SET NULL;
"#;

/// 0.7.0 (E2.6): one-row erase ticket allowing explicit retention pruning or user-confirmed
/// audit history erasure while keeping ordinary deletes strictly blocked.
const AUDIT_ERASE_TICKET: &str = r#"
CREATE TABLE audit_erase_ticket (
    id             INTEGER PRIMARY KEY CHECK (id = 1),
    allowed_before INTEGER
);

DROP TRIGGER audit_log_no_delete;
CREATE TRIGGER audit_log_no_delete BEFORE DELETE ON audit_log
WHEN NOT EXISTS (
    SELECT 1 FROM audit_erase_ticket
    WHERE id = 1 AND (allowed_before IS NULL OR OLD.ts < allowed_before)
)
BEGIN
    SELECT RAISE(ABORT, 'audit_log is append-only');
END;
"#;

/// 0.7.0 (C14): repeating scheduled prompts and their run history.
const SCHEDULES: &str = r#"
CREATE TABLE schedules (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    name            TEXT    NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    source_chat_id  INTEGER REFERENCES chats(id) ON DELETE SET NULL,
    prompt          TEXT    NOT NULL CHECK (length(prompt) BETWEEN 1 AND 20000),
    model_ref       TEXT    NOT NULL,
    tool_prefs      TEXT    NOT NULL DEFAULT '{}' CHECK (json_valid(tool_prefs)),
    working_folder  TEXT,
    system_prompt   TEXT,
    rule            TEXT    NOT NULL CHECK (json_valid(rule)),
    paused          INTEGER NOT NULL DEFAULT 0 CHECK (paused IN (0, 1)),
    last_run_at     TEXT,
    created_at      INTEGER NOT NULL
);
CREATE TABLE schedule_runs (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    schedule_id     INTEGER NOT NULL REFERENCES schedules(id) ON DELETE CASCADE,
    kind            TEXT    NOT NULL DEFAULT 'scheduled' CHECK (kind IN ('scheduled', 'manual')),
    due_at          TEXT    NOT NULL,
    chat_id         INTEGER REFERENCES chats(id) ON DELETE SET NULL,
    state           TEXT    NOT NULL CHECK (state IN ('started', 'done', 'missed', 'skipped')),
    reason          TEXT,
    unloaded_other  INTEGER NOT NULL DEFAULT 0 CHECK (unloaded_other IN (0, 1)),
    created_at      INTEGER NOT NULL
);
CREATE UNIQUE INDEX schedule_runs_once ON schedule_runs(schedule_id, due_at) WHERE kind = 'scheduled';
CREATE INDEX schedule_runs_by_schedule ON schedule_runs(schedule_id, id DESC);
"#;

/// 0.7.0 (C9.4): installed ESRGAN picture upscaler weights for Studio's Make bigger action.
const GEN_UPSCALERS: &str = r#"
CREATE TABLE gen_upscalers (
    id          TEXT    PRIMARY KEY,
    name        TEXT    NOT NULL,
    file        TEXT    NOT NULL,
    scale       INTEGER NOT NULL CHECK (scale IN (2, 4)),
    repo        TEXT,
    revision    TEXT,
    path        TEXT,
    size_bytes  INTEGER NOT NULL CHECK (size_bytes >= 0),
    sha256      TEXT    NOT NULL,
    source      TEXT    NOT NULL CHECK (source IN ('search', 'import')),
    added_at    INTEGER NOT NULL
);
"#;

/// 0.7.0 (C21.3): long documents read aloud (audiobooks), chapters, and resumable parts.
const VOICE_BOOKS: &str = r#"
CREATE TABLE voice_books (
    id                  TEXT    NOT NULL PRIMARY KEY,
    title               TEXT    NOT NULL,
    source_name         TEXT    NOT NULL,
    model_id            TEXT    REFERENCES voice_models(id) ON DELETE SET NULL,
    model_name          TEXT    NOT NULL,
    voice_label         TEXT    NOT NULL,
    voice_ids_json      TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(voice_ids_json)),
    pronunciations_json TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(pronunciations_json)),
    state               TEXT    NOT NULL CHECK (state IN ('draft', 'working', 'paused', 'done', 'stopped', 'failed')),
    rate                INTEGER NOT NULL DEFAULT 0 CHECK (rate >= 0),
    error_json          TEXT    CHECK (error_json IS NULL OR json_valid(error_json)),
    created_at          TEXT    NOT NULL,
    updated_at          TEXT    NOT NULL
);
CREATE INDEX voice_books_created ON voice_books(created_at DESC, id DESC);

CREATE TABLE voice_book_chapters (
    id          TEXT    NOT NULL PRIMARY KEY,
    book_id     TEXT    NOT NULL REFERENCES voice_books(id) ON DELETE CASCADE,
    idx         INTEGER NOT NULL CHECK (idx >= 0),
    title       TEXT    NOT NULL,
    text        TEXT    NOT NULL,
    skipped     INTEGER NOT NULL DEFAULT 0 CHECK (skipped IN (0, 1)),
    state       TEXT    NOT NULL CHECK (state IN ('pending', 'working', 'done', 'failed')),
    file        TEXT,
    seconds     REAL    NOT NULL DEFAULT 0 CHECK (seconds >= 0),
    UNIQUE (book_id, idx)
);
CREATE INDEX voice_book_chapters_book ON voice_book_chapters(book_id, idx);

CREATE TABLE voice_book_parts (
    id          TEXT    NOT NULL PRIMARY KEY,
    chapter_id  TEXT    NOT NULL REFERENCES voice_book_chapters(id) ON DELETE CASCADE,
    idx         INTEGER NOT NULL CHECK (idx >= 0),
    text        TEXT    NOT NULL,
    state       TEXT    NOT NULL CHECK (state IN ('pending', 'done', 'failed')),
    file        TEXT,
    seconds     REAL    NOT NULL DEFAULT 0 CHECK (seconds >= 0),
    UNIQUE (chapter_id, idx)
);
CREATE INDEX voice_book_parts_chapter ON voice_book_parts(chapter_id, idx);
"#;

/// 0.8.0: Studio Remix projects, ingredients bin, and SceneBuilder clip timeline.
const STUDIO_REMIX: &str = r#"
CREATE TABLE remix_projects (
    id           TEXT    NOT NULL PRIMARY KEY,
    name         TEXT    NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    visual_bible TEXT    NOT NULL DEFAULT '',
    aspect_ratio TEXT    NOT NULL DEFAULT '16:9' CHECK (aspect_ratio IN ('16:9', '9:16', '1:1', '4:3', '21:9')),
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
);
CREATE INDEX remix_projects_updated ON remix_projects(updated_at DESC, id DESC);

CREATE TABLE remix_ingredients (
    id          TEXT    NOT NULL PRIMARY KEY,
    project_id  TEXT    NOT NULL REFERENCES remix_projects(id) ON DELETE CASCADE,
    kind        TEXT    NOT NULL CHECK (kind IN ('image', 'video', 'audio')),
    role        TEXT    NOT NULL CHECK (role IN ('character', 'location', 'prop', 'style', 'motion', 'audio')),
    name        TEXT    NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    ref_sha256  TEXT    NOT NULL,
    mime        TEXT    NOT NULL,
    output_id   TEXT,
    created_at  INTEGER NOT NULL
);
CREATE INDEX remix_ingredients_project ON remix_ingredients(project_id, created_at ASC, id ASC);

CREATE TABLE remix_clips (
    id            TEXT    NOT NULL PRIMARY KEY,
    project_id    TEXT    NOT NULL REFERENCES remix_projects(id) ON DELETE CASCADE,
    position      INTEGER NOT NULL CHECK (position >= 0),
    run_id        TEXT,
    output_id     TEXT    NOT NULL,
    label         TEXT    NOT NULL DEFAULT '',
    trim_start_ms INTEGER NOT NULL DEFAULT 0 CHECK (trim_start_ms >= 0),
    trim_end_ms   INTEGER CHECK (trim_end_ms IS NULL OR trim_end_ms >= 0),
    muted         INTEGER NOT NULL DEFAULT 0 CHECK (muted IN (0, 1)),
    notes         TEXT    NOT NULL DEFAULT '',
    created_at    INTEGER NOT NULL
);
CREATE INDEX remix_clips_project ON remix_clips(project_id, position ASC, id ASC);
"#;

/// One schema step: the SQL that takes `user_version` from its index to index + 1.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub sql: &'static str,
}

/// The migration list, applied in order.
#[derive(Debug, Clone, Copy)]
pub struct Migrations(&'static [Migration]);

/// All schema migrations.
pub const MIGRATIONS: Migrations = Migrations(&[
    Migration { sql: V1 },
    Migration { sql: V2 },
    Migration { sql: V3 },
    Migration { sql: V4 },
    Migration { sql: V5 },
    Migration {
        sql: MESSAGES_THINKING_MS,
    },
    Migration {
        sql: CHATS_PINNED_AT,
    },
    Migration {
        sql: AUDIT_REDACTION,
    },
    Migration { sql: LIBRARY },
    Migration { sql: PROJECTS },
    Migration {
        sql: PROJECTS_LIBRARY,
    },
    Migration {
        sql: AUDIT_ERASE_TICKET,
    },
    Migration { sql: SCHEDULES },
    Migration { sql: GEN_UPSCALERS },
    Migration { sql: VOICE_BOOKS },
    Migration { sql: STUDIO_REMIX },
]);

/// Why bringing the schema up to date failed.
#[derive(Debug, thiserror::Error)]
pub enum MigrationError {
    /// A newer version of the app wrote the database: its `user_version` is past every step
    /// this app knows. Nothing was changed.
    #[error(
        "the database was written by a newer version of the app (schema {found}, this app knows {known})"
    )]
    TooNew {
        /// The database's `user_version`.
        found: i64,
        /// The newest version this app knows (the number of steps in [`MIGRATIONS`]).
        known: i64,
    },
    /// A step's SQL failed. That step was rolled back; the steps before it stay applied.
    #[error("schema step {step} failed: {source}")]
    Step {
        /// The version the step would have set.
        step: usize,
        /// What SQLite reported.
        source: rusqlite::Error,
    },
    /// A step left rows whose foreign keys point nowhere, so it was rolled back.
    #[error("schema step {step} left broken foreign keys")]
    ForeignKeys {
        /// The version the step would have set.
        step: usize,
    },
    /// Any other SQLite error on the way (reading the version, a step's transaction).
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
}

impl Migrations {
    /// Number of migrations (the latest `user_version`).
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there are no migrations.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The first `n` migrations: what an older app knew. Used to rebuild backups at their
    /// original schema version before upgrading, and in migration tests.
    pub fn first(self, n: usize) -> Migrations {
        Migrations(&self.0[..n.min(self.0.len())])
    }

    /// Applies every migration newer than the database's `user_version`, each in its own
    /// transaction, checking foreign keys before it commits.
    pub fn to_latest(self, conn: &mut Connection) -> Result<(), MigrationError> {
        let known = i64::try_from(self.0.len()).unwrap_or(i64::MAX);
        let current: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if current > known {
            return Err(MigrationError::TooNew {
                found: current,
                known,
            });
        }
        for (step, m) in self
            .0
            .iter()
            .enumerate()
            .skip(usize::try_from(current).unwrap_or(0))
        {
            let tx = conn.transaction()?;
            tx.execute_batch(m.sql)
                .map_err(|source| MigrationError::Step {
                    step: step + 1,
                    source,
                })?;
            let broken: i64 =
                tx.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                    r.get(0)
                })?;
            if broken > 0 {
                return Err(MigrationError::ForeignKeys { step: step + 1 });
            }
            tx.pragma_update(
                None,
                "user_version",
                i64::try_from(step + 1).unwrap_or(i64::MAX),
            )?;
            tx.commit()?;
            tracing::info!(version = step + 1, "database schema updated");
        }
        Ok(())
    }

    /// Applies every migration to a fresh in-memory database (a test helper).
    pub fn validate(self) -> Result<(), MigrationError> {
        let mut conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        self.to_latest(&mut conn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_validate() {
        MIGRATIONS.validate().expect("migrations are valid");
    }

    #[test]
    fn migrations_set_user_version() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        MIGRATIONS.to_latest(&mut conn).expect("migrate");
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .expect("user_version");
        assert_eq!(version, i64::try_from(MIGRATIONS.len()).expect("len"));
        // Running again is a no-op.
        MIGRATIONS.to_latest(&mut conn).expect("migrate again");
    }

    #[test]
    fn newer_database_is_refused() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "user_version", 99)
            .expect("pragma");
        assert!(matches!(
            MIGRATIONS.to_latest(&mut conn),
            Err(MigrationError::TooNew { found: 99, .. })
        ));
    }

    #[test]
    fn deleted_ids_are_never_reused() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        MIGRATIONS.to_latest(&mut conn).expect("migrate");
        let insert_chat = |conn: &rusqlite::Connection| -> i64 {
            conn.execute(
                "INSERT INTO chats (title, created_at, updated_at) VALUES ('t', 0, 0)",
                [],
            )
            .expect("insert chat");
            conn.last_insert_rowid()
        };
        let first = insert_chat(&conn);
        conn.execute("DELETE FROM chats WHERE id = ?1", [first])
            .expect("delete");
        let second = insert_chat(&conn);
        assert!(second > first, "chat id {first} was reused");

        conn.execute(
            "INSERT INTO messages (chat_id, role, content, created_at) VALUES (?1, 'user', '[]', 0)",
            [second],
        )
        .expect("insert message");
        let message = conn.last_insert_rowid();
        conn.execute("DELETE FROM messages WHERE id = ?1", [message])
            .expect("delete message");
        conn.execute(
            "INSERT INTO messages (chat_id, role, content, created_at) VALUES (?1, 'user', '[]', 0)",
            [second],
        )
        .expect("insert message again");
        assert!(conn.last_insert_rowid() > message, "message id reused");
    }

    #[test]
    fn replace_cannot_delete_audit_rows() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "recursive_triggers", "ON")
            .expect("pragma");
        MIGRATIONS.to_latest(&mut conn).expect("migrate");
        let row = "(1, 0, NULL, 's', 't', '{}', 'p', 'read', 'denied', 'user')";
        conn.execute(
            &format!(
                "INSERT INTO audit_log (id, ts, chat_id, server, tool, arguments, preview, risk, \
                 decision, decided_by) VALUES {row}"
            ),
            [],
        )
        .expect("append");
        let replaced = conn.execute(
            "INSERT OR REPLACE INTO audit_log (id, ts, chat_id, server, tool, arguments, preview, \
             risk, decision, decided_by) VALUES (1, 0, NULL, 's', 't', '{}', 'p', 'read', \
             'allow_once', 'user')",
            [],
        );
        assert!(replaced.is_err(), "REPLACE rewrote an audit row");
        let decision: String = conn
            .query_row("SELECT decision FROM audit_log WHERE id = 1", [], |r| {
                r.get(0)
            })
            .expect("row kept");
        assert_eq!(decision, "denied");
    }

    /// [allow all] Version 2 rebuilds the audit log so it accepts 'allowed_by_mode'. A
    /// database written by version 1 keeps every row with its id, its result and its
    /// link to a parent row; the log stays append-only; unknown decisions are still
    /// refused.
    #[test]
    fn the_audit_log_of_a_version_1_database_survives_the_rebuild() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("pragma");
        conn.pragma_update(None, "recursive_triggers", "ON")
            .expect("pragma");
        // A database as version 1 left it, with an audit trail.
        Migrations(&[Migration { sql: V1 }])
            .to_latest(&mut conn)
            .expect("version 1");
        let insert = "INSERT INTO audit_log (id, ts, chat_id, server, tool, arguments, preview, \
                      risk, decision, decided_by, note, result_status, result_summary, \
                      duration_ms, parent_audit_id) VALUES ";
        for row in [
            "(1, 100, 7, 'files', 'write_file', '{\"path\":\"a\"}', 'p1', 'normal', 'allow_once', \
             'user', NULL, 'ok', 'Wrote a', 12, NULL)",
            "(2, 200, 7, 'browser', 'browser_click', '{}', 'p2', 'alwaysask', 'denied', 'user', \
             'not this one', 'denied', NULL, NULL, 1)",
            "(5, 300, NULL, 'files', 'read_file', '{}', 'p5', 'normal', 'allowed_by_grant', \
             'policy', NULL, NULL, NULL, NULL, NULL)",
        ] {
            conn.execute(&format!("{insert}{row}"), [])
                .expect("a version 1 row");
        }
        // Version 1 does not know the new decision.
        assert!(
            conn.execute(
                &format!(
                    "{insert}(9, 1, 7, 's', 't', '{{}}', 'p', 'normal', 'allowed_by_mode', \
                     'policy', NULL, NULL, NULL, NULL, NULL)"
                ),
                [],
            )
            .is_err()
        );

        MIGRATIONS.to_latest(&mut conn).expect("version 2");

        // id, ts, chat, decision, preview, result status, parent.
        type Kept = (
            i64,
            i64,
            Option<i64>,
            String,
            String,
            Option<String>,
            Option<i64>,
        );
        let rows: Vec<Kept> = conn
            .prepare(
                "SELECT id, ts, chat_id, decision, preview, result_status, parent_audit_id \
                 FROM audit_log ORDER BY id",
            )
            .expect("prepare")
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("rows");
        assert_eq!(
            rows,
            vec![
                (
                    1,
                    100,
                    Some(7),
                    "allow_once".into(),
                    "p1".into(),
                    Some("ok".into()),
                    None
                ),
                (
                    2,
                    200,
                    Some(7),
                    "denied".into(),
                    "p2".into(),
                    Some("denied".into()),
                    Some(1)
                ),
                (
                    5,
                    300,
                    None,
                    "allowed_by_grant".into(),
                    "p5".into(),
                    None,
                    None
                ),
            ]
        );
        let (note, summary, duration): (Option<String>, Option<String>, Option<i64>) = conn
            .query_row(
                "SELECT (SELECT note FROM audit_log WHERE id = 2), result_summary, duration_ms \
                 FROM audit_log WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .expect("columns");
        assert_eq!(
            (note.as_deref(), summary.as_deref(), duration),
            (Some("not this one"), Some("Wrote a"), Some(12))
        );

        // The new decision is accepted, with the next free id; an unknown one is not.
        conn.execute(
            "INSERT INTO audit_log (ts, chat_id, server, tool, arguments, preview, risk, \
             decision, decided_by, parent_audit_id) VALUES (400, 7, 'files', 'write_file', '{}', \
             'p', 'normal', 'allowed_by_mode', 'policy', 5)",
            [],
        )
        .expect("the new decision");
        assert_eq!(conn.last_insert_rowid(), 6);
        assert!(
            conn.execute(
                "INSERT INTO audit_log (ts, server, tool, arguments, preview, risk, decision, \
                 decided_by) VALUES (0, 's', 't', '{}', 'p', 'normal', 'allowed_anyway', 'x')",
                [],
            )
            .is_err(),
            "an unknown decision was stored"
        );

        // Still append-only: no delete, no rewrite, no replace; a result is filled in once.
        assert!(
            conn.execute("DELETE FROM audit_log WHERE id = 1", [])
                .is_err()
        );
        assert!(
            conn.execute(
                "UPDATE audit_log SET decision = 'allowed_by_mode' WHERE id = 2",
                []
            )
            .is_err()
        );
        assert!(
            conn.execute(
                "INSERT OR REPLACE INTO audit_log (id, ts, server, tool, arguments, preview, risk, \
                 decision, decided_by) VALUES (1, 0, 's', 't', '{}', 'p', 'r', 'denied', 'user')",
                [],
            )
            .is_err()
        );
        conn.execute("UPDATE audit_log SET result_status = 'ok' WHERE id = 5", [])
            .expect("the one permitted update");
        assert!(
            conn.execute(
                "UPDATE audit_log SET result_status = 'error' WHERE id = 5",
                []
            )
            .is_err()
        );

        // The parent link points at the rebuilt table, and is enforced.
        assert!(
            conn.execute(
                "INSERT INTO audit_log (ts, server, tool, arguments, preview, risk, decision, \
                 decided_by, parent_audit_id) VALUES (0, 's', 't', '{}', 'p', 'r', 'denied', \
                 'user', 4242)",
                [],
            )
            .is_err(),
            "a row may not point at a parent that does not exist"
        );
        let broken: i64 = conn
            .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })
            .expect("check");
        assert_eq!(broken, 0);
        // Nothing of the rebuild is left behind, and the indexes and triggers are back
        // (including Step 8's three redaction triggers).
        let names: Vec<String> = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE tbl_name LIKE 'audit_log%' ORDER BY name",
            )
            .expect("prepare")
            .query_map([], |r| r.get(0))
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("names");
        assert_eq!(
            names,
            vec![
                "audit_log",
                "audit_log_chat",
                "audit_log_no_delete",
                "audit_log_no_rewrite_live",
                "audit_log_no_rewrite_redact",
                "audit_log_no_rewrite_redacted",
                "audit_log_parent",
                "audit_log_ts",
            ]
        );
        let sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name = 'audit_log'",
                [],
                |r| r.get(0),
            )
            .expect("sql");
        assert!(!sql.contains("audit_log_v2"), "{sql}");
    }

    fn table_exists(conn: &rusqlite::Connection, name: &str) -> bool {
        conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |r| r.get::<_, i64>(0),
        )
        .expect("sqlite_master")
            == 1
    }

    /// [studio] Version 3 adds Studio's tables to a database version 2 left, and leaves
    /// the rows already there as they were.
    #[test]
    fn version_3_adds_the_studio_tables_to_a_version_2_database() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("pragma");
        Migrations(&[Migration { sql: V1 }, Migration { sql: V2 }])
            .to_latest(&mut conn)
            .expect("version 2");
        let to_v3 = Migrations(&[
            Migration { sql: V1 },
            Migration { sql: V2 },
            Migration { sql: V3 },
        ]);
        conn.execute(
            "INSERT INTO providers (name, kind, base_url, secret_ref, enabled, created_at) \
             VALUES ('OpenRouter', 'openrouter', 'https://openrouter.ai/api/v1', \
             'provider-api-key:1', 1, 5)",
            [],
        )
        .expect("provider");
        conn.execute(
            "INSERT INTO chats (title, model_ref, created_at, updated_at) \
             VALUES ('kept', 'local:a.gguf', 1, 2)",
            [],
        )
        .expect("chat");
        type Rows = (
            (i64, String, String, String, Option<String>, i64, i64),
            (i64, String, Option<String>, i64, i64),
        );
        let rows = |conn: &rusqlite::Connection| -> Rows {
            let provider = conn
                .query_row(
                    "SELECT id, name, kind, base_url, secret_ref, enabled, created_at \
                     FROM providers",
                    [],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                        ))
                    },
                )
                .expect("provider row");
            let chat = conn
                .query_row(
                    "SELECT id, title, model_ref, created_at, updated_at FROM chats",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .expect("chat row");
            (provider, chat)
        };
        let before = rows(&conn);
        assert!(!table_exists(&conn, "creation_runs"));

        to_v3.to_latest(&mut conn).expect("version 3");

        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .expect("user_version");
        assert_eq!(version, 3);
        assert!(table_exists(&conn, "creation_runs"));
        assert!(table_exists(&conn, "creation_outputs"));
        assert_eq!(rows(&conn), before);
    }

    /// [studio] The local addendum's part of version 3: where a run ran, the engine facts,
    /// installed picture and video models, and licence acceptances.
    #[test]
    fn version_3_has_the_local_columns_and_tables() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("pragma");
        MIGRATIONS.to_latest(&mut conn).expect("migrate");

        conn.execute(
            "INSERT INTO creation_runs (id, kind, provider_name, provider_host, model, \
             model_label, prompt, params_json, status, created_at) \
             VALUES ('r', 'image', 'OpenRouter', 'openrouter.ai', 'm', 'M', 'p', '{}', \
             'queued', 0)",
            [],
        )
        .expect("a run without runs_on");
        let runs_on: String = conn
            .query_row(
                "SELECT runs_on FROM creation_runs WHERE id = 'r'",
                [],
                |r| r.get(0),
            )
            .expect("runs_on");
        assert_eq!(runs_on, "cloud");
        assert!(
            conn.execute(
                "UPDATE creation_runs SET runs_on = 'gpu' WHERE id = 'r'",
                []
            )
            .is_err(),
            "runs_on is cloud or local"
        );
        conn.execute(
            "UPDATE creation_runs SET runs_on = 'local', status = 'running', \
             gen_model_id = 'flux2-klein-4b-q4', engine_build = 1106, device = 'vulkan0', \
             elapsed_ms = 228000, upstream = NULL, deleted_at = NULL WHERE id = 'r'",
            [],
        )
        .expect("the local columns and the running status");

        assert!(table_exists(&conn, "gen_models"));
        assert!(table_exists(&conn, "license_acceptances"));
        let gen_model = |kind: &str| {
            conn.execute(
                "INSERT INTO gen_models (id, catalog_id, name, kind, family, parts_json, \
                 size_bytes, source, added_at) \
                 VALUES (?1, 'flux2-klein-4b-q4', 'FLUX.2 klein', ?2, 'flux2-klein-4b', '[]', 0, \
                 'catalog', 0)",
                [format!("id-{kind}"), kind.to_owned()],
            )
        };
        assert!(gen_model("audio").is_err(), "audio is not a kind");
        gen_model("image").expect("a picture model");
        gen_model("image-edit").expect("a picture-editing model");
        gen_model("video").expect("a video model");

        // One row per licence text, whichever model accepted it (and none for searched
        // models, whose catalog id is NULL).
        let accept = |catalog: Option<&str>| {
            conn.execute(
                "INSERT OR IGNORE INTO license_acceptances (sha256, license_id, catalog_id, \
                 accepted_at) VALUES ('ab', 'apache-2.0', ?1, 1)",
                [catalog],
            )
            .expect("accept")
        };
        assert_eq!(accept(None), 1);
        assert_eq!(accept(None), 0, "accepted again: still one row");
        assert_eq!(accept(Some("z-image-turbo")), 0);
        let held: i64 = conn
            .query_row("SELECT count(*) FROM license_acceptances", [], |r| r.get(0))
            .expect("count");
        assert_eq!(held, 1);
    }

    /// A database as 0.1.x left it: versions 1 to 3, opened as the app opens it (foreign
    /// keys and recursive triggers on), with one installed model per `(id, family, source)`
    /// as 0.1.x wrote them: every part with its file on disk (one under a Windows profile
    /// with a non-ASCII name, one shared by every model), a catalog id for a catalog model,
    /// and each its own install time.
    fn at_v3_with_rows(rows: &[(&str, &str, &str)]) -> rusqlite::Connection {
        at_v3_with_rows_in(rusqlite::Connection::open_in_memory().expect("open"), rows)
    }

    /// [`at_v3_with_rows`] in `conn`.
    fn at_v3_with_rows_in(
        mut conn: rusqlite::Connection,
        rows: &[(&str, &str, &str)],
    ) -> rusqlite::Connection {
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("pragma");
        conn.pragma_update(None, "recursive_triggers", "ON")
            .expect("pragma");
        Migrations(&[
            Migration { sql: V1 },
            Migration { sql: V2 },
            Migration { sql: V3 },
        ])
        .to_latest(&mut conn)
        .expect("version 3");
        for (n, (id, family, source)) in (0_i64..).zip(rows) {
            let kind = if family.starts_with("wan") {
                "video"
            } else {
                "image"
            };
            let part = |role: &str, file: String| {
                serde_json::json!({
                    "role": role,
                    "repo": "o/r",
                    "revision": "0123456789abcdef0123456789abcdef01234567",
                    "path": file.rsplit(['/', '\\']).next(),
                    "file": file,
                    "size": 1_000 + n,
                    "sha256": "ab".repeat(32),
                    "license": "apache-2.0",
                })
            };
            let parts = serde_json::json!([
                part(
                    "diffusion",
                    format!("C:\\Users\\Zoë\\harnessUI\\models\\o\\r\\{n}.gguf")
                ),
                part("vae", "/m/o/r/vae.safetensors".into()),
            ]);
            conn.execute(
                "INSERT INTO gen_models (id, catalog_id, name, kind, family, parts_json, \
                 size_bytes, source, added_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                rusqlite::params![
                    id,
                    (*source == "catalog").then_some(*id),
                    format!("Model {n} ü"),
                    kind,
                    family,
                    parts.to_string(),
                    2_000 + 2 * n,
                    source,
                    1_700_000_000_000 + n,
                ],
            )
            .expect("a 0.1.x row");
        }
        conn
    }

    /// Every row `sql` selects, every column as SQLite holds it.
    fn dump(conn: &rusqlite::Connection, sql: &str) -> Vec<Vec<rusqlite::types::Value>> {
        let mut stmt = conn.prepare(sql).expect("prepare");
        let columns = stmt.column_count();
        stmt.query_map([], |r| (0..columns).map(|i| r.get(i)).collect())
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("rows")
    }

    /// The one text column `sql` selects.
    fn column(conn: &rusqlite::Connection, sql: &str) -> Vec<String> {
        conn.prepare(sql)
            .expect("prepare")
            .query_map([], |r| r.get(0))
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("rows")
    }

    /// The schema version of `conn`.
    fn user_version(conn: &rusqlite::Connection) -> i64 {
        conn.pragma_query_value(None, "user_version", |r| r.get(0))
            .expect("user_version")
    }

    /// The version a database has once every step of [`MIGRATIONS`] has run.
    fn latest_version() -> i64 {
        i64::try_from(MIGRATIONS.len()).expect("the number of steps")
    }

    /// Brings `conn` up to the latest schema, the last step of [`MIGRATIONS`].
    fn migrate_to_latest(conn: &mut rusqlite::Connection) {
        MIGRATIONS.to_latest(conn).expect("the latest version");
        assert_eq!(user_version(conn), latest_version());
    }

    /// The five steps 0.3.x and 0.4.x knew. Version 5, Voice's tables, is the last of them.
    fn to_v5() -> Migrations {
        MIGRATIONS.first(5)
    }

    /// [studio 0.2.0] Version 4 rebuilds `gen_models` with a recipe per model: every row
    /// 0.1.x wrote is kept as it was, each of 0.1.x's six families (catalog or searched)
    /// gets its engine recipe, and the LoRA table is added.
    #[test]
    fn v4_maps_each_01x_family_to_its_recipe_and_keeps_every_row() {
        let mut conn = at_v3_with_rows(&[
            ("flux2-klein-4b-q4", "flux2-klein-4b", "catalog"),
            ("z-image-turbo-q4", "z-image-turbo", "catalog"),
            ("wan22-ti2v-5b-fast-q6", "wan2.2-ti2v-5b-fast", "catalog"),
            ("hf:o/r:w.gguf", "wan2.2-ti2v-5b", "search"),
            ("hf:o/r:w1.gguf", "wan2.1-t2v-1.3b", "search"),
            ("hf:o/r:f3.gguf", "flux3-image-klein", "search"),
        ]);
        let before = dump(
            &conn,
            "SELECT id, catalog_id, name, kind, family, parts_json, size_bytes, source, added_at \
             FROM gen_models ORDER BY id",
        );
        migrate_to_latest(&mut conn);
        assert_eq!(
            dump(
                &conn,
                "SELECT id, catalog_id, name, kind, family, parts_json, size_bytes, source, \
                 added_at FROM gen_models ORDER BY id"
            ),
            before
        );
        // Ids sorted (BINARY): flux2-…, hf:…:f3, hf:…:w., hf:…:w1, wan22-…, z-image-….
        assert_eq!(
            column(&conn, "SELECT recipe_id FROM gen_models ORDER BY id"),
            [
                "flux2-klein-4b",
                "flux3-klein",
                "wan22-ti2v-5b",
                "wan21-t2v",
                "wan22-ti2v-5b",
                "z-image-turbo"
            ]
        );
        assert!(table_exists(&conn, "gen_loras"));
    }

    /// [studio 0.2.0] Upgrading keeps the rest of 0.1.x's Studio as it was: the runs that
    /// name an installed model, their files and the accepted licences. Models installed in
    /// the same millisecond keep their place in the list (the rowid breaks the tie). A
    /// family 0.1.x never wrote is kept, with no recipe: it needs Set it up yourself. No
    /// trace of the rebuild is left.
    #[test]
    fn v4_keeps_the_rest_of_01x_studio_and_the_order_of_the_list() {
        let mut conn = at_v3_with_rows(&[
            ("z-image-turbo-q4", "z-image-turbo", "catalog"),
            ("flux2-klein-4b-q4", "flux2-klein-4b", "catalog"),
            ("hf:o/r:later.gguf", "a-later-family", "search"),
        ]);
        conn.execute("UPDATE gen_models SET added_at = 5", [])
            .expect("installed in the same millisecond");
        conn.execute_batch(
            "INSERT INTO creation_runs (id, kind, runs_on, provider_name, provider_host, model, \
             model_label, prompt, params_json, refs_json, status, gen_model_id, engine_build, \
             device, elapsed_ms, created_at, started_at, finished_at) VALUES ('r1', 'image', \
             'local', 'This computer', '', 'flux2-klein-4b-q4', 'FLUX.2 klein', 'a lighthouse', \
             '{\"steps\":4}', '[]', 'done', 'flux2-klein-4b-q4', 1106, 'Vulkan0', 228000, 1, 2, 3);
             INSERT INTO creation_outputs (id, run_id, idx, path, thumb_path, mime, size_bytes, \
             width, height, seed, created_at) VALUES ('o1', 'r1', 0, 'C:\\Users\\Zoë\\out.png', \
             NULL, 'image/png', 1234, 1024, 1024, 42, 3);
             INSERT INTO license_acceptances (sha256, license_id, catalog_id, accepted_at) \
             VALUES ('cd', 'apache-2.0', 'flux2-klein-4b-q4', 1);",
        )
        .expect("0.1.x runs and licences");
        let studio = |conn: &rusqlite::Connection| {
            [
                "SELECT * FROM creation_runs ORDER BY id",
                "SELECT * FROM creation_outputs ORDER BY id",
                "SELECT * FROM license_acceptances ORDER BY sha256",
            ]
            .map(|sql| dump(conn, sql))
        };
        let listed = "SELECT id FROM gen_models ORDER BY added_at DESC, rowid DESC";
        let (runs_before, list_before) = (studio(&conn), column(&conn, listed));
        assert_eq!(list_before.len(), 3);

        migrate_to_latest(&mut conn);

        assert_eq!(studio(&conn), runs_before);
        assert_eq!(column(&conn, listed), list_before);
        let (family, recipe): (String, Option<String>) = conn
            .query_row(
                "SELECT family, recipe_id FROM gen_models WHERE id = 'hf:o/r:later.gguf'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .expect("the unknown family's row");
        assert_eq!((family.as_str(), recipe), ("a-later-family", None));
        assert!(!table_exists(&conn, "gen_models_v4"));
        let sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name = 'gen_models'",
                [],
                |r| r.get(0),
            )
            .expect("sql");
        assert!(!sql.contains("gen_models_v4"), "{sql}");
        assert!(sql.contains("'import'"), "{sql}");
    }

    /// [studio 0.2.0] A 0.1.x database file, opened as the app opens it, is upgraded once
    /// and its models read back with their recipes.
    #[tokio::test]
    async fn an_01x_database_file_opens_with_its_models_and_their_recipes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.sqlite3");
        drop(at_v3_with_rows_in(
            rusqlite::Connection::open(&path).expect("open"),
            &[
                ("flux2-klein-4b-q4", "flux2-klein-4b", "catalog"),
                ("hf:o/r:w.gguf", "wan2.2-ti2v-5b", "search"),
            ],
        ));
        let store = crate::Store::open(&path).await.expect("upgraded");
        let models = store.list_gen_models().await.expect("list");
        let read: Vec<_> = models
            .iter()
            .map(|m| (m.id.as_str(), m.recipe_id.as_deref(), m.source))
            .collect();
        assert_eq!(
            read,
            [
                (
                    "hf:o/r:w.gguf",
                    Some("wan22-ti2v-5b"),
                    crate::GenSource::Search
                ),
                (
                    "flux2-klein-4b-q4",
                    Some("flux2-klein-4b"),
                    crate::GenSource::Catalog
                ),
            ],
            "newest first"
        );
        assert_eq!(
            models[1].parts[0]["file"],
            "C:\\Users\\Zoë\\harnessUI\\models\\o\\r\\0.gguf"
        );
        drop(store);
        // Opened again, nothing more to do.
        let store = crate::Store::open(&path).await.expect("reopened");
        assert_eq!(store.list_gen_models().await.expect("list"), models);
    }

    /// A database one step past the newest this app knows is refused as too new, with both
    /// versions, and nothing in it is changed.
    #[test]
    fn a_database_newer_than_the_app_is_refused() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        let newer = latest_version() + 1;
        conn.pragma_update(None, "user_version", newer)
            .expect("pragma");
        assert!(matches!(
            MIGRATIONS.to_latest(&mut conn),
            Err(MigrationError::TooNew { found, known })
                if found == newer && known == latest_version()
        ));
        assert_eq!(user_version(&conn), newer);
        assert_eq!(
            whole_schema(&conn),
            Vec::<Vec<rusqlite::types::Value>>::new()
        );
    }

    /// The four steps 0.2.x knew.
    const TO_V4: Migrations = Migrations(&[
        Migration { sql: V1 },
        Migration { sql: V2 },
        Migration { sql: V3 },
        Migration { sql: V4 },
    ]);

    /// A row in each of chat's tables and in Studio's runs, their files and the accepted
    /// licences, as any version from 3 on holds them (`at_v3_with_rows` adds the installed
    /// picture and video models).
    fn add_rows_of_every_earlier_table(conn: &rusqlite::Connection) {
        conn.execute_batch(
            "INSERT INTO chats (title, model_ref, created_at, updated_at) \
             VALUES ('kept ü', 'local:a.gguf', 1, 2);
             INSERT INTO messages (chat_id, role, content, search_text, created_at) \
             VALUES (1, 'user', '[]', 'a lighthouse at dusk', 3);
             INSERT INTO tool_calls (message_id, call_id, server, tool, arguments, status, \
             started_at) VALUES (1, 'c1', 'builtin', 'read_file', '{}', 'ok', 4);
             INSERT INTO summaries (chat_id, last_message_id, text, created_at) \
             VALUES (1, 1, 'so far', 5);
             INSERT INTO attachments (chat_id, sha256, mime, file_name, size_bytes, bytes_path, \
             created_at) VALUES (1, 'ab', 'text/plain', 'a.txt', 3, '/d/a', 6);
             INSERT INTO audit_log (ts, chat_id, server, tool, arguments, preview, risk, \
             decision, decided_by) VALUES (7, 1, 's', 't', '{}', 'p', 'read', \
             'allowed_by_mode', 'user');
             INSERT INTO models (path, repo, file_name, size_bytes, gguf_summary, added_at, \
             source) VALUES ('/m/o/r/a.gguf', 'o/r', 'a.gguf', 10, '{}', 8, 'download');
             INSERT INTO downloads (group_id, repo, file, url, dest_path, size_bytes, sha256, \
             status, created_at, updated_at) VALUES ('g', 'o/r', 'a.gguf', \
             'https://huggingface.co/o/r/resolve/main/a.gguf', '/m/o/r/a.gguf', 10, 'ab', \
             'completed', 9, 9);
             INSERT INTO providers (name, kind, base_url, secret_ref, enabled, created_at) \
             VALUES ('OpenRouter', 'openrouter', 'https://openrouter.ai/api/v1', \
             'provider-api-key:1', 1, 5);
             INSERT INTO mcp_servers (name, config, enabled, created_at) \
             VALUES ('srv', '{}', 1, 10);
             INSERT INTO mcp_tool_prefs (server_id, tool_name, enabled) VALUES (1, 'tool', 1);
             INSERT INTO skills (name, dir, enabled, imported_at) VALUES ('skill', '/s', 1, 11);
             INSERT INTO approved_folders (path, chat_id, created_at) VALUES ('/w', NULL, 12);
             INSERT INTO settings (key, value, updated_at) \
             VALUES ('studioPrefs', '{\"prefsVersion\":1}', 13);
             INSERT INTO artifacts (chat_id, title, kind, created_at, updated_at) \
             VALUES (1, 'Doc', 'markdown', 14, 14);
             INSERT INTO artifact_versions (artifact_id, version, content, author, created_at) \
             VALUES (1, 1, '# hi', 'model', 14);
             INSERT INTO sources (chat_id, n, url, title, site, created_at) \
             VALUES (1, 1, 'https://example.com/', 'Example', 'example.com', 15);
             INSERT INTO tasks (chat_id, state, status, updated_at) \
             VALUES (1, '{}', 'active', 16);
             INSERT INTO pinned_instructions (chat_id, text, position, created_at) \
             VALUES (NULL, 'Use metric units.', 0, 17);
             INSERT INTO tool_outputs (chat_id, call_id, tool, content, bytes, lines, \
             created_at) VALUES (1, 'c1', 'read_file', 'text', 4, 1, 18);
             INSERT INTO creation_runs (id, kind, runs_on, provider_name, provider_host, model, \
             model_label, prompt, params_json, refs_json, status, gen_model_id, engine_build, \
             device, elapsed_ms, created_at, started_at, finished_at) VALUES ('r1', 'image', \
             'local', 'This computer', '', 'flux2-klein-4b-q4', 'FLUX.2 klein', 'a lighthouse', \
             '{\"steps\":4}', '[]', 'done', 'flux2-klein-4b-q4', 1106, 'Vulkan0', 228000, 1, 2, 3);
             INSERT INTO creation_outputs (id, run_id, idx, path, thumb_path, mime, size_bytes, \
             width, height, seed, created_at) VALUES ('o1', 'r1', 0, 'C:\\Users\\Zoë\\out.png', \
             NULL, 'image/png', 1234, 1024, 1024, 42, 3);
             INSERT INTO license_acceptances (sha256, license_id, catalog_id, accepted_at) \
             VALUES ('cd', 'apache-2.0', 'flux2-klein-4b-q4', 1);",
        )
        .expect("rows of the earlier versions");
    }

    /// A database as 0.2.x left it: version 4, opened as the app opens it, with a row in
    /// every table (two installed models and a LoRA among them).
    fn at_v4_with_rows() -> rusqlite::Connection {
        at_v4_with_rows_in(rusqlite::Connection::open_in_memory().expect("open"))
    }

    /// [`at_v4_with_rows`] in `conn`.
    fn at_v4_with_rows_in(conn: rusqlite::Connection) -> rusqlite::Connection {
        let mut conn = at_v3_with_rows_in(
            conn,
            &[
                ("flux2-klein-4b-q4", "flux2-klein-4b", "catalog"),
                ("hf:o/r:w.gguf", "wan2.2-ti2v-5b", "search"),
            ],
        );
        add_rows_of_every_earlier_table(&conn);
        TO_V4.to_latest(&mut conn).expect("version 4");
        conn.execute(
            "INSERT INTO gen_loras (id, name, file, rel_name, size_bytes, sha256, format, \
             source, added_at) VALUES ('local:ab', 'pixel art ü', \
             '/m/@loras/local/pixel art ü.safetensors', 'local/pixel art ü', 1000, 'ab', \
             'kohya', 'import', 19)",
            [],
        )
        .expect("a 0.2.x LoRA");
        conn
    }

    /// Every table of `conn` (the search index's own tables and SQLite's id counters
    /// included) with every row it holds, each row as text, sorted.
    fn every_table(conn: &rusqlite::Connection) -> std::collections::BTreeMap<String, Vec<String>> {
        column(
            conn,
            "SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name",
        )
        .into_iter()
        .map(|table| {
            let mut rows: Vec<String> = dump(conn, &format!("SELECT * FROM \"{table}\""))
                .iter()
                .map(|row| format!("{row:?}"))
                .collect();
            rows.sort();
            (table, rows)
        })
        .collect()
    }

    /// Every table, index, trigger and view of `conn`, as SQLite describes them.
    fn whole_schema(conn: &rusqlite::Connection) -> Vec<Vec<rusqlite::types::Value>> {
        dump(
            conn,
            "SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name",
        )
    }

    const VOICE_TABLES: [&str; 3] = ["voice_clips", "voice_models", "voices"];

    /// [voice 0.3.0] Version 5 adds Voice's three tables to a database 0.2.x left, in one
    /// step, and keeps every row of every other table as it was. The steps after it then
    /// take the database on to the latest version.
    #[test]
    fn v5_adds_the_voice_tables_to_a_version_4_database() {
        let mut conn = at_v4_with_rows();
        let before = every_table(&conn);
        for (table, rows) in &before {
            assert!(
                !rows.is_empty(),
                "{table} has no row for the upgrade to keep"
            );
            assert!(
                !VOICE_TABLES.contains(&table.as_str()),
                "{table} at version 4"
            );
        }
        assert_eq!(user_version(&conn), 4);
        let to_v5 = to_v5();
        assert_eq!(to_v5.len(), 5, "one step from version 4");

        to_v5.to_latest(&mut conn).expect("version 5");
        assert_eq!(user_version(&conn), 5);

        let mut after = every_table(&conn);
        for table in VOICE_TABLES {
            assert_eq!(
                after.remove(table),
                Some(Vec::new()),
                "{table} is new and empty"
            );
        }
        assert_eq!(after, before, "every other table is as it was");
        // Opened again, nothing more to do.
        to_v5.to_latest(&mut conn).expect("already at version 5");
        assert_eq!(user_version(&conn), 5);
        assert_eq!(every_table(&conn).len(), before.len() + VOICE_TABLES.len());

        migrate_to_latest(&mut conn);
    }

    /// [voice 0.3.0] A database 0.1.x left takes version 4 first (each installed model gets
    /// its recipe, the LoRA table is added) and then version 5, and ends exactly where a
    /// database upgraded one release at a time ends, at version 5 and at the latest version.
    #[test]
    fn a_version_3_database_upgrades_through_v4_then_v5() {
        let rows = [
            ("flux2-klein-4b-q4", "flux2-klein-4b", "catalog"),
            ("hf:o/r:w.gguf", "wan2.2-ti2v-5b", "search"),
        ];
        let mut conn = at_v3_with_rows(&rows);
        add_rows_of_every_earlier_table(&conn);
        let mut before = every_table(&conn);
        let models_before = dump(
            &conn,
            "SELECT id, catalog_id, name, kind, family, parts_json, size_bytes, source, added_at \
             FROM gen_models ORDER BY id",
        );
        assert!(!table_exists(&conn, "gen_loras"));

        to_v5().to_latest(&mut conn).expect("version 5");
        assert_eq!(user_version(&conn), 5);

        // Version 4's work: the same models, each with its recipe, and the LoRA table.
        assert_eq!(
            dump(
                &conn,
                "SELECT id, catalog_id, name, kind, family, parts_json, size_bytes, source, \
                 added_at FROM gen_models ORDER BY id"
            ),
            models_before
        );
        assert_eq!(
            column(&conn, "SELECT recipe_id FROM gen_models ORDER BY id"),
            ["flux2-klein-4b", "wan22-ti2v-5b"]
        );
        // Version 5's work: the Voice tables. Every other table is as it was.
        let mut after = every_table(&conn);
        for table in VOICE_TABLES.into_iter().chain(["gen_loras"]) {
            assert_eq!(
                after.remove(table),
                Some(Vec::new()),
                "{table} is new and empty"
            );
        }
        assert!(before.remove("gen_models").is_some() && after.remove("gen_models").is_some());
        assert_eq!(after, before, "every other table is as it was");

        // The same database upgraded by 0.2.x first, then by 0.3.x.
        let mut stepwise = at_v3_with_rows(&rows);
        add_rows_of_every_earlier_table(&stepwise);
        TO_V4.to_latest(&mut stepwise).expect("version 4");
        to_v5().to_latest(&mut stepwise).expect("version 5");
        assert_eq!(every_table(&conn), every_table(&stepwise));
        assert_eq!(whole_schema(&conn), whole_schema(&stepwise));

        // Both on to the latest version, where they still end alike. Migration v9 seeds the
        // default library's `created_at` with `strftime('%s', 'now')`, which can tick by a second
        // between the two upgrades, so verify the seeded row separately and compare every other
        // table verbatim.
        migrate_to_latest(&mut conn);
        migrate_to_latest(&mut stepwise);
        let mut conn_tables = every_table(&conn);
        let mut stepwise_tables = every_table(&stepwise);
        assert_eq!(
            dump(&conn, "SELECT id, name, model_id, dims FROM libraries"),
            dump(&stepwise, "SELECT id, name, model_id, dims FROM libraries"),
        );
        let conn_lib_ts: i64 = conn
            .query_row("SELECT created_at FROM libraries WHERE id = 1", [], |r| {
                r.get(0)
            })
            .expect("conn library created_at");
        let step_lib_ts: i64 = stepwise
            .query_row("SELECT created_at FROM libraries WHERE id = 1", [], |r| {
                r.get(0)
            })
            .expect("stepwise library created_at");
        assert!(conn_lib_ts > 0 && step_lib_ts > 0);
        conn_tables.remove("libraries");
        stepwise_tables.remove("libraries");
        assert_eq!(conn_tables, stepwise_tables);
        assert_eq!(whole_schema(&conn), whole_schema(&stepwise));
    }

    /// [voice 0.3.0] A 0.2.x database file, opened as the app opens it, is upgraded once:
    /// what it held reads back, Voice starts empty and takes its first model, voice and
    /// clip, and they are there when the file is opened again.
    #[tokio::test]
    async fn an_02x_database_file_opens_with_what_it_held_and_voice_empty() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.sqlite3");
        drop(at_v4_with_rows_in(
            rusqlite::Connection::open(&path).expect("open"),
        ));
        let store = crate::Store::open(&path).await.expect("upgraded");
        assert_eq!(store.list_gen_models().await.expect("models").len(), 2);
        assert_eq!(store.list_gen_loras().await.expect("loras").len(), 1);
        assert!(store.voice_models().await.expect("voice models").is_empty());
        assert!(store.voice_model_files().await.expect("files").is_empty());
        assert!(store.voices().await.expect("voices").is_empty());
        assert!(store.voice_clips(None, 0).await.expect("clips").is_empty());
        assert!(
            store
                .working_voice_clips()
                .await
                .expect("working")
                .is_empty()
        );

        let now = "2026-11-30T09:15:02.123Z";
        let file = |path: &str, size: u64| crate::VoiceFile {
            path: path.into(),
            size,
            sha256: "ab".repeat(32),
            local: false,
        };
        let model = crate::VoiceModelRow {
            id: "catalog:kokoro-82m".into(),
            catalog_id: Some("kokoro-82m".into()),
            name: "Kokoro 82M".into(),
            family: "kokoro".into(),
            clones: false,
            tried: true,
            voices: None,
            default_voice: None,
            languages: vec!["en".into()],
            size_bytes: 30,
            source: crate::VoiceSource::Catalog,
            repo: Some("o/r".into()),
            revision: Some("0123456789abcdef0123456789abcdef01234567".into()),
            backbone: file("o/r/kokoro.gguf", 10),
            mmproj: file("o/r/mmproj-kokoro.gguf", 20),
            licence_json: Some("{\"id\":\"apache-2.0\"}".into()),
            added_at: now.into(),
        };
        let voice = crate::VoiceRow {
            id: "v1".into(),
            name: "Mira".into(),
            language: Some("en".into()),
            transcript: None,
            kind: "reference".into(),
            reference_sha256: "cd".repeat(32),
            seconds: 18.5,
            sources_json: "[]".into(),
            consent_version: 1,
            consent_text: "This is my voice.".into(),
            consent_at: now.into(),
            created_at: now.into(),
        };
        let clip = crate::VoiceClipRow {
            id: "c1".into(),
            text: "Hi.".into(),
            model_id: Some(model.id.clone()),
            model_name: model.name.clone(),
            voice_label: "Mira".into(),
            voice_ids_json: "[\"v1\"]".into(),
            seed: 42,
            rate: 24_000,
            seconds: 0.0,
            state: crate::ClipState::Working,
            pieces_done: 0,
            pieces_total: 1,
            error_json: None,
            notes_json: "[]".into(),
            file: None,
            created_at: now.into(),
        };
        store
            .insert_voice_model(model.clone())
            .await
            .expect("model");
        store.insert_voice(voice.clone()).await.expect("voice");
        store.insert_voice_clip(clip.clone()).await.expect("clip");
        drop(store);

        // Opened again, nothing more to do.
        let store = crate::Store::open(&path).await.expect("reopened");
        assert_eq!(store.voice_models().await.expect("voice models"), [model]);
        assert_eq!(store.voices().await.expect("voices"), [voice]);
        assert_eq!(store.voice_clips(None, 0).await.expect("clips"), [clip]);
        assert_eq!(store.list_gen_models().await.expect("models").len(), 2);
    }

    /// A voice model row as version 5 holds it, with `id` and the given `source`,
    /// `voices_json` and `licence_json`.
    fn raw_voice_model(
        conn: &rusqlite::Connection,
        id: &str,
        source: &str,
        voices_json: Option<&str>,
        licence_json: Option<&str>,
    ) -> rusqlite::Result<usize> {
        conn.execute(
            "INSERT INTO voice_models (id, catalog_id, name, family, clones, tried, voices_json, \
             default_voice, languages_json, size_bytes, source, repo, revision, backbone_path, \
             backbone_size, backbone_sha256, backbone_local, mmproj_path, mmproj_size, \
             mmproj_sha256, mmproj_local, licence_json, added_at) VALUES (?1, NULL, 'Kokoro 82M', \
             'kokoro', 0, 1, ?3, NULL, '[\"en\"]', 30, ?2, 'o/r', NULL, 'o/r/kokoro.gguf', 10, \
             'ab', 0, 'o/r/mmproj-kokoro.gguf', 20, 'cd', 0, ?4, '2026-11-30T09:15:02.123Z')",
            rusqlite::params![id, source, voices_json, licence_json],
        )
    }

    /// A voice row as version 5 holds it.
    fn raw_voice(
        conn: &rusqlite::Connection,
        id: &str,
        name_key: &str,
        kind: &str,
        sources_json: &str,
    ) -> rusqlite::Result<usize> {
        conn.execute(
            "INSERT INTO voices (id, name, name_key, language, transcript, kind, \
             reference_sha256, seconds, sources_json, consent_version, consent_text, consent_at, \
             created_at) VALUES (?1, 'Mira', ?2, 'en', NULL, ?3, 'ab', 12.5, ?4, 1, \
             'This is my voice.', '2026-11-30T09:15:02.123Z', '2026-11-30T09:15:02.123Z')",
            rusqlite::params![id, name_key, kind, sources_json],
        )
    }

    /// A clip row as version 5 holds it: `id`, made with `model_id`, in `state`, with the
    /// given text, error and notes.
    fn raw_voice_clip(
        conn: &rusqlite::Connection,
        id: &str,
        model_id: Option<&str>,
        state: &str,
        text: &str,
        error_json: Option<&str>,
        notes_json: &str,
    ) -> rusqlite::Result<usize> {
        conn.execute(
            "INSERT INTO voice_clips (id, text, model_id, model_name, voice_label, \
             voice_ids_json, seed, rate, seconds, state, pieces_done, pieces_total, error_json, \
             notes_json, file, created_at) VALUES (?1, ?4, ?2, 'Kokoro 82M', 'af_heart', '[]', \
             -7, 24000, 1.5, ?3, 0, 3, ?5, ?6, NULL, '2026-11-30T09:15:02.123Z')",
            rusqlite::params![id, model_id, state, text, error_json, notes_json],
        )
    }

    /// [voice 0.3.0] What the Voice tables refuse: a source, kind or state that is not one
    /// of theirs, text that is not JSON in a JSON column, a yes-or-no that is neither, a
    /// size, length or count below zero, an id used twice, a second voice with the same
    /// lower-cased name, a voice without its consent, and a clip made with a model that is
    /// not installed. A clip's text has no limit.
    #[test]
    fn version_5_checks_what_the_voice_tables_hold() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("pragma");
        migrate_to_latest(&mut conn);

        for source in ["catalog", "search", "import"] {
            raw_voice_model(&conn, source, source, None, None).expect("a source");
        }
        assert!(raw_voice_model(&conn, "x", "download", None, None).is_err());
        raw_voice_model(&conn, "v", "catalog", Some("[\"af_heart\"]"), Some("{}"))
            .expect("voices and a licence");
        assert!(raw_voice_model(&conn, "x", "catalog", Some("af_heart"), None).is_err());
        assert!(raw_voice_model(&conn, "x", "catalog", None, Some("{")).is_err());
        assert!(
            conn.execute("UPDATE voice_models SET languages_json = 'en'", [])
                .is_err(),
            "the languages are JSON"
        );
        for yes_or_no in ["clones", "tried", "backbone_local", "mmproj_local"] {
            let set = format!("UPDATE voice_models SET {yes_or_no} = 2");
            assert!(conn.execute(&set, []).is_err(), "{yes_or_no} is yes or no");
        }
        for size in ["size_bytes", "backbone_size", "mmproj_size"] {
            let set = format!("UPDATE voice_models SET {size} = -1");
            assert!(conn.execute(&set, []).is_err(), "{size} is a size");
        }
        assert!(
            raw_voice_model(&conn, "v", "catalog", None, None).is_err(),
            "an id is one model"
        );

        raw_voice(&conn, "a", "mira", "reference", "[]").expect("a voice");
        assert!(
            raw_voice(&conn, "b", "mira", "reference", "[]").is_err(),
            "the name is taken"
        );
        assert!(
            raw_voice(&conn, "b", "tom", "designed", "[]").is_err(),
            "not a kind"
        );
        assert!(raw_voice(&conn, "b", "tom", "reference", "not json").is_err());
        raw_voice(
            &conn,
            "b",
            "tom",
            "reference",
            "[{\"sha256\":\"ef\",\"seconds\":61.0}]",
        )
        .expect("another name");
        assert!(
            conn.execute("UPDATE voices SET consent_version = 0", [])
                .is_err(),
            "a voice is kept with the consent that was given"
        );

        for state in ["working", "done", "stopped", "failed"] {
            raw_voice_clip(&conn, state, Some("v"), state, "Hi.", None, "[]").expect("a state");
        }
        assert!(raw_voice_clip(&conn, "x", Some("v"), "queued", "Hi.", None, "[]").is_err());
        assert!(raw_voice_clip(&conn, "x", Some("v"), "done", "Hi.", Some("oops"), "[]").is_err());
        assert!(raw_voice_clip(&conn, "x", Some("v"), "done", "Hi.", None, "note").is_err());
        assert!(
            conn.execute("UPDATE voice_clips SET voice_ids_json = 'a'", [])
                .is_err(),
            "the voice ids are JSON"
        );
        for amount in ["rate", "seconds", "pieces_done", "pieces_total"] {
            let set = format!("UPDATE voice_clips SET {amount} = -1");
            assert!(conn.execute(&set, []).is_err(), "{amount} is zero or more");
        }
        assert!(
            conn.execute("UPDATE voices SET seconds = -1", []).is_err(),
            "a voice's length is zero or more"
        );
        assert!(
            raw_voice_clip(&conn, "done", None, "done", "Hi.", None, "[]").is_err(),
            "an id is one clip"
        );
        assert!(
            raw_voice(&conn, "a", "ada", "reference", "[]").is_err(),
            "an id is one voice"
        );
        assert!(
            raw_voice_clip(&conn, "x", Some("not installed"), "done", "Hi.", None, "[]").is_err(),
            "a clip's model is an installed one or none"
        );
        raw_voice_clip(&conn, "no model", None, "done", "Hi.", None, "[]")
            .expect("a clip whose model is gone");
        let long = "Ünï ".repeat(20_000);
        raw_voice_clip(
            &conn,
            "long",
            Some("v"),
            "done",
            &long,
            Some("{}"),
            "[\"n\"]",
        )
        .expect("a long text");
        let held: i64 = conn
            .query_row(
                "SELECT length(text) FROM voice_clips WHERE id = 'long'",
                [],
                |r| r.get(0),
            )
            .expect("length");
        assert_eq!(held, 80_000);
    }

    /// [voice 0.3.0] Deleting a voice model keeps the clips made with it: each keeps the
    /// model's name and loses only the link. Deleting a voice touches no clip.
    #[test]
    fn version_5_keeps_the_clips_of_a_deleted_model() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("pragma");
        migrate_to_latest(&mut conn);
        raw_voice_model(&conn, "kept", "catalog", None, None).expect("a model");
        raw_voice_model(&conn, "gone", "search", None, None).expect("another");
        raw_voice(&conn, "voice", "mira", "reference", "[]").expect("a voice");
        raw_voice_clip(&conn, "c1", Some("gone"), "done", "One.", None, "[]").expect("c1");
        raw_voice_clip(&conn, "c2", Some("kept"), "done", "Two.", None, "[]").expect("c2");
        conn.execute(
            "UPDATE voice_clips SET voice_label = 'Mira', voice_ids_json = '[\"voice\"]'",
            [],
        )
        .expect("made with the voice");

        conn.execute("DELETE FROM voice_models WHERE id = 'gone'", [])
            .expect("delete the model");
        conn.execute("DELETE FROM voices WHERE id = 'voice'", [])
            .expect("delete the voice");

        assert_eq!(
            dump(
                &conn,
                "SELECT id, model_id, model_name, voice_label, voice_ids_json FROM voice_clips \
                 ORDER BY id"
            ),
            dump(
                &conn,
                "VALUES ('c1', NULL, 'Kokoro 82M', 'Mira', '[\"voice\"]'), \
                 ('c2', 'kept', 'Kokoro 82M', 'Mira', '[\"voice\"]')"
            )
        );
    }

    // 0.5.0 C18.2: how long the model thought before it answered.

    /// Where the thinking_ms step is in [`MIGRATIONS`], found by its SQL: the version a
    /// database has just before the step runs. No number is written, so this still holds
    /// when later steps are appended after it.
    fn thinking_ms_step() -> usize {
        MIGRATIONS
            .0
            .iter()
            .position(|m| m.sql == MESSAGES_THINKING_MS)
            .expect("the thinking_ms step is in MIGRATIONS")
    }

    /// The columns of `table`, in their order.
    fn columns_of(conn: &rusqlite::Connection, table: &str) -> Vec<String> {
        column(
            conn,
            &format!("SELECT name FROM pragma_table_info('{table}') ORDER BY cid"),
        )
    }

    /// How many messages the search index finds for `word`.
    fn search_hits(conn: &rusqlite::Connection, word: &str) -> i64 {
        conn.query_row(
            "SELECT count(*) FROM messages_fts WHERE messages_fts MATCH ?1",
            [word],
            |r| r.get(0),
        )
        .expect("search")
    }

    /// A database as an older app left it, just before the thinking_ms step, opened as the
    /// app opens it: a row in every table version 4 had (`at_v4_with_rows`), then the steps
    /// up to this one, then two chats with five messages between them. The first chat's
    /// question has two replies on two branches, one that thought and finished and one
    /// stopped while it was thinking; the second chat's reply failed.
    fn just_before_thinking_ms() -> rusqlite::Connection {
        let mut conn = at_v4_with_rows();
        let step = thinking_ms_step();
        MIGRATIONS
            .first(step)
            .to_latest(&mut conn)
            .expect("the steps before");
        assert_eq!(user_version(&conn), i64::try_from(step).expect("version"));
        conn.execute_batch(
            "INSERT INTO messages (chat_id, parent_id, role, content, reasoning, status, \
             model_ref, prompt_tokens, completion_tokens, tokens_per_second, search_text, \
             created_at) VALUES (1, 1, 'assistant', '[{\"type\":\"text\",\"text\":\"Dusk.\"}]', \
             'They asked about a lighthouse.', 'complete', 'local:a.gguf', 12, 34, 56.5, \
             'Dusk.', 20);
             INSERT INTO messages (chat_id, parent_id, role, content, reasoning, status, \
             model_ref, search_text, created_at) VALUES (1, 1, 'assistant', '[]', \
             'Still thinking ü', 'stopped', 'local:a.gguf', '', 21);
             UPDATE chats SET leaf_message_id = 3 WHERE id = 1;
             INSERT INTO chats (title, model_ref, created_at, updated_at) \
             VALUES ('second', 'openrouter:x/y', 22, 24);
             INSERT INTO messages (chat_id, role, content, search_text, created_at) \
             VALUES (2, 'user', '[{\"type\":\"text\",\"text\":\"hello\"}]', 'hello', 23);
             INSERT INTO messages (chat_id, parent_id, role, content, status, model_ref, error, \
             search_text, created_at) VALUES (2, 4, 'assistant', '[]', 'error', \
             'openrouter:x/y', '{\"kind\":\"server\",\"message\":\"500\"}', '', 24);
             UPDATE chats SET leaf_message_id = 5 WHERE id = 2;",
        )
        .expect("chats and messages");
        conn
    }

    /// [0.5.0 C18.2] The thinking_ms step on a database that holds chats and messages: the
    /// column is added last, every message reads NULL in it (nothing was timed), every row
    /// of every table is kept as it was, nothing else in the schema changes, the search
    /// index still matches its messages, and the database goes on to the latest version.
    #[test]
    fn upgrade_adds_thinking_ms_as_null() {
        let mut conn = just_before_thinking_ms();
        let step = thinking_ms_step();
        let old_columns = columns_of(&conn, "messages");
        assert!(
            !old_columns.iter().any(|c| c == "thinking_ms"),
            "{old_columns:?}"
        );
        let messages = |conn: &rusqlite::Connection| {
            dump(
                conn,
                &format!(
                    "SELECT {} FROM messages ORDER BY id",
                    old_columns.join(", ")
                ),
            )
        };
        let thinking_ms = |conn: &rusqlite::Connection| {
            column(conn, "SELECT quote(thinking_ms) FROM messages ORDER BY id")
        };
        let messages_before = messages(&conn);
        assert_eq!(messages_before.len(), 5);
        let mut before = every_table(&conn);
        assert_eq!(before.get("chats").map(Vec::len), Some(2));
        assert!(before.remove("messages").is_some());
        // Every table, index, trigger and view but the messages table itself.
        let rest_of_schema = |conn: &rusqlite::Connection| {
            let mut schema = whole_schema(conn);
            schema.retain(|row| {
                row[..2]
                    != [
                        rusqlite::types::Value::Text("table".into()),
                        rusqlite::types::Value::Text("messages".into()),
                    ]
            });
            schema
        };
        let schema_before = rest_of_schema(&conn);
        assert_eq!(search_hits(&conn, "lighthouse"), 1);

        MIGRATIONS
            .first(step + 1)
            .to_latest(&mut conn)
            .expect("the thinking_ms step");

        assert_eq!(
            user_version(&conn),
            i64::try_from(step + 1).expect("version")
        );
        let mut new_columns = columns_of(&conn, "messages");
        assert_eq!(new_columns.pop().as_deref(), Some("thinking_ms"));
        assert_eq!(new_columns, old_columns);
        assert_eq!(
            messages(&conn),
            messages_before,
            "every message is as it was"
        );
        assert_eq!(thinking_ms(&conn), ["NULL"; 5], "nothing was timed");
        let mut after = every_table(&conn);
        assert!(after.remove("messages").is_some());
        assert_eq!(after, before, "every other table is as it was");
        assert_eq!(
            rest_of_schema(&conn),
            schema_before,
            "only messages changed"
        );
        conn.execute(
            "INSERT INTO messages_fts(messages_fts, rank) VALUES ('integrity-check', 1)",
            [],
        )
        .expect("the search index matches its messages");
        assert_eq!(search_hits(&conn, "lighthouse"), 1);

        // On to the latest version: every chat and message is still there, still untimed.
        migrate_to_latest(&mut conn);
        assert_eq!(
            column(&conn, "SELECT title FROM chats ORDER BY id"),
            ["kept ü", "second"]
        );
        assert_eq!(thinking_ms(&conn), ["NULL"; 5]);
    }

    /// [0.5.0 C18.2] The column holds a time in milliseconds or nothing. Zero (a moment) and
    /// more are kept; the database itself refuses a time below zero, on an update and on an
    /// insert, and keeps what it held.
    #[test]
    fn thinking_ms_is_null_or_zero_or_more() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("pragma");
        migrate_to_latest(&mut conn);
        conn.execute_batch(
            "INSERT INTO chats (title, created_at, updated_at) VALUES ('c', 0, 0);
             INSERT INTO messages (chat_id, role, content, created_at) \
             VALUES (1, 'assistant', '[]', 0);",
        )
        .expect("a message");
        let held = |conn: &rusqlite::Connection| -> Option<i64> {
            conn.query_row("SELECT thinking_ms FROM messages WHERE id = 1", [], |r| {
                r.get(0)
            })
            .expect("read")
        };
        assert_eq!(held(&conn), None, "a new row is untimed");
        let set = |conn: &rusqlite::Connection, ms: Option<i64>| {
            conn.execute("UPDATE messages SET thinking_ms = ?1 WHERE id = 1", [ms])
        };
        for ms in [
            Some(0),
            Some(400),
            Some(12_000),
            Some(125_000),
            None,
            Some(7),
        ] {
            set(&conn, ms).expect("a time or none");
            assert_eq!(held(&conn), ms);
        }
        assert!(set(&conn, Some(-1)).is_err(), "a time below zero");
        assert_eq!(held(&conn), Some(7), "kept what it held");
        assert!(
            conn.execute(
                "INSERT INTO messages (chat_id, role, content, created_at, thinking_ms) \
                 VALUES (1, 'assistant', '[]', 0, -5)",
                [],
            )
            .is_err(),
            "a new row with a time below zero"
        );
        let count: i64 = conn
            .query_row("SELECT count(*) FROM messages", [], |r| r.get(0))
            .expect("count");
        assert_eq!(count, 1);
    }

    /// [0.5.0 C18.2] An older app, one that knows only the steps before this one, refuses
    /// the upgraded database as too new and leaves it as it is. 0.4.x knows fewer steps
    /// still, so it refuses it too; A1.1's copy is the way back to it.
    #[test]
    fn an_app_from_before_the_thinking_ms_step_refuses_the_upgraded_database() {
        let mut conn = just_before_thinking_ms();
        let step = thinking_ms_step();
        migrate_to_latest(&mut conn);
        let rows = every_table(&conn);

        let older_app = MIGRATIONS.first(step);
        assert!(matches!(
            older_app.to_latest(&mut conn),
            Err(MigrationError::TooNew { found, known })
                if found == latest_version() && known == i64::try_from(step).expect("version")
        ));

        assert_eq!(user_version(&conn), latest_version());
        assert_eq!(every_table(&conn), rows);
    }

    /// [0.5.0 C18.2] A step that fails part way changes nothing. Here the column is already
    /// there (as a change made by hand would leave it), so SQLite refuses to add it again:
    /// the error names the step, the version stays where it was, and every table, row and
    /// schema entry is as it was. A1.1's copy before the upgrade is the other half of this.
    #[test]
    fn a_failed_thinking_ms_step_leaves_the_database_as_it_was() {
        let mut conn = just_before_thinking_ms();
        let step = thinking_ms_step();
        conn.execute_batch("ALTER TABLE messages ADD COLUMN thinking_ms TEXT")
            .expect("in the way");
        let rows = every_table(&conn);
        let schema = whole_schema(&conn);

        let err = MIGRATIONS.to_latest(&mut conn).expect_err("the step fails");

        assert!(
            matches!(err, MigrationError::Step { step: failed, .. } if failed == step + 1),
            "{err:?}"
        );
        assert_eq!(user_version(&conn), i64::try_from(step).expect("version"));
        assert_eq!(every_table(&conn), rows);
        assert_eq!(whole_schema(&conn), schema);
    }

    #[test]
    fn audit_log_allows_one_redaction_and_refuses_undo_or_repeat() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON").expect("fk");
        conn.pragma_update(None, "recursive_triggers", "ON")
            .expect("rt");
        migrate_to_latest(&mut conn);
        conn.execute(
            "INSERT INTO audit_log (ts, chat_id, server, tool, arguments, preview, risk, decision, decided_by, note) \
             VALUES (10, 1, 'files', 'read_file', '{\"path\":\"x\"}', 'Read x', 'read', 'allow_once', 'user', 'n')",
            [],
        )
        .expect("insert");
        let id = conn.last_insert_rowid();

        // Invalid redaction (preview not empty) is refused.
        assert!(
            conn.execute(
                "UPDATE audit_log SET arguments = '{\"redacted\":true}', preview = 'still here', \
                 note = NULL, result_summary = NULL, redacted_at = 20 WHERE id = ?1",
                [id]
            )
            .is_err()
        );
        // Valid one-way redaction succeeds.
        conn.execute(
            "UPDATE audit_log SET arguments = '{\"redacted\":true,\"bytes\":12}', preview = '', \
             note = NULL, result_summary = NULL, redacted_at = 20 WHERE id = ?1",
            [id],
        )
        .expect("redact");
        // Undoing or repeating redaction is refused.
        assert!(
            conn.execute(
                "UPDATE audit_log SET redacted_at = NULL WHERE id = ?1",
                [id]
            )
            .is_err()
        );
        assert!(
            conn.execute("UPDATE audit_log SET redacted_at = 30 WHERE id = ?1", [id])
                .is_err()
        );
        // Late completion with result_summary is refused on redacted row.
        assert!(
            conn.execute(
                "UPDATE audit_log SET result_status = 'ok', result_summary = 'nope' WHERE id = ?1",
                [id]
            )
            .is_err()
        );
        // Late completion without result_summary succeeds once.
        conn.execute(
            "UPDATE audit_log SET result_status = 'ok', duration_ms = 5 WHERE id = ?1",
            [id],
        )
        .expect("late result");
        // Second completion is refused.
        assert!(
            conn.execute(
                "UPDATE audit_log SET result_status = 'error' WHERE id = ?1",
                [id]
            )
            .is_err()
        );
    }

    #[test]
    fn fts_secure_delete_and_projects_one_scope_triggers_work() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON").expect("fk");
        migrate_to_latest(&mut conn);

        let secure: i64 = conn
            .query_row(
                "SELECT v FROM messages_fts_config WHERE k = 'secure-delete'",
                [],
                |r| r.get(0),
            )
            .expect("fts config");
        assert_eq!(secure, 1);

        conn.execute(
            "INSERT INTO projects (name, created_at, updated_at) VALUES ('Book', 1, 1)",
            [],
        )
        .expect("proj");
        let pid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO chats (title, created_at, updated_at) VALUES ('Chat', 1, 1)",
            [],
        )
        .expect("chat");
        let cid = conn.last_insert_rowid();

        assert!(
            conn.execute(
                "INSERT INTO pinned_instructions (chat_id, project_id, text, position, created_at) \
                 VALUES (?1, ?2, 'both', 0, 1)",
                rusqlite::params![cid, pid],
            )
            .is_err()
        );
        assert!(
            conn.execute(
                "INSERT INTO approved_folders (path, chat_id, project_id, created_at) \
                 VALUES ('/tmp/x', ?1, ?2, 1)",
                rusqlite::params![cid, pid],
            )
            .is_err()
        );
    }
}
