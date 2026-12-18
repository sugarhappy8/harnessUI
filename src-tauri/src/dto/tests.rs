//! Unit tests for DTO wire compatibility and serialization contracts.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::load_settings::{GpuUse, ThinkingLimit};

use super::*;

/// The defaults for all models as 0.0.4 wrote them, field for field.
#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct LocalModelSettings004 {
    ctx: u32,
    backend: Option<String>,
    device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mmproj: Option<String>,
}

/// JSON saved by 0.0.4 reads in 0.0.5 with every new field at its default, and the
/// 0.0.4 command shape `{ctx, backend, device}` (e2e scripts) still works.
#[test]
fn json_from_0_0_4_reads() {
    let old = json!({"ctx": 16384, "backend": "vulkan", "device": "Vulkan1"});
    let s: LocalModelSettings = serde_json::from_value(old).unwrap();
    assert_eq!(
        s,
        LocalModelSettings {
            ctx: 16384,
            backend: Some("vulkan".into()),
            device: Some("Vulkan1".into()),
            ..LocalModelSettings::default()
        }
    );
    assert!(!s.context_auto && !s.save_memory && !s.keep_in_memory);
    assert!(!s.faster_replies, "0.5.0 D1: off until someone turns it on");
    assert_eq!(s.gpu, GpuUse::All);
    assert_eq!(s.thinking_limit, ThinkingLimit::NoLimit);
    assert_eq!(s.upgrade_note, None);
    let nulls: LocalModelSettings =
        serde_json::from_value(json!({"ctx": 8192, "backend": null, "device": null})).unwrap();
    assert_eq!(nulls, LocalModelSettings::default());
}

/// 0.5.0 D1: the defaults for all models saved by 0.4.1 (every field it had, none of the
/// new one) read with Faster replies off, whatever else they say; and one saved with it
/// on reads back on.
#[test]
fn json_from_0_4_1_reads_with_faster_replies_off() {
    let saved = json!({
        "ctx": 16384,
        "backend": "vulkan",
        "device": "Vulkan1",
        "contextAuto": true,
        "gpu": "fit",
        "saveMemory": true,
        "keepInMemory": true,
        "thinkingLimit": "short"
    });
    let s: LocalModelSettings = serde_json::from_value(saved).unwrap();
    assert_eq!(
        s,
        LocalModelSettings {
            ctx: 16384,
            backend: Some("vulkan".into()),
            device: Some("Vulkan1".into()),
            context_auto: true,
            gpu: GpuUse::Fit,
            save_memory: true,
            keep_in_memory: true,
            thinking_limit: ThinkingLimit::Short,
            faster_replies: false,
            ..LocalModelSettings::default()
        }
    );
    let on: LocalModelSettings = serde_json::from_value(
        json!({"ctx": 8192, "backend": null, "device": null, "fasterReplies": true}),
    )
    .unwrap();
    assert!(on.faster_replies);
    assert!(!LocalModelSettings::default().faster_replies);
}

/// JSON saved by 0.0.5 still reads in 0.0.4 (someone going back a version): the new
/// fields are ignored and the backend is kept.
#[test]
fn json_from_0_0_5_reads_in_0_0_4() {
    let new = LocalModelSettings {
        ctx: 32768,
        backend: Some("rocm".into()),
        device: Some("ROCm0".into()),
        context_auto: true,
        gpu: GpuUse::Fit,
        save_memory: true,
        keep_in_memory: true,
        thinking_limit: ThinkingLimit::Short,
        ..LocalModelSettings::default()
    };
    let v = serde_json::to_value(&new).unwrap();
    assert_eq!(
        v,
        json!({
            "ctx": 32768,
            "backend": "rocm",
            "device": "ROCm0",
            "contextAuto": true,
            "gpu": "fit",
            "saveMemory": true,
            "keepInMemory": true,
            "thinkingLimit": "short",
            "fasterReplies": false,
            "unloadAfterMinutes": 0
        })
    );
    let old: LocalModelSettings004 = serde_json::from_value(v).unwrap();
    assert_eq!(
        old,
        LocalModelSettings004 {
            ctx: 32768,
            backend: Some("rocm".into()),
            device: Some("ROCm0".into()),
            mmproj: None,
        }
    );
}

#[test]
fn a_compare_item_names_exactly_one_model() {
    let cases = [
        (
            json!({"catalogId": "sample-small"}),
            CompareItem::Catalog {
                catalog_id: "sample-small".into(),
            },
        ),
        (
            json!({"repo": "owner/name", "file": "a/b.gguf"}),
            CompareItem::Repo {
                repo: "owner/name".into(),
                file: "a/b.gguf".into(),
            },
        ),
        (
            json!({"installedPath": "/models/x.gguf"}),
            CompareItem::Installed {
                installed_path: "/models/x.gguf".into(),
            },
        ),
    ];
    for (v, item) in cases {
        assert_eq!(
            serde_json::from_value::<CompareItem>(v.clone()).unwrap(),
            item
        );
        assert_eq!(serde_json::to_value(&item).unwrap(), v);
    }
    for bad in [
        json!({}),
        json!({"repo": "owner/name"}),
        json!({"file": "a.gguf"}),
        json!({"catalogId": "x", "installedPath": "/m.gguf"}),
        json!({"catalogId": "x", "repo": "o/n", "file": "f.gguf"}),
        json!({"installedPath": "/m.gguf", "extra": 1}),
        json!({"catalog_id": "x"}),
        json!("x"),
    ] {
        assert!(
            serde_json::from_value::<CompareItem>(bad.clone()).is_err(),
            "{bad}"
        );
    }
}

/// Facts saved before 0.0.5 (without the expert fields) still read; the new fields are
/// camelCase.
#[test]
fn file_facts_expert_fields() {
    let saved = json!({
        "architecture": "sample", "parameters": 4000000000u64, "contextLength": 32768,
        "tools": true, "thinking": false, "vision": false, "moe": false,
        "quantization": "Q4_K_M"
    });
    let f: FileFacts = serde_json::from_value(saved).unwrap();
    assert_eq!(
        (f.expert_count, f.expert_used_count, f.active_parameters),
        (None, None, None)
    );
    let moe = FileFacts {
        moe: true,
        expert_count: Some(128),
        expert_used_count: Some(8),
        active_parameters: Some(3_000_000_000),
        ..f
    };
    let v = serde_json::to_value(&moe).unwrap();
    assert_eq!(v["expertCount"], json!(128));
    assert_eq!(v["expertUsedCount"], json!(8));
    assert_eq!(v["activeParameters"], json!(3_000_000_000u64));
}

#[test]
fn busy_snapshot_shape() {
    let b = ModelBusy {
        chat_turns: 1,
        model_checks: 0,
        other_apps: 2,
        paired_computers: 1,
    };
    assert!(!b.is_idle());
    assert!(ModelBusy::default().is_idle());
    assert_eq!(
        serde_json::to_value(b).unwrap(),
        json!({"chatTurns": 1, "modelChecks": 0, "otherApps": 2, "pairedComputers": 1})
    );
}

/// The new status fields have defaults that change nothing on screen.
#[test]
fn runtime_status_defaults() {
    let v = serde_json::to_value(RuntimeStatusDto::default()).unwrap();
    assert_eq!(v["loadStage"], json!(null));
    assert_eq!(v["adjustments"], json!([]));
    assert_eq!(v["ctxSource"], json!(null));
    assert_eq!(v["settingsChanged"], json!(false));
    assert_eq!(v["reloadWaiting"], json!(false));
    assert_eq!(v["waitingForStudio"], json!(false));
    assert_eq!(v["unloadedPath"], json!(null));
    assert_eq!(v["stage"], json!(null));
    assert_eq!(v["placement"], json!(null));
}
