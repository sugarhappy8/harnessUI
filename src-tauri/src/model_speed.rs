//! [0.5.0 / 0.6.0 D5.2a] Measured speed per model and per graphics/processor engine.
//!
//! Each model file gets a settings row `modelSpeed:<16 hex>` (using the exact same file-identity
//! hash as `load_settings::settings_key`) holding, per backend (`vulkan`, `rocm`, `metal`,
//! `cuda`, `cpu`), its reply speed (`replyTps`), prompt-reading speed (`promptTps`), engine build,
//! a 16-hex hash of the speed-relevant launch settings (backend, device, gpu use, save memory,
//! speculation kind), and timestamp. Also tracks reply speed with Faster replies on vs off on the
//! same backend so `ModelSettings.tsx` (D1.5) can show the before/after comparison.
//!
//! `modelSpeed:*` keys are written only by the backend and are never on `models_cmd::ALLOWED`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::load_settings::{self, ResolvedLoad};

/// Prefix for per-model measured speed rows in the settings table (never on `ALLOWED`).
pub const KEY_PREFIX: &str = "modelSpeed:";

/// Fixed ~1,000-token prompt used by `speed_check` for measuring prompt-reading speed.
pub const SPEED_PROMPT: &str = include_str!("speed_prompt.txt");

/// One backend's saved measurement for a model.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackendSpeedRecord {
    /// Reply generation speed in tokens/second.
    pub reply_tps: f64,
    /// Prompt-reading speed in tokens/second, when measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_tps: Option<f64>,
    /// Engine build string when measured (e.g. `b12977`).
    pub build: String,
    /// 16-hex SHA-256 prefix of the speed-relevant launch settings.
    pub settings_hash: String,
    /// Unix epoch milliseconds when measured.
    pub measured_at: i64,
    /// Whether Faster replies was active when this measurement was recorded.
    #[serde(default)]
    pub faster_replies: bool,
}

/// Stored JSON value for `modelSpeed:<16 hex>`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StoredModelSpeed {
    #[serde(default)]
    pub by_backend: BTreeMap<String, BackendSpeedRecord>,
    /// Most recent reply speed (tok/s) with Faster replies ON, keyed by backend name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub faster_replies_on: BTreeMap<String, f64>,
    /// Most recent reply speed (tok/s) with Faster replies OFF, keyed by backend name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub faster_replies_off: BTreeMap<String, f64>,
}

/// One backend entry sent to the webview on `ModelOptionDto`, `InstalledModelDto`, and `ModelLoadInfo`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MeasuredBackendSpeedDto {
    pub backend: String,
    pub reply_tps: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_tps: Option<f64>,
    pub stale: bool,
}

/// Summary of measured speeds sent to the webview.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MeasuredSpeedDto {
    /// Measurements per backend (sorted deterministically by backend name).
    pub entries: Vec<MeasuredBackendSpeedDto>,
    /// True when every recorded measurement is stale (older engine build or changed settings).
    pub stale: bool,
    /// Reply speed (tok/s) with Faster replies on, for the active backend (D1.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faster_replies_with: Option<f64>,
    /// Reply speed (tok/s) with Faster replies off, for the active backend (D1.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faster_replies_without: Option<f64>,
}

/// Settings key `modelSpeed:<16 hex>` using the exact same file-identity hash as `load_settings::settings_key`.
pub fn speed_key(file_name: &str, size_bytes: u64) -> String {
    let load_key = load_settings::settings_key(file_name, size_bytes);
    let hex = load_key.strip_prefix("modelLoad:").unwrap_or(&load_key);
    format!("{KEY_PREFIX}{hex}")
}

/// 16-hex SHA-256 prefix of the speed-relevant launch settings:
/// backend, device, GPU use, Save memory, and speculation kind.
pub fn settings_hash(
    backend: &str,
    device: Option<&str>,
    gpu: runtime::GpuUse,
    save_memory: bool,
    speculation: &runtime::Speculation,
) -> String {
    let spec_kind = match speculation {
        runtime::Speculation::None => "none",
        runtime::Speculation::Ngram => "ngram",
        runtime::Speculation::Mtp { file: None } => "mtp-inline",
        runtime::Speculation::Mtp { file: Some(_) } => "mtp-file",
    };
    let gpu_word = match gpu {
        runtime::GpuUse::All => "all",
        runtime::GpuUse::Fit => "fit",
        runtime::GpuUse::Off => "off",
    };
    let mut h = Sha256::new();
    h.update(backend.as_bytes());
    h.update([0]);
    if let Some(d) = device {
        h.update(d.as_bytes());
    }
    h.update([0]);
    h.update(gpu_word.as_bytes());
    h.update([0]);
    h.update([u8::from(save_memory)]);
    h.update([0]);
    h.update(spec_kind.as_bytes());
    let digest = h.finalize();
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Settings hash from a resolved load and backend/device pair.
pub fn settings_hash_for_resolved(
    backend: &str,
    device: Option<&str>,
    resolved: &ResolvedLoad,
) -> String {
    settings_hash(
        backend,
        device,
        resolved.gpu,
        resolved.save_memory,
        &resolved.speculation,
    )
}

/// Records one backend's measured reply and prompt speed for `(file_name, size_bytes)`.
#[allow(clippy::too_many_arguments)]
pub async fn save_measurement(
    store: &store::Store,
    file_name: &str,
    size_bytes: u64,
    backend: &str,
    reply_tps: f64,
    prompt_tps: Option<f64>,
    build: &str,
    settings_hash: &str,
    faster_replies: bool,
) -> Result<(), store::StoreError> {
    if !reply_tps.is_finite() || reply_tps <= 0.0 {
        return Ok(());
    }
    let prompt_tps = prompt_tps.filter(|v| v.is_finite() && *v > 0.0);
    let key = speed_key(file_name, size_bytes);
    let mut stored: StoredModelSpeed = store.get_setting(&key).await?.unwrap_or_default();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    stored.by_backend.insert(
        backend.to_owned(),
        BackendSpeedRecord {
            reply_tps,
            prompt_tps,
            build: build.to_owned(),
            settings_hash: settings_hash.to_owned(),
            measured_at: now_ms,
            faster_replies,
        },
    );
    if faster_replies {
        stored
            .faster_replies_on
            .insert(backend.to_owned(), reply_tps);
    } else {
        stored
            .faster_replies_off
            .insert(backend.to_owned(), reply_tps);
    }
    store.set_setting(&key, &stored).await
}

/// Reads stored measurements for `(file_name, size_bytes)` and marks any entry whose engine build
/// or speed-relevant settings hash differs from the expected values as stale.
#[cfg(test)]
pub async fn read_measured_speed(
    store: &store::Store,
    file_name: &str,
    size_bytes: u64,
    expected_build: Option<&str>,
    expected_hashes: &BTreeMap<String, String>,
    active_backend: Option<&str>,
) -> Option<MeasuredSpeedDto> {
    let key = speed_key(file_name, size_bytes);
    let stored: StoredModelSpeed = store.get_setting(&key).await.ok().flatten()?;
    to_dto(&stored, expected_build, expected_hashes, active_backend)
}

/// Converts a stored record into the webview DTO, checking staleness per backend.
#[cfg(test)]
pub fn to_dto(
    stored: &StoredModelSpeed,
    expected_build: Option<&str>,
    expected_hashes: &BTreeMap<String, String>,
    active_backend: Option<&str>,
) -> Option<MeasuredSpeedDto> {
    if stored.by_backend.is_empty() {
        return None;
    }
    let mut entries = Vec::with_capacity(stored.by_backend.len());
    for (backend, rec) in &stored.by_backend {
        let build_differs = expected_build.is_some_and(|b| b != rec.build);
        let hash_differs = expected_hashes
            .get(backend)
            .is_some_and(|h| h != &rec.settings_hash);
        entries.push(MeasuredBackendSpeedDto {
            backend: backend.clone(),
            reply_tps: rec.reply_tps,
            prompt_tps: rec.prompt_tps,
            stale: build_differs || hash_differs,
        });
    }
    let stale = entries.iter().all(|e| e.stale);
    let compare_backend = active_backend.map(str::to_owned).or_else(|| {
        stored
            .faster_replies_on
            .keys()
            .find(|k| stored.faster_replies_off.contains_key(*k))
            .cloned()
    });
    let (faster_replies_with, faster_replies_without) = match compare_backend {
        Some(ref b) => (
            stored.faster_replies_on.get(b).copied(),
            stored.faster_replies_off.get(b).copied(),
        ),
        None => (None, None),
    };
    Some(MeasuredSpeedDto {
        entries,
        stale,
        faster_replies_with,
        faster_replies_without,
    })
}

/// Current pinned llama.cpp build tag (from `llama.lock.json`), used for staleness checks.
pub fn pinned_build() -> &'static str {
    runtime::llama::lock::embedded().llama_cpp.tag.as_str()
}

/// Reads the measured speed DTO for a local model using the current defaults, per-model overrides,
/// and already-probed backends (never triggers a new backend probe).
pub async fn read_for_model(
    store: &store::Store,
    file_name: &str,
    size_bytes: u64,
    defaults: &crate::dto::LocalModelSettings,
    probed: Option<&[(runtime::Backend, runtime::ProbeResult)]>,
    has_usable_speedup: bool,
) -> Option<MeasuredSpeedDto> {
    let key = speed_key(file_name, size_bytes);
    let stored: StoredModelSpeed = store.get_setting(&key).await.ok().flatten()?;
    if stored.by_backend.is_empty() {
        return None;
    }
    let overrides = load_settings::read_overrides(store, file_name, size_bytes).await;
    let gpu = overrides.gpu.resolve(defaults.gpu);
    let save_memory = overrides.save_memory.resolve(defaults.save_memory);
    let device = load_settings::device_choice(&overrides, defaults);
    let faster = overrides.faster_replies.resolve(defaults.faster_replies);
    let spec = if !faster {
        runtime::Speculation::None
    } else if has_usable_speedup {
        runtime::Speculation::Mtp {
            file: Some(std::path::PathBuf::from("mtp.gguf")),
        }
    } else {
        runtime::Speculation::Ngram
    };

    let mut expected_hashes = BTreeMap::new();
    let mut expected_builds: BTreeMap<String, String> = BTreeMap::new();
    if let Some(list) = probed {
        for (b, p) in list {
            if p.is_usable() {
                expected_builds.insert(b.kind.as_str().to_owned(), b.build.clone());
            }
        }
    }
    for backend in stored.by_backend.keys() {
        let eff_gpu = if backend == "cpu" {
            runtime::GpuUse::Off
        } else {
            gpu
        };
        let eff_dev = if backend == "cpu" {
            None
        } else {
            device.as_deref()
        };
        expected_hashes.insert(
            backend.clone(),
            settings_hash(backend, eff_dev, eff_gpu, save_memory, &spec),
        );
    }

    let active_backend = load_settings::start_backend(defaults, probed).map(|k| k.as_str());
    let mut entries = Vec::with_capacity(stored.by_backend.len());
    for (backend, rec) in &stored.by_backend {
        let expected_build = expected_builds
            .get(backend)
            .map(String::as_str)
            .unwrap_or_else(|| pinned_build());
        let build_differs = expected_build != rec.build;
        let hash_differs = expected_hashes
            .get(backend)
            .is_some_and(|h| h != &rec.settings_hash);
        entries.push(MeasuredBackendSpeedDto {
            backend: backend.clone(),
            reply_tps: rec.reply_tps,
            prompt_tps: rec.prompt_tps,
            stale: build_differs || hash_differs,
        });
    }
    let stale = entries.iter().all(|e| e.stale);
    let compare_backend = active_backend.map(str::to_owned).or_else(|| {
        stored
            .faster_replies_on
            .keys()
            .find(|k| stored.faster_replies_off.contains_key(*k))
            .cloned()
    });
    let (faster_replies_with, faster_replies_without) = match compare_backend {
        Some(ref b) => (
            stored.faster_replies_on.get(b).copied(),
            stored.faster_replies_off.get(b).copied(),
        ),
        None => (None, None),
    };
    Some(MeasuredSpeedDto {
        entries,
        stale,
        faster_replies_with,
        faster_replies_without,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_measurement_is_saved_per_backend() {
        let store = store::Store::open_in_memory().expect("store");
        let h_vk = settings_hash(
            "vulkan",
            Some("Vulkan0"),
            runtime::GpuUse::All,
            false,
            &runtime::Speculation::None,
        );
        let h_rocm = settings_hash(
            "rocm",
            Some("ROCm0"),
            runtime::GpuUse::All,
            false,
            &runtime::Speculation::None,
        );

        save_measurement(
            &store,
            "qwen.gguf",
            10_000,
            "vulkan",
            42.5,
            Some(310.0),
            "b12977",
            &h_vk,
            false,
        )
        .await
        .expect("save vulkan");
        save_measurement(
            &store,
            "qwen.gguf",
            10_000,
            "rocm",
            55.0,
            Some(420.0),
            "b12977",
            &h_rocm,
            false,
        )
        .await
        .expect("save rocm");
        save_measurement(
            &store,
            "qwen.gguf",
            10_000,
            "vulkan",
            61.2,
            Some(305.0),
            "b12977",
            &h_vk,
            true,
        )
        .await
        .expect("save vulkan faster");

        let mut hashes = BTreeMap::new();
        hashes.insert("vulkan".into(), h_vk);
        hashes.insert("rocm".into(), h_rocm);
        let dto = read_measured_speed(
            &store,
            "qwen.gguf",
            10_000,
            Some("b12977"),
            &hashes,
            Some("vulkan"),
        )
        .await
        .expect("measured");
        assert!(!dto.stale);
        assert_eq!(dto.entries.len(), 2);
        assert_eq!(dto.entries[0].backend, "rocm");
        assert_eq!(dto.entries[0].reply_tps, 55.0);
        assert_eq!(dto.entries[0].prompt_tps, Some(420.0));
        assert_eq!(dto.entries[1].backend, "vulkan");
        assert_eq!(dto.entries[1].reply_tps, 61.2);
        assert_eq!(dto.faster_replies_with, Some(61.2));
        assert_eq!(dto.faster_replies_without, Some(42.5));
    }

    #[tokio::test]
    async fn a_measurement_from_another_build_or_settings_is_marked_stale() {
        let store = store::Store::open_in_memory().expect("store");
        let h_old = settings_hash(
            "metal",
            Some("MTL0"),
            runtime::GpuUse::All,
            false,
            &runtime::Speculation::None,
        );
        let h_new = settings_hash(
            "metal",
            Some("MTL0"),
            runtime::GpuUse::All,
            true,
            &runtime::Speculation::None,
        );
        assert_ne!(h_old, h_new);
        assert_eq!(h_old.len(), 16);

        save_measurement(
            &store,
            "m.gguf",
            5_000,
            "metal",
            30.0,
            Some(200.0),
            "b12774",
            &h_old,
            false,
        )
        .await
        .expect("save");

        // Different build -> stale.
        let mut same_hash = BTreeMap::new();
        same_hash.insert("metal".into(), h_old.clone());
        let by_build = read_measured_speed(
            &store,
            "m.gguf",
            5_000,
            Some("b12977"),
            &same_hash,
            Some("metal"),
        )
        .await
        .expect("dto");
        assert!(by_build.stale);
        assert!(by_build.entries[0].stale);

        // Same build, different settings hash -> stale.
        let mut changed_hash = BTreeMap::new();
        changed_hash.insert("metal".into(), h_new);
        let by_settings = read_measured_speed(
            &store,
            "m.gguf",
            5_000,
            Some("b12774"),
            &changed_hash,
            Some("metal"),
        )
        .await
        .expect("dto");
        assert!(by_settings.stale);
        assert!(by_settings.entries[0].stale);

        // Matching build and hash -> fresh.
        let fresh = read_measured_speed(
            &store,
            "m.gguf",
            5_000,
            Some("b12774"),
            &same_hash,
            Some("metal"),
        )
        .await
        .expect("dto");
        assert!(!fresh.stale);
        assert!(!fresh.entries[0].stale);
    }

    #[test]
    fn speed_prompt_is_substantial() {
        let words = SPEED_PROMPT.split_whitespace().count();
        assert!(
            words >= 500,
            "expected ~1,000 tokens (~700 words), got {words}"
        );
    }

    #[test]
    fn model_speed_keys_are_never_on_the_plain_settings_allowlist() {
        let models_cmd = include_str!("models_cmd.rs");
        let start = models_cmd
            .find("const ALLOWED: &[&str] = &[")
            .expect("ALLOWED list");
        let end = start + models_cmd[start..].find("];").expect("ALLOWED end");
        let block = &models_cmd[start..end];
        assert!(
            !block.contains("modelSpeed"),
            "modelSpeed:* must never be writable via set_setting"
        );
    }
}
