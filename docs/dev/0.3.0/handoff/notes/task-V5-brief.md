### Task V5: The voice engine in the app

**Spec:** design 6.2, 6.7, 6.9. Maps: code map 3 (commands), 4.2 and 4.3 (lease, quit, update), 5.4 and 5.5 (the chat slot, a second child), 7.2 (prefs).

**Files:**
- Create: `src-tauri/src/voice/{mod.rs, engine.rs, prefs.rs, errors.rs, dto.rs, commands.rs}`. Modify: `src-tauri/src/lib.rs` (module, state, handlers, the exit block), `src-tauri/commands.list`, `src-tauri/capabilities/main.json`, `src-tauri/src/children.rs` (a second slot), `src-tauri/src/runtime_manager.rs` and `src-tauri/src/gpu_lease.rs` (the two hooks below, as small as they can be), `src-tauri/src/updates.rs` (stop before install), `src-tauri/Cargo.toml` (`voice` dependency).

**Interfaces (produces):**
```rust
pub struct VoiceEngine { /* private */ }
impl VoiceEngine {
    pub fn new(deps: EngineDeps) -> Arc<Self>;                    // deps are traits so tests use fakes: start a server, read free memory, the clock, emit status
    pub async fn ensure(&self, model: &VoiceModelRow) -> AppResult<Running>;   // starts or reuses; switches model; placement per design 6.2; one retry on the processor after a failed start on the card
    pub async fn speak(&self, model: &VoiceModelRow, request: TtsRequest, cancel: CancellationToken) -> AppResult<Vec<u8>>;   // ensure + tts::speak, one request at a time, marks last use
    pub async fn stop(&self);                                     // idempotent
    pub async fn stop_if_on_card(&self);                          // called before a chat load and before a Studio job
    pub fn status(&self) -> VoiceEngineStatus;
}
pub struct Running { pub base_url: String, pub api_key: String, pub info: SpeechInfo, pub on_processor: bool }
// prefs.rs: VoicePrefs, VoicePrefsPatch, load(store), save(store, &prefs), PREFS_KEY = "voicePrefs", PREFS_VERSION = 1; voice_folder(app, &prefs) -> PathBuf (default <home>/<app name>/voice)
```
Commands in this task: `voice_engine_status`, `voice_engine_stop`, `voice_prefs`, `voice_set_prefs`.

**Required behaviour:**
1. Everything in design 6.2, including the idle stop (a timer checked against the last use; `keepLoadedMinutes` 0 never stops), one restart after a crash, the three processor notes, and the `voice-engine` event on every change of status.
2. After a start, `speech_info.speaks` must be true; otherwise the server is stopped and the error is `voice_engine_failed` with words that say the model's speech part did not load.
3. The engine's process has its own slot in `children.rs`: tracking it never unregisters the chat server, and the reverse.
4. A chat model load calls `stop_if_on_card` before it measures free memory, and so does a Studio job taking the card. A voice engine on the processor is left running. Neither hook may fail or delay the load by more than the stop itself.
5. The engine stops in the app's exit block and before an update install.
6. `voice_set_prefs` validates (`readSpeed` 0.75 to 1.5, `keepLoadedMinutes` 0 to 60, a `folder` that is writable) and refuses the rest with plain words.
7. A test like Studio's "listed, granted, registered" test covers every command in a `VOICE_COMMANDS` list, and asserts each command's first statement is the main-window check. Later tasks add their commands to that list.

- [ ] **Step 1: failing tests** with fake deps: placement (fits on the card, does not fit, no card, `runOn: processor`, Studio working), the retry on the processor, the idle stop with a fake clock, a model switch, `stop_if_on_card` on the card and on the processor, a crash and one restart, a server that does not speak, prefs validation and round-trip, the commands test.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit** (`cargo test -p app --lib voice`, then `cargo test -p app --lib` once, clippy for `app`, fmt, `bash scripts/check-spawn.sh`).

