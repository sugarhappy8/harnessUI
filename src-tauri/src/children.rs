//! Crash safety for child processes (ARCHITECTURE.md 4.1): a file of child PIDs swept
//! at the next start, and on macOS a reaper process that kills registered process
//! groups if the app dies. The reaper registers every child started through
//! `runtime::spawn` on its own once it is installed globally.

use std::path::Path;
use std::sync::Mutex;

use runtime::ChildRegistry;
use tauri::{AppHandle, Manager};

/// Hidden command-line flag that turns the app binary into the reaper.
pub const REAPER_FLAG: &str = "--internal-reaper";

pub struct Children {
    registry: Option<ChildRegistry>,
    /// The llama-server pid currently recorded in the registry.
    tracked: Mutex<Option<u32>>,
    /// 0.3.0 Voice: the voice engine's llama-server pid recorded in the registry. A slot of
    /// its own: recording or forgetting it never touches the chat model's pid, and the
    /// reverse.
    voice: Mutex<Option<u32>>,
    /// 0.4.0 speaking instead of typing: the dictation engine's llama-server pid, in a slot
    /// of its own beside the chat model's and the voice engine's.
    dictate: Mutex<Option<u32>>,
    /// 0.6.5 C1: the library embedding engine's llama-server pid.
    library_embed: Mutex<Option<u32>>,
    /// 0.6.5 C1.10: the library reranking engine's llama-server pid.
    library_rerank: Mutex<Option<u32>>,
}

impl Children {
    /// Sweeps children left by a crashed previous run, then starts the reaper.
    /// Must run inside the Tokio runtime (Tauri's setup hook does).
    pub fn init(app: &AppHandle) -> Self {
        let registry = app
            .path()
            .app_local_data_dir()
            .ok()
            .map(|d| {
                let _ = std::fs::create_dir_all(&d);
                d.join("children.json")
            })
            .map(ChildRegistry::open);
        if let Some(reg) = registry.as_ref() {
            let killed = reg.sweep_stale();
            if !killed.is_empty() {
                tracing::warn!(
                    ?killed,
                    "stopped child processes left over from a previous run"
                );
            }
        }
        #[cfg(unix)]
        match std::env::current_exe() {
            Ok(exe) => match runtime::ReaperClient::start(&exe, REAPER_FLAG) {
                Ok(client) => {
                    if client.install_global().is_err() {
                        tracing::warn!("a reaper was already installed");
                    }
                }
                Err(e) => tracing::warn!("could not start the reaper: {e}"),
            },
            Err(e) => tracing::warn!("could not find the app executable for the reaper: {e}"),
        }
        Self {
            registry,
            tracked: Mutex::new(None),
            voice: Mutex::new(None),
            dictate: Mutex::new(None),
            library_embed: Mutex::new(None),
            library_rerank: Mutex::new(None),
        }
    }

    /// Records `pid` in `slot` in place of the pid that slot recorded before. A pid another
    /// slot recorded stays in the registry.
    fn track_in(&self, slot: &Mutex<Option<u32>>, pid: u32, exe: &Path) {
        let Some(reg) = self.registry.as_ref() else {
            return;
        };
        if let Ok(mut held) = slot.lock() {
            if let Some(old) = held.take() {
                let _ = reg.unregister(old);
            }
            if reg.register(pid, exe).is_ok() {
                *held = Some(pid);
            }
        }
    }

    /// Forgets the pid `slot` recorded, when it is `pid`: a newer one recorded since stays.
    fn untrack_in(&self, slot: &Mutex<Option<u32>>, pid: u32) {
        let Some(reg) = self.registry.as_ref() else {
            return;
        };
        if let Ok(mut held) = slot.lock()
            && *held == Some(pid)
        {
            *held = None;
            let _ = reg.unregister(pid);
        }
    }
}

/// Records the running llama-server so a crashed app's successor can stop it.
pub fn track(app: &AppHandle, pid: u32, exe: &Path) {
    let Some(children) = app.try_state::<Children>() else {
        return;
    };
    let Some(reg) = children.registry.as_ref() else {
        return;
    };
    if let Ok(mut t) = children.tracked.lock() {
        if let Some(old) = t.take() {
            let _ = reg.unregister(old);
        }
        if reg.register(pid, exe).is_ok() {
            *t = Some(pid);
        }
    }
}

/// Forgets the llama-server once it has stopped.
pub fn untrack(app: &AppHandle) {
    let Some(children) = app.try_state::<Children>() else {
        return;
    };
    let Some(reg) = children.registry.as_ref() else {
        return;
    };
    if let Ok(mut t) = children.tracked.lock()
        && let Some(old) = t.take()
    {
        let _ = reg.unregister(old);
    }
}

/// 0.3.0 Voice: records the voice engine's running llama-server, in its own slot, so a
/// crashed app's successor can stop it too.
pub fn track_voice(app: &AppHandle, pid: u32, exe: &Path) {
    if let Some(children) = app.try_state::<Children>() {
        children.track_in(&children.voice, pid, exe);
    }
}

/// 0.3.0 Voice: forgets the voice engine's llama-server `pid` once it has stopped. A newer
/// one recorded since stays.
pub fn untrack_voice(app: &AppHandle, pid: u32) {
    if let Some(children) = app.try_state::<Children>() {
        children.untrack_in(&children.voice, pid);
    }
}

/// 0.4.0: records the dictation engine's running llama-server, in its own slot, so a
/// crashed app's successor can stop it too.
pub fn track_dictate(app: &AppHandle, pid: u32, exe: &Path) {
    if let Some(children) = app.try_state::<Children>() {
        children.track_in(&children.dictate, pid, exe);
    }
}

/// 0.4.0: forgets the dictation engine's llama-server `pid` once it has stopped. A newer one
/// recorded since stays.
pub fn untrack_dictate(app: &AppHandle, pid: u32) {
    if let Some(children) = app.try_state::<Children>() {
        children.untrack_in(&children.dictate, pid);
    }
}

/// 0.6.5 C1: records a library engine's running llama-server (embed or rerank) in its own slot.
pub fn track_library(
    app: &AppHandle,
    role: crate::library::engine::LibraryRole,
    pid: u32,
    exe: &Path,
) {
    if let Some(children) = app.try_state::<Children>() {
        let slot = match role {
            crate::library::engine::LibraryRole::Embed => &children.library_embed,
            crate::library::engine::LibraryRole::Rerank => &children.library_rerank,
        };
        children.track_in(slot, pid, exe);
    }
}

/// 0.6.5 C1: forgets a library engine's llama-server `pid` once it has stopped.
pub fn untrack_library(app: &AppHandle, role: crate::library::engine::LibraryRole, pid: u32) {
    if let Some(children) = app.try_state::<Children>() {
        let slot = match role {
            crate::library::engine::LibraryRole::Embed => &children.library_embed,
            crate::library::engine::LibraryRole::Rerank => &children.library_rerank,
        };
        children.untrack_in(slot, pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::test_support::Scratch;

    fn children(scratch: &Scratch) -> Children {
        Children {
            registry: Some(ChildRegistry::open(scratch.path().join("children.json"))),
            tracked: Mutex::new(None),
            voice: Mutex::new(None),
            dictate: Mutex::new(None),
            library_embed: Mutex::new(None),
            library_rerank: Mutex::new(None),
        }
    }

    fn recorded(children: &Children) -> Vec<u32> {
        let mut pids: Vec<u32> = children
            .registry
            .as_ref()
            .unwrap()
            .records()
            .iter()
            .map(|record| record.pid)
            .collect();
        pids.sort_unstable();
        pids
    }

    /// The chat model's server and the voice engine's are recorded side by side: a new one
    /// of either kind takes the place of its own kind only, and forgetting one leaves the
    /// other for the sweep after a crash.
    #[test]
    fn the_voice_engine_has_a_slot_of_its_own() {
        let scratch = Scratch::new();
        let exe = Path::new("llama-server");
        let c = children(&scratch);
        const CHAT: u32 = 4_000_001;
        const VOICE: u32 = 4_000_002;

        c.track_in(&c.tracked, CHAT, exe);
        c.track_in(&c.voice, VOICE, exe);
        assert_eq!(recorded(&c), [CHAT, VOICE]);

        // The voice engine starts again (another model, or after a crash).
        c.track_in(&c.voice, VOICE + 10, exe);
        assert_eq!(recorded(&c), [CHAT, VOICE + 10]);
        // The chat model is loaded again.
        c.track_in(&c.tracked, CHAT + 10, exe);
        assert_eq!(recorded(&c), [CHAT + 10, VOICE + 10]);

        // An older voice server reporting its end forgets nothing of the one running now.
        c.untrack_in(&c.voice, VOICE);
        assert_eq!(recorded(&c), [CHAT + 10, VOICE + 10]);
        c.untrack_in(&c.voice, VOICE + 10);
        assert_eq!(recorded(&c), [CHAT + 10]);
        c.track_in(&c.voice, VOICE + 20, exe);
        c.untrack_in(&c.tracked, CHAT + 10);
        assert_eq!(recorded(&c), [VOICE + 20]);

        // What is on disk is what a successor would sweep.
        let reopened = ChildRegistry::open(scratch.path().join("children.json"));
        assert_eq!(
            reopened.records().iter().map(|r| r.pid).collect::<Vec<_>>(),
            [VOICE + 20]
        );

        // 0.4.0: the dictation engine's server is a third, beside both.
        const DICTATE: u32 = 4_000_100;
        c.track_in(&c.tracked, CHAT, exe);
        c.track_in(&c.dictate, DICTATE, exe);
        assert_eq!(recorded(&c), [CHAT, VOICE + 20, DICTATE]);
        c.track_in(&c.dictate, DICTATE + 10, exe);
        assert_eq!(recorded(&c), [CHAT, VOICE + 20, DICTATE + 10]);
        c.untrack_in(&c.dictate, DICTATE);
        assert_eq!(recorded(&c), [CHAT, VOICE + 20, DICTATE + 10]);
        c.untrack_in(&c.voice, VOICE + 20);
        c.untrack_in(&c.tracked, CHAT);
        assert_eq!(recorded(&c), [DICTATE + 10]);
        c.untrack_in(&c.dictate, DICTATE + 10);
        assert_eq!(recorded(&c), Vec::<u32>::new());

        // 0.6.5 C1: library embed and rerank each have their own crash-registry slot.
        const LIB_EMBED: u32 = 4_000_200;
        const LIB_RERANK: u32 = 4_000_300;
        c.track_in(&c.tracked, CHAT, exe);
        c.track_in(&c.library_embed, LIB_EMBED, exe);
        c.track_in(&c.library_rerank, LIB_RERANK, exe);
        assert_eq!(recorded(&c), [CHAT, LIB_EMBED, LIB_RERANK]);
        c.untrack_in(&c.library_embed, LIB_EMBED);
        assert_eq!(recorded(&c), [CHAT, LIB_RERANK]);
        c.untrack_in(&c.library_rerank, LIB_RERANK);
        c.untrack_in(&c.tracked, CHAT);
        assert_eq!(recorded(&c), Vec::<u32>::new());
    }

    /// The chat model's own functions keep to the chat model's slot.
    #[test]
    fn the_chat_models_functions_never_touch_the_voice_slot() {
        // A checkout on Windows ends its lines in "\r\n".
        let source = include_str!("children.rs").replace("\r\n", "\n");
        for start in ["pub fn track(", "pub fn untrack("] {
            let body = &source[source.find(start).expect(start)..];
            let body = &body[..body.find("\n}\n").expect("the end of the function")];
            assert!(body.contains("children.tracked"), "{start}");
            assert!(!body.contains("voice"), "{start}");
            assert!(!body.contains("dictate"), "{start}");
            assert!(!body.contains("library_embed"), "{start}");
            assert!(!body.contains("library_rerank"), "{start}");
        }
        for (start, slot) in [
            ("pub fn track_voice(", "&children.voice"),
            ("pub fn untrack_voice(", "&children.voice"),
            ("pub fn track_dictate(", "&children.dictate"),
            ("pub fn untrack_dictate(", "&children.dictate"),
            ("pub fn track_library(", "&children.library_embed"),
            ("pub fn untrack_library(", "&children.library_embed"),
        ] {
            let body = &source[source.find(start).expect(start)..];
            let body = &body[..body.find("\n}\n").expect("the end of the function")];
            assert!(body.contains(slot), "{start}");
            assert!(!body.contains("children.tracked"), "{start}");
        }
    }
}
