//! [0.5.0 / 0.6.0 D5.3a] Measure a model on each usable graphics engine in turn.
//!
//! - Refuses while anything uses the local model (`BusyCounter` not idle), with the exact D5
//!   words: `"Finish the reply, Talk or the Studio picture first."`
//! - Loads the model with its own settings on each usable graphics backend (never CPU alone),
//!   runs D5.2's reply + prompt measurement three times and takes the median, records it in
//!   `model_speed`, emits `engine-speed-progress`, and restores the previously loaded model
//!   (or leaves nothing loaded if none was).
//! - Never modifies the saved backend setting in `localModel`, regardless of how the run ends
//!   (finished, stopped, or failed load).

use std::path::{Path, PathBuf};
use std::sync::Mutex as StdMutex;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, AppResult};
use crate::load_settings::{self, ResolvedLoad};
use crate::model_speed;
use crate::state::{AppState, BusyKind};

/// Event emitted to the main window while measuring each graphics engine.
pub const PROGRESS_EVENT: &str = "engine-speed-progress";

/// Refusal when the local model is busy (engine.md §6.5).
pub const BUSY_MESSAGE: &str = "Finish the reply, Talk or the Studio picture first.";

/// Minimum relative gain (%) required before declaring one engine faster than the other.
pub const VERDICT_THRESHOLD_PCT: f64 = 10.0;

/// Number of measurement rounds per graphics engine (median kept).
const RUNS_PER_ENGINE: usize = 3;

/// Progress event payload (`engine-speed-progress`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EngineSpeedProgress {
    pub backend: String,
    /// 1-based index of the graphics engine being measured.
    pub step: u32,
    /// Total graphics engines being measured.
    pub total: u32,
}

/// One graphics engine's outcome in the report.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EngineSpeedEntry {
    pub backend: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_tps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_tps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Computed comparison between the fastest two measured engines.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SpeedVerdict {
    /// One engine was at least 10% faster than the runner-up.
    Faster { engine: String, percent: u32 },
    /// Both engines were within 10% of each other.
    Same,
    /// Fewer than two engines produced a measurement.
    None,
}

/// Final report returned by `test_engine_speeds`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EngineSpeedReport {
    pub path: String,
    pub results: Vec<EngineSpeedEntry>,
    pub replies_verdict: SpeedVerdict,
    pub reading_verdict: SpeedVerdict,
    pub stopped: bool,
}

/// Managed cancellation handle so `stop_engine_speed_test` ends an active run cleanly.
#[derive(Default)]
pub struct EngineSpeedRunner {
    active: StdMutex<Option<CancellationToken>>,
}

impl EngineSpeedRunner {
    fn begin(&self) -> AppResult<CancellationToken> {
        let mut guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_some() {
            return Err(AppError::bad_request(BUSY_MESSAGE));
        }
        let token = CancellationToken::new();
        *guard = Some(token.clone());
        Ok(token)
    }

    pub fn stop(&self) {
        if let Some(token) = self
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            token.cancel();
        }
    }

    fn finish(&self) {
        *self.active.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Median of a non-empty slice of finite numbers.
pub fn median(mut values: Vec<f64>) -> Option<f64> {
    values.retain(|v| v.is_finite() && *v > 0.0);
    if values.is_empty() {
        return None;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        Some(values[mid])
    } else {
        Some((values[mid - 1] + values[mid]) / 2.0)
    }
}

/// Computes the verdict from `(backend, speed_tps)` pairs. Under 10% difference is `Same`.
pub fn compute_verdict(samples: &[(String, f64)]) -> SpeedVerdict {
    let mut valid: Vec<(&str, f64)> = samples
        .iter()
        .filter(|(_, v)| v.is_finite() && *v > 0.0)
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    if valid.len() < 2 {
        return SpeedVerdict::None;
    }
    valid.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (best_name, best) = valid[0];
    let (_, second) = valid[1];
    let pct = ((best - second) / second) * 100.0;
    if pct < VERDICT_THRESHOLD_PCT {
        SpeedVerdict::Same
    } else {
        SpeedVerdict::Faster {
            engine: best_name.to_owned(),
            percent: pct.round().max(10.0) as u32,
        }
    }
}

/// Seam for running the multi-engine measurement loop (real runtime vs deterministic tests).
#[async_trait]
pub trait EngineSpeedDriver: Send + Sync {
    fn is_idle(&self) -> bool;
    fn current_loaded_path(&self) -> Option<String>;
    async fn usable_gpu_backends(&self) -> Vec<(String, String)>;
    async fn load_on_backend(&self, path: &Path, backend: &str) -> Result<String, String>;
    async fn measure_once(&self) -> Option<(f64, Option<f64>)>;
    async fn restore_loaded(&self, previous: Option<&str>);
    async fn save_result(
        &self,
        path: &Path,
        backend: &str,
        build: &str,
        reply_tps: f64,
        prompt_tps: Option<f64>,
    );
    fn emit_progress(&self, progress: EngineSpeedProgress);
}

/// Core benchmark algorithm, decoupled from Tauri handles for thorough unit testing.
#[cfg(test)]
pub async fn run_with_driver<D: EngineSpeedDriver>(
    driver: &D,
    path: &Path,
    cancel: &CancellationToken,
) -> AppResult<EngineSpeedReport> {
    if !driver.is_idle() {
        return Err(AppError::bad_request(BUSY_MESSAGE));
    }
    run_with_driver_unchecked_idle(driver, path, cancel).await
}

struct AppDriver<'a> {
    app: &'a AppHandle,
    state: &'a AppState,
}

#[async_trait]
impl EngineSpeedDriver for AppDriver<'_> {
    fn is_idle(&self) -> bool {
        self.state.model_busy.snapshot().is_idle()
    }

    fn current_loaded_path(&self) -> Option<String> {
        let status = self.state.runtime.status();
        matches!(status.state, crate::dto::RuntimeStateDto::Ready)
            .then_some(status.model_path)
            .flatten()
    }

    async fn usable_gpu_backends(&self) -> Vec<(String, String)> {
        self.state
            .runtime
            .backends(false)
            .await
            .into_iter()
            .filter(|(b, p)| b.kind != runtime::BackendKind::Cpu && p.is_usable())
            .map(|(b, _)| (b.kind.as_str().to_owned(), b.build))
            .collect()
    }

    async fn load_on_backend(&self, path: &Path, backend: &str) -> Result<String, String> {
        let path_str = path.display().to_string();
        let plan = load_settings::plan(self.state, &path_str, None).await;
        let mut resolved: ResolvedLoad = plan.resolved.clone();
        resolved.backend = Some(backend.to_owned());
        resolved.device = None;
        self.state
            .runtime
            .clone()
            .load(path.to_path_buf(), resolved, plan.footprint(), false)
            .await
            .map_err(|e| e.message)?;
        let build = self
            .state
            .runtime
            .probed_backends()
            .and_then(|list| {
                list.into_iter()
                    .find(|(b, _)| b.kind.as_str() == backend)
                    .map(|(b, _)| b.build)
            })
            .unwrap_or_else(|| model_speed::pinned_build().to_owned());
        Ok(build)
    }

    async fn measure_once(&self) -> Option<(f64, Option<f64>)> {
        self.state.runtime.measure_reply_and_prompt().await
    }

    async fn restore_loaded(&self, previous: Option<&str>) {
        match previous {
            Some(prev) => {
                let prev_path = PathBuf::from(prev);
                let plan = load_settings::plan(self.state, prev, None).await;
                let _ = self
                    .state
                    .runtime
                    .clone()
                    .load(prev_path, plan.resolved.clone(), plan.footprint(), false)
                    .await;
            }
            None => {
                self.state.runtime.stop_server().await;
            }
        }
    }

    async fn save_result(
        &self,
        path: &Path,
        backend: &str,
        build: &str,
        reply_tps: f64,
        prompt_tps: Option<f64>,
    ) {
        let Some((name, size)) = load_settings::file_identity(path) else {
            return;
        };
        let path_str = path.display().to_string();
        let plan = load_settings::plan(self.state, &path_str, None).await;
        let hash = model_speed::settings_hash_for_resolved(backend, None, &plan.resolved);
        let faster = !matches!(plan.resolved.speculation, runtime::Speculation::None);
        let _ = model_speed::save_measurement(
            &self.state.store,
            &name,
            size,
            backend,
            reply_tps,
            prompt_tps,
            build,
            &hash,
            faster,
        )
        .await;
    }

    fn emit_progress(&self, progress: EngineSpeedProgress) {
        let _ = self
            .app
            .emit_to(crate::MAIN_WINDOW, PROGRESS_EVENT, progress);
    }
}

/// [0.5.0 D5.3a] Measures `path` on every usable graphics engine and compares them without
/// changing the saved backend setting.
#[tauri::command]
pub async fn test_engine_speeds(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    runner: State<'_, EngineSpeedRunner>,
    path: String,
) -> AppResult<EngineSpeedReport> {
    crate::commands::only_main_window(window.label())?;
    let model = PathBuf::from(&path);
    if !model.is_file() {
        return Err(AppError::not_found("model"));
    }
    let cancel = runner.begin()?;
    let driver = AppDriver {
        app: &app,
        state: &state,
    };
    if !driver.is_idle() {
        runner.finish();
        return Err(AppError::bad_request(BUSY_MESSAGE));
    }
    // Hold ModelCheck busy guard while measuring (after idle check so we don't block ourselves).
    let _busy = state.model_busy.hold(BusyKind::ModelCheck);
    let report = run_with_driver_unchecked_idle(&driver, &model, &cancel).await;
    runner.finish();
    report
}

async fn run_with_driver_unchecked_idle<D: EngineSpeedDriver>(
    driver: &D,
    path: &Path,
    cancel: &CancellationToken,
) -> AppResult<EngineSpeedReport> {
    let gpu_backends = driver.usable_gpu_backends().await;
    if gpu_backends.len() < 2 {
        return Err(AppError::bad_request(
            "Measuring each engine needs at least two usable graphics engines on this computer.",
        ));
    }
    let previous = driver.current_loaded_path();
    let total = gpu_backends.len() as u32;
    let mut results = Vec::with_capacity(gpu_backends.len());
    let mut stopped = false;

    for (idx, (backend, build)) in gpu_backends.iter().enumerate() {
        if cancel.is_cancelled() {
            stopped = true;
            break;
        }
        driver.emit_progress(EngineSpeedProgress {
            backend: backend.clone(),
            step: (idx as u32) + 1,
            total,
        });
        let loaded = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                stopped = true;
                break;
            }
            res = driver.load_on_backend(path, backend) => res,
        };
        match loaded {
            Err(msg) => {
                results.push(EngineSpeedEntry {
                    backend: backend.clone(),
                    reply_tps: None,
                    prompt_tps: None,
                    error: Some(msg),
                });
            }
            Ok(actual_build) => {
                let mut reply_samples = Vec::with_capacity(RUNS_PER_ENGINE);
                let mut prompt_samples = Vec::with_capacity(RUNS_PER_ENGINE);
                for _ in 0..RUNS_PER_ENGINE {
                    if cancel.is_cancelled() {
                        stopped = true;
                        break;
                    }
                    let measured = tokio::select! {
                        biased;
                        () = cancel.cancelled() => {
                            stopped = true;
                            break;
                        }
                        m = driver.measure_once() => m,
                    };
                    if let Some((r, p)) = measured {
                        reply_samples.push(r);
                        if let Some(pt) = p {
                            prompt_samples.push(pt);
                        }
                    }
                }
                if stopped {
                    break;
                }
                let reply_med = median(reply_samples);
                let prompt_med = median(prompt_samples);
                if let Some(reply_tps) = reply_med {
                    let effective_build = if actual_build.is_empty() {
                        build.as_str()
                    } else {
                        actual_build.as_str()
                    };
                    driver
                        .save_result(path, backend, effective_build, reply_tps, prompt_med)
                        .await;
                }
                results.push(EngineSpeedEntry {
                    backend: backend.clone(),
                    reply_tps: reply_med,
                    prompt_tps: prompt_med,
                    error: reply_med
                        .is_none()
                        .then(|| "The speed check produced no measurement.".into()),
                });
            }
        }
    }

    driver.restore_loaded(previous.as_deref()).await;

    let reply_pairs: Vec<(String, f64)> = results
        .iter()
        .filter_map(|e| e.reply_tps.map(|v| (e.backend.clone(), v)))
        .collect();
    let prompt_pairs: Vec<(String, f64)> = results
        .iter()
        .filter_map(|e| e.prompt_tps.map(|v| (e.backend.clone(), v)))
        .collect();

    Ok(EngineSpeedReport {
        path: path.display().to_string(),
        results,
        replies_verdict: compute_verdict(&reply_pairs),
        reading_verdict: compute_verdict(&prompt_pairs),
        stopped,
    })
}

/// [0.5.0 D5.3a] Stops an active engine-speed test; the test restores the previously loaded model.
#[tauri::command]
pub async fn stop_engine_speed_test(
    window: tauri::WebviewWindow,
    runner: State<'_, EngineSpeedRunner>,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    runner.stop();
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use super::*;
    use crate::dto::LocalModelSettings;
    use crate::settings;

    struct FakeDriver {
        idle: bool,
        previous: Option<String>,
        backends: Vec<(String, String)>,
        speeds: HashMap<String, Result<(f64, Option<f64>), String>>,
        restored: Arc<StdMutex<Vec<Option<String>>>>,
        progress: Arc<StdMutex<Vec<EngineSpeedProgress>>>,
        cancel_after_first_load: Option<CancellationToken>,
        store: Option<store::Store>,
    }

    #[async_trait]
    impl EngineSpeedDriver for FakeDriver {
        fn is_idle(&self) -> bool {
            self.idle
        }

        fn current_loaded_path(&self) -> Option<String> {
            self.previous.clone()
        }

        async fn usable_gpu_backends(&self) -> Vec<(String, String)> {
            self.backends.clone()
        }

        async fn load_on_backend(&self, _path: &Path, backend: &str) -> Result<String, String> {
            if let Some(tok) = &self.cancel_after_first_load
                && backend == self.backends[0].0
            {
                tok.cancel();
            }
            match self.speeds.get(backend) {
                Some(Ok(_)) => Ok("b12977".into()),
                Some(Err(e)) => Err(e.clone()),
                None => Err("unknown backend".into()),
            }
        }

        async fn measure_once(&self) -> Option<(f64, Option<f64>)> {
            let last = self
                .progress
                .lock()
                .unwrap()
                .last()
                .map(|p| p.backend.clone())?;
            self.speeds
                .get(&last)
                .and_then(|r| r.as_ref().ok().copied())
        }

        async fn restore_loaded(&self, previous: Option<&str>) {
            self.restored
                .lock()
                .unwrap()
                .push(previous.map(str::to_owned));
        }

        async fn save_result(
            &self,
            path: &Path,
            backend: &str,
            build: &str,
            reply_tps: f64,
            prompt_tps: Option<f64>,
        ) {
            if let Some(store) = &self.store {
                let name = path.file_name().unwrap().to_string_lossy();
                let _ = model_speed::save_measurement(
                    store,
                    &name,
                    1000,
                    backend,
                    reply_tps,
                    prompt_tps,
                    build,
                    "0000000000000000",
                    false,
                )
                .await;
            }
        }

        fn emit_progress(&self, progress: EngineSpeedProgress) {
            self.progress.lock().unwrap().push(progress);
        }
    }

    fn base_driver(idle: bool, previous: Option<&str>) -> FakeDriver {
        let mut speeds = HashMap::new();
        speeds.insert("vulkan".into(), Ok((40.0, Some(300.0))));
        speeds.insert("rocm".into(), Ok((52.0, Some(315.0))));
        FakeDriver {
            idle,
            previous: previous.map(str::to_owned),
            backends: vec![
                ("vulkan".into(), "b12977".into()),
                ("rocm".into(), "lemonade-b1409".into()),
            ],
            speeds,
            restored: Arc::new(StdMutex::new(Vec::new())),
            progress: Arc::new(StdMutex::new(Vec::new())),
            cancel_after_first_load: None,
            store: None,
        }
    }

    #[tokio::test]
    async fn the_test_restores_the_model_that_was_loaded() {
        let driver = base_driver(true, Some("/models/before.gguf"));
        let cancel = CancellationToken::new();
        let report = run_with_driver(&driver, Path::new("/models/tested.gguf"), &cancel)
            .await
            .expect("report");
        assert!(!report.stopped);
        assert_eq!(report.results.len(), 2);
        assert_eq!(
            report.replies_verdict,
            SpeedVerdict::Faster {
                engine: "rocm".into(),
                percent: 30,
            }
        );
        assert_eq!(report.reading_verdict, SpeedVerdict::Same);
        assert_eq!(
            *driver.restored.lock().unwrap(),
            vec![Some("/models/before.gguf".to_owned())]
        );
    }

    #[tokio::test]
    async fn refuses_during_a_turn() {
        let driver = base_driver(false, None);
        let cancel = CancellationToken::new();
        let err = run_with_driver(&driver, Path::new("/models/tested.gguf"), &cancel)
            .await
            .expect_err("busy must refuse");
        assert_eq!(err.message, BUSY_MESSAGE);
        assert!(driver.restored.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn stop_ends_the_test_and_restores() {
        let cancel = CancellationToken::new();
        let mut driver = base_driver(true, Some("/models/before.gguf"));
        driver.cancel_after_first_load = Some(cancel.clone());
        let report = run_with_driver(&driver, Path::new("/models/tested.gguf"), &cancel)
            .await
            .expect("stopped report");
        assert!(report.stopped);
        assert_eq!(
            *driver.restored.lock().unwrap(),
            vec![Some("/models/before.gguf".to_owned())]
        );
    }

    #[test]
    fn under_ten_percent_is_about_the_same() {
        assert_eq!(
            compute_verdict(&[("vulkan".into(), 50.0), ("rocm".into(), 54.9)]),
            SpeedVerdict::Same
        );
        assert_eq!(
            compute_verdict(&[("vulkan".into(), 50.0), ("rocm".into(), 55.0)]),
            SpeedVerdict::Faster {
                engine: "rocm".into(),
                percent: 10,
            }
        );
        assert_eq!(
            compute_verdict(&[("vulkan".into(), 50.0)]),
            SpeedVerdict::None
        );
    }

    #[tokio::test]
    async fn the_engine_setting_is_unchanged_after_every_outcome() {
        let store = store::Store::open_in_memory().expect("store");
        let saved = LocalModelSettings {
            backend: Some("vulkan".into()),
            ..LocalModelSettings::default()
        };
        store
            .set_setting(settings::LOCAL_MODEL, &saved)
            .await
            .expect("seed setting");

        // Outcome 1: finished
        let mut d1 = base_driver(true, None);
        d1.store = Some(store.clone());
        let _ = run_with_driver(&d1, Path::new("/m/a.gguf"), &CancellationToken::new())
            .await
            .expect("ok");
        assert_eq!(
            store
                .get_setting::<LocalModelSettings>(settings::LOCAL_MODEL)
                .await
                .unwrap(),
            Some(saved.clone())
        );

        // Outcome 2: stopped
        let tok = CancellationToken::new();
        let mut d2 = base_driver(true, None);
        d2.store = Some(store.clone());
        d2.cancel_after_first_load = Some(tok.clone());
        let _ = run_with_driver(&d2, Path::new("/m/a.gguf"), &tok)
            .await
            .expect("stopped");
        assert_eq!(
            store
                .get_setting::<LocalModelSettings>(settings::LOCAL_MODEL)
                .await
                .unwrap(),
            Some(saved.clone())
        );

        // Outcome 3: one engine fails to load
        let mut d3 = base_driver(true, None);
        d3.store = Some(store.clone());
        d3.speeds.insert("rocm".into(), Err("ROCm failed".into()));
        let report = run_with_driver(&d3, Path::new("/m/a.gguf"), &CancellationToken::new())
            .await
            .expect("partial");
        assert!(report.results.iter().any(|r| r.error.is_some()));
        assert_eq!(
            store
                .get_setting::<LocalModelSettings>(settings::LOCAL_MODEL)
                .await
                .unwrap(),
            Some(saved)
        );
    }
}
