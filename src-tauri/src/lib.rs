//! The app crate: Tauri setup, windows, commands.
//!
//! Everything with logic worth testing lives in the workspace crates under `crates/`.
//! This crate wires them to Tauri. See ARCHITECTURE.md section 5.

mod approvals;
mod artifacts;
mod attachments;
mod attention;
mod backup;
mod browser_cmd;
mod carry_over;
mod chat;
mod chat_export;
mod chat_fork;
// 0.7.0 D3.3-D3.5: saved chat KV cache snapshots on disk.
mod chat_memory;
mod checkpoints;
mod children;
mod commands;
mod computer_cmd;
mod connect;
mod context_cmd;
mod daily_copy;
mod diagnostics;
mod dictate;
mod disk;
mod downloads;
mod dto;
mod engine_speed;
mod error;
mod evals;
mod git_cmd;
mod gpu;
// 0.1.0: the graphics card, shared by the chat model and local Studio jobs.
mod gpu_lease;
mod hotkey;
mod hub;
// 0.6.5 D3.2: idle-unload timer for the local chat model.
mod idle;
// 0.4.0 A6: end one running command without stopping the turn.
mod kill;
mod library;
mod load_settings;
mod load_tracker;
mod logging;
mod mcp_cmd;
// 0.7.0 C19: OAuth 2.1 sign-in for hosted MCP servers.
mod mcp_oauth;
mod mcp_prompts;
// 0.7.0 C6: built-in chat tools for making pictures, video clips, and voice clips locally.
mod media_tools;
mod mentions;
mod mic_permission;
mod model_options;
mod model_speed;
mod models_cmd;
mod navigation;
// 0.0.6 item 6 (WP10d): "Where the model goes" and the usage line.
mod offload;
mod outputs;
mod outside_agent;
mod overlay;
mod packs_cmd;
mod permissions;
mod pinned;
mod projects;
mod providers;
// 0.8.5: Hands Free fast local-vision desktop autopilot and screen guide.
mod handsfree;
// 0.7.0 C15: Quick ask floating window and its narrowed command surface.
mod quickask;
mod quickask_cmd;
mod restore_rules;
mod reverse_cmd;
mod reverse_drop;
mod runtime_manager;
mod saved_prompts;
// 0.7.0 C14: scheduled tasks on local wall-clock time while the app is open.
mod schedule;
mod search_cmd;
mod set_aside;
mod settings;
mod share;
mod skills_cmd;
mod start_notice;
mod state;
// 0.5.0 A1.2: the system box when the chat database can't be opened at start-up.
mod startup_failure;
mod studio;
mod subagent;
mod task;
mod tool_catalog;
mod tool_select;
// 0.5.0 A7: the models whose server turned the tools of connected servers down.
mod tools_refused;
mod toolset;
mod turns;
mod updates;
mod usage_cmd;
// 0.3.0: Voice, speech from local voice models with its own llama-server.
mod voice;
// 0.6.5 E5: refusing loopback proxy and webview network sealing.
mod webview_net;
// 0.7.0 C15.2a: single webview window builder shared by start-up and lazy windows.
mod windows;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tauri::{Manager, RunEvent};

pub use attachments::{PICTURE_WORKER_FLAG, picture_worker_main};
pub use children::REAPER_FLAG;

/// Window labels. The capability files bind permissions to these labels.
pub const MAIN_WINDOW: &str = "main";
pub const OVERLAY_WINDOW: &str = "overlay";
/// The windows whose size and place are not remembered: the transparent, click-through ones
/// of computer use (0.4.0) and the Quick ask floating box (0.7.0).
const UNTRACKED_WINDOWS: &[&str] = &[
    OVERLAY_WINDOW,
    overlay::INDICATOR_WINDOW,
    quickask::QUICKASK_WINDOW,
    handsfree::HANDSFREE_WINDOW,
];

/// WebView2 switches. The first is wry's default (setting any arguments replaces it):
/// no Office UI, no PDF UI, no SmartScreen lookups. The others ask the runtime not to
/// run its crash reporter, so a renderer crash (whose dump holds chat text) is not
/// uploaded (ARCHITECTURE.md 13.6). wry 0.57 does not expose WebView2's
/// `IsCustomCrashReportingEnabled` option, which is the documented switch; see the
/// M0 notes in CHANGELOG.md.
#[cfg(any(windows, test))]
const WEBVIEW2_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-breakpad --disable-crash-reporter";

/// [0.6.5 E5.2] WebView2 browser arguments for every window. When the refusing proxy is
/// running on `port`, routes HTTP/HTTPS through `127.0.0.1:<port>` and disables non-proxied
/// WebRTC UDP so preview scripts cannot leak data. Every window receives the exact same
/// string because they share one WebView2 environment.
#[cfg(any(windows, test))]
fn webview2_args(port: Option<u16>) -> String {
    match port {
        Some(p) => format!(
            "{WEBVIEW2_ARGS} --proxy-server=http://127.0.0.1:{p} --force-webrtc-ip-handling-policy=disable_non_proxied_udp"
        ),
        None => WEBVIEW2_ARGS.to_string(),
    }
}

/// Debug-only environment variable used by `e2e/smoke_windows.py` to pass
/// `--remote-debugging-port` through WebView2's `AdditionalBrowserArguments` API.
/// WebView2 Runtime 150+ ignores `WEBVIEW2_*` environment variables in elevated processes
/// (such as GitHub Actions `windows-2025` runners). Never read in release builds.
#[cfg(any(all(windows, debug_assertions), test))]
const WINDOWS_SMOKE_CDP_PORT_ENV: &str = "HARNESSUI_WINDOWS_SMOKE_CDP_PORT";

#[cfg(any(windows, test))]
fn webview2_args_with_smoke_port(
    proxy_port: Option<u16>,
    smoke_port: Option<&str>,
    allow_smoke_port: bool,
) -> String {
    let base = webview2_args(proxy_port);
    if allow_smoke_port
        && let Some(port) = smoke_port
            .map(str::trim)
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|&p| p > 0)
    {
        return format!("{base} --remote-debugging-port={port}");
    }
    base
}

/// File name of the app database inside the app data folder.
const DATABASE_FILE: &str = "app.db";

/// 0.5.0 A1.1: how many copies made before a schema upgrade are kept (OD-5, safe default).
const UPGRADE_COPIES_KEPT: usize = 2;

/// 0.5.0 A1.1: the size of the database file and its write-ahead log, whose pages a copy
/// holds too; `None` when there is no database yet.
fn database_bytes(db_path: &Path) -> Option<u64> {
    let db = std::fs::metadata(db_path).ok()?.len();
    let mut wal = db_path.as_os_str().to_owned();
    wal.push("-wal");
    let wal = std::fs::metadata(wal).map_or(0, |m| m.len());
    Some(db.saturating_add(wal))
}

/// 0.5.0 A1.1: the copy to write before a schema upgrade, named `label` (OD-5, safe default:
/// only when the free disk space is at least twice the database's size, and the 2 newest
/// copies kept). The store writes it only if the database needs an upgrade.
fn upgrade_copy(
    db_bytes: Option<u64>,
    free_bytes: Option<u64>,
    label: String,
) -> Option<store::UpgradeCopy> {
    // No database yet, or an empty one: there is nothing to copy.
    let db_bytes = db_bytes.filter(|&bytes| bytes > 0)?;
    let needed = db_bytes.checked_mul(2);
    match free_bytes {
        Some(free) if needed.is_some_and(|needed| free >= needed) => Some(store::UpgradeCopy {
            label,
            keep: UPGRADE_COPIES_KEPT,
        }),
        Some(free) => {
            tracing::warn!(
                database_bytes = db_bytes,
                free_bytes = free,
                "less free disk space than twice the database's size: no copy is made if \
                 its schema needs an upgrade"
            );
            None
        }
        None => {
            tracing::warn!(
                "the free disk space could not be read: no copy is made if the database's \
                 schema needs an upgrade"
            );
            None
        }
    }
}

/// Starts the app. Called from `main.rs`.
pub fn run() {
    runtime::spawn::init_parent_error_mode();
    let context = tauri::generate_context!();
    let with_updater = updates::configured(context.config());
    let mut builder = tauri::Builder::default()
        // Must be registered first: a second launch focuses the existing window
        // instead of starting a second llama-server and a second database writer.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            match app.get_webview_window(MAIN_WINDOW) {
                Some(window) => {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
                // 0.5.0 A1.2: the start-up box is open (the database could not be opened);
                // it has no window to bring forward, and ending the app would close it.
                None if app
                    .try_state::<startup_failure::StartupFailed>()
                    .is_some() => {}
                // A copy without its main window is on its way out; make sure it goes, so
                // the next start is a fresh one.
                None => app.exit(0),
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        // 0.4.0: system notices and the main window's remembered place. Both are used from
        // Rust only; no capability gives the webview a command of either (attention.rs).
        .plugin(tauri_plugin_notification::init())
        // Size, position and maximized only: `create_windows` shows the window itself, and a
        // stored "hidden" must never keep the app invisible.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_denylist(UNTRACKED_WINDOWS)
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        )
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        // Artifact previews load from this scheme, into a sandboxed frame (artifacts.rs).
        .register_asynchronous_uri_scheme_protocol(artifacts::SCHEME, artifacts::serve)
        // 0.1.0: the files of each native drop on the main window, which Studio's prompt can
        // add as pictures (on Windows the webview's own drop carries none).
        .on_webview_event(studio::dropped::on_webview_event)
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            chat::list_chats,
            chat::count_chats,
            chat::create_chat,
            chat::get_chat,
            chat::rename_chat,
            chat::delete_chat,
            chat::set_chat_model,
            chat::set_system_prompt,
            chat::switch_branch,
            chat::send_message,
            chat::regenerate,
            chat::answer_with,
            chat::compare_differences,
            checkpoints::undo_reply_changes,
            chat::stop_generation,
            chat::running_turn,
            kill::kill_command,
            carry_over::continue_in_new_chat,
            chat_fork::fork_chat,
            attachments::get_attachment,
            mentions::search_mentions,
            mentions::resolve_mentions,
            models_cmd::runtime_status,
            models_cmd::list_backends,
            models_cmd::load_local_model,
            models_cmd::unload_model,
            models_cmd::list_model_options,
            models_cmd::get_local_model_settings,
            models_cmd::set_local_model_settings,
            models_cmd::run_diagnostics,
            logging::open_logs_folder,
            providers::list_providers,
            providers::save_provider,
            providers::delete_provider,
            providers::test_provider,
            tools_refused::tools_refused_models,
            tools_refused::tools_refusal_forget,
            search_cmd::get_search_settings,
            search_cmd::set_search_settings,
            search_cmd::set_search_key,
            search_cmd::clear_search_key,
            search_cmd::test_search,
            search_cmd::list_sources,
            models_cmd::get_setting,
            models_cmd::set_setting,
            hub::hardware_info,
            hub::hub_search,
            hub::hub_search_next,
            hub::hub_repo,
            hub::hub_file_checks,
            hub::hub_token_status,
            hub::hub_set_token,
            hub::hub_clear_token,
            hub::get_hf_endpoint,
            hub::set_hf_endpoint,
            hub::download_start,
            hub::download_catalog_entry,
            hub::download_pause,
            hub::download_resume,
            hub::download_cancel,
            hub::list_downloads,
            hub::list_installed_models,
            hub::import_model,
            hub::delete_model,
            hub::disk_usage,
            hub::set_models_dir,
            hub::first_run_info,
            hub::complete_first_run,
            hub::refresh_catalog,
            // [0.0.7 P2] An installed model's image file from its Hugging Face repository.
            hub::image_file::image_file_offer,
            hub::image_file::download_image_file,
            hub::image_file::forget_unreadable_image_file,
            packs_cmd::list_packs,
            packs_cmd::download_pack,
            packs_cmd::cancel_pack_download,
            packs_cmd::remove_pack,
            hotkey::stop_hotkey_status,
            hotkey::set_stop_hotkey,
            hotkey::quickask_settings,
            hotkey::set_quickask_hotkey,
            hotkey::set_quickask_include_copied,
            hotkey::quickask_open,
            quickask_cmd::quickask_opened_state,
            quickask_cmd::quickask_peek,
            quickask_cmd::quickask_ask,
            quickask_cmd::quickask_stop,
            quickask_cmd::quickask_continue,
            quickask_cmd::quickask_hide,
            handsfree::commands::handsfree_status,
            handsfree::commands::handsfree_request_permissions,
            handsfree::commands::handsfree_open,
            handsfree::commands::handsfree_close,
            handsfree::commands::handsfree_resize,
            handsfree::commands::handsfree_start_task,
            handsfree::commands::handsfree_steer,
            handsfree::commands::handsfree_pause,
            handsfree::commands::handsfree_resume,
            handsfree::commands::handsfree_next_guide,
            handsfree::commands::handsfree_stop,
            handsfree::commands::handsfree_confirm_action,
            handsfree::commands::handsfree_open_main,
            handsfree::commands::handsfree_list_vision_models,
            handsfree::commands::handsfree_load_vision_model,
            handsfree::commands::handsfree_prepare_voice,
            handsfree::commands::handsfree_install_voice,
            handsfree::commands::handsfree_voice_start,
            handsfree::commands::handsfree_voice_append,
            handsfree::commands::handsfree_voice_commit,
            handsfree::commands::handsfree_voice_cancel,
            handsfree::commands::handsfree_voice_transcribe,
            handsfree::commands::handsfree_speak,
            handsfree::commands::handsfree_speak_cancel,
            handsfree::commands::handsfree_settings,
            handsfree::commands::handsfree_set_settings,
            handsfree::commands::handsfree_set_hotkey,
            permissions::list_approved_folders,
            permissions::approve_folder,
            permissions::remove_approved_folder,
            permissions::set_chat_working_folder,
            permissions::list_audit,
            permissions::export_audit,
            permissions::get_audit_keep_days,
            permissions::set_audit_keep_days,
            permissions::erase_audit_history,
            disk::disk_overview,
            turns::resolve_approval,
            // [0.0.7 P6] The approval cards waiting, for a window that reloaded.
            turns::pending_approvals,
            approvals::get_approval_mode,
            approvals::set_approval_mode,
            approvals::get_allow_all_default,
            approvals::set_allow_all_default,
            approvals::get_chat_approval_mode,
            approvals::set_chat_approval_mode,
            approvals::get_default_approval_mode,
            approvals::set_default_approval_mode,
            mcp_cmd::list_mcp_servers,
            mcp_cmd::preview_mcp_config,
            mcp_cmd::add_mcp_servers,
            mcp_cmd::remove_mcp_server,
            mcp_cmd::set_mcp_server_enabled,
            mcp_cmd::restart_mcp_server,
            mcp_cmd::list_chat_tools,
            mcp_cmd::list_server_tools,
            mcp_cmd::list_tool_titles,
            mcp_cmd::set_chat_thinking,
            mcp_cmd::set_chat_thinking_level,
            mcp_cmd::set_chat_tools,
            mcp_cmd::set_mcp_tool_pref,
            mcp_cmd::clear_chat_grants,
            mcp_cmd::mcp_server_log,
            tool_select::get_tool_selection,
            tool_select::set_tool_selection,
            tool_select::tool_catalog_problems,
            skills_cmd::list_skills,
            skills_cmd::import_skill,
            skills_cmd::set_skill_enabled,
            skills_cmd::delete_skill,
            skills_cmd::get_skill_source,
            skills_cmd::validate_skill,
            skills_cmd::save_skill,
            skills_cmd::set_shared_skills,
            skills_cmd::open_skills_folder,
            skills_cmd::loaded_skills,
            skills_cmd::unload_skill,
            updates::update_status,
            updates::set_update_auto_check,
            updates::check_for_update,
            updates::install_update,
            overlay::overlay_stop,
            overlay::minimize_main_window,
            toolset::get_terminal_pass_through,
            toolset::set_terminal_pass_through,
            browser_cmd::browser_status,
            browser_cmd::set_browser_settings,
            browser_cmd::choose_browser_path,
            browser_cmd::download_agent_browser,
            browser_cmd::cancel_agent_browser_download,
            browser_cmd::remove_agent_browser,
            browser_cmd::set_chat_browser_keep_signins,
            browser_cmd::clear_browser_signins,
            computer_cmd::computer_status,
            computer_cmd::set_computer_profile,
            git_cmd::git_info,
            git_cmd::set_git_token,
            git_cmd::remove_git_token,
            git_cmd::set_git_identity,
            artifacts::list_artifacts,
            artifacts::get_artifact,
            artifacts::artifact_frame,
            artifacts::allow_artifact_scripts,
            artifacts::save_artifact_version,
            artifacts::rename_artifact,
            artifacts::delete_artifact,
            artifacts::export_artifact,
            artifacts::report_artifact_render,
            artifacts::artifact_isolation,
            artifacts::begin_artifact_check,
            artifacts::finish_artifact_check,
            artifacts::artifact_canary,
            outputs::get_tool_output,
            outputs::tool_output_for_call,
            pinned::list_pins,
            pinned::add_pin,
            pinned::edit_pin,
            pinned::remove_pin,
            pinned::move_pin,
            pinned::set_pin_scope,
            pinned::pin_message,
            context_cmd::inspect_context,
            task::get_task,
            task::edit_task,
            task::set_task_status,
            task::clear_task,
            evals::commands::get_model_profile,
            evals::commands::forget_model_profile,
            evals::commands::start_capability_check,
            evals::commands::cancel_eval,
            evals::commands::list_bench_tasks,
            evals::commands::start_benchmark,
            evals::commands::list_bench_runs,
            evals::commands::get_bench_run,
            models_cmd::model_load_info,
            models_cmd::set_model_load_settings,
            models_cmd::reset_model_load_settings,
            models_cmd::reload_local_model,
            models_cmd::cancel_pending_reload,
            models_cmd::model_busy,
            hub::catalog_list,
            hub::compare_facts,
            share::share_status,
            share::set_share_enabled,
            share::set_share_port,
            share::reveal_share_key,
            share::new_share_key,
            share::share_setup,
            outside_agent::coding_apps_status,
            outside_agent::find_coding_apps,
            // 0.0.6 item 5: Settings → Reverse engineering (rea, Kuna, Ghidra).
            reverse_cmd::reverse_status,
            reverse_cmd::reverse_download,
            reverse_cmd::reverse_cancel,
            reverse_cmd::reverse_discard_partial,
            reverse_cmd::reverse_remove,
            reverse_cmd::reverse_set_decompiler,
            reverse_cmd::reverse_clear_cache,
            reverse_cmd::reverse_install_apple_tools,
            // 0.0.6 item 5: a program file dropped on the message box (WP9h).
            reverse_drop::reverse_dropped,
            // 0.0.6 item 6 (WP10d): llama.cpp's measurement and the usage line.
            models_cmd::offload_measure,
            usage_cmd::usage_now,
            // 0.1.0: Studio.
            studio::commands::studio_models,
            studio::commands::studio_refresh_models,
            studio::commands::studio_model_price,
            studio::commands::studio_estimate,
            studio::commands::studio_preview,
            studio::commands::studio_runs,
            studio::commands::studio_live,
            studio::commands::studio_output_bytes,
            studio::commands::studio_ref_bytes,
            studio::commands::studio_usage,
            studio::commands::studio_get_prefs,
            studio::commands::studio_start,
            studio::commands::studio_cancel,
            studio::commands::studio_fetch_anyway,
            studio::commands::studio_save_thumb,
            studio::commands::studio_star,
            studio::commands::studio_delete,
            studio::commands::studio_delete_unfinished,
            studio::commands::studio_export,
            studio::commands::studio_show_in_folder,
            studio::commands::studio_open_folder,
            studio::commands::studio_add_ref,
            studio::commands::studio_add_media_ref,
            studio::commands::studio_add_dropped,
            studio::commands::studio_ref_from_output,
            studio::commands::studio_media_ref_from_output,
            studio::commands::studio_output_for_chat,
            studio::commands::studio_set_prefs,
            studio::commands::studio_answer_unload,
            studio::commands::studio_quit_now,
            studio::engine_cmd::studio_engine_status,
            studio::engine_cmd::studio_engine_download,
            studio::engine_cmd::studio_engine_cancel,
            studio::engine_cmd::studio_engine_remove,
            studio::local_cmd::studio_local_models,
            studio::local_cmd::this_computer,
            studio::local_cmd::studio_local_search,
            studio::local_cmd::studio_local_repo,
            studio::setup_cmd::studio_setup_plan,
            studio::local_cmd::studio_local_fit,
            studio::local_cmd::studio_local_download,
            studio::local_cmd::studio_local_download_file,
            studio::local_cmd::studio_local_delete,
            studio::local_cmd::studio_import_inspect,
            studio::local_cmd::studio_import_model,
            studio::local_cmd::studio_accept_local_notice,
            studio::setup_cmd::studio_model_files,
            studio::setup_cmd::studio_set_model_files,
            studio::loras::studio_loras,
            studio::loras::studio_lora_download,
            studio::loras::studio_lora_import,
            studio::loras::studio_lora_delete,
            // 0.3.0: Voice.
            voice::commands::voice_engine_status,
            voice::commands::voice_engine_stop,
            voice::commands::voice_prefs,
            voice::commands::voice_set_prefs,
            voice::voices::voice_consent,
            voice::voices::voice_voices,
            voice::voices::voice_reference_analyze,
            voice::voices::voice_reference_preview,
            voice::voices::voice_reference_measure,
            voice::voices::voice_reference_forget,
            voice::voices::voice_create_voice,
            voice::voices::voice_rename_voice,
            voice::voices::voice_delete_voice,
            voice::voices::voice_voice_reference,
            voice::commands::voice_clip_start,
            voice::commands::voice_clip_cancel,
            voice::commands::voice_clips,
            voice::commands::voice_clip_delete,
            voice::commands::voice_clip_bytes,
            voice::commands::voice_clip_piece_bytes,
            voice::commands::voice_clip_save_as,
            voice::commands::voice_speak,
            voice::commands::voice_speak_cancel,
            voice::commands::voice_folder_owner,
            voice::commands::voice_use_folder_here,
            voice::commands::voice_book_open,
            voice::commands::voice_books,
            voice::commands::voice_book_update,
            voice::commands::voice_book_start,
            voice::commands::voice_book_pause,
            voice::commands::voice_book_resume,
            voice::commands::voice_book_delete,
            voice::commands::voice_book_export,
            voice::models::voice_models,
            voice::models::voice_download_suggested,
            voice::models::voice_model_prepare,
            voice::models::voice_model_delete,
            voice::search::voice_search,
            voice::search::voice_repo,
            voice::search::voice_download_repo,
            voice::import::voice_inspect_files,
            voice::import::voice_add_files,
            dictate::commands::dictate_status,
            dictate::commands::dictate_download,
            dictate::commands::dictate_remove,
            dictate::commands::dictate_transcribe,
            dictate::commands::dictate_cancel,
            dictate::commands::dictate_live_start,
            dictate::commands::dictate_live_append,
            dictate::commands::dictate_live_commit,
            dictate::commands::dictate_live_cancel,
            dictate::commands::dictate_transcribe_file,
            dictate::commands::dictate_save_transcript,
            dictate::commands::dictate_hold_quit,
            dictate::commands::dictate_quit_now,
            hub::speedup_file::download_speedup_file,
            hub::speedup_file::forget_unreadable_speedup_file,
            engine_speed::test_engine_speeds,
            engine_speed::stop_engine_speed_test,
            chat_export::export_chat,
            chat_export::export_chat_html,
            chat_export::export_all_chats,
            chat_export::open_export_in_browser,
            commands::list_network_contacts,
            // 0.6.0: Connect Part 1 (LAN pairing & encrypted sharing).
            connect::commands::connect_status,
            connect::commands::set_connect_sharing,
            connect::commands::set_connect_name,
            connect::commands::set_connect_options,
            connect::commands::set_connect_relay,
            connect::commands::connect_pair_open,
            connect::commands::connect_pair_cancel,
            connect::commands::connect_pair_answer,
            connect::commands::connect_pair_list_nearby,
            connect::commands::connect_pair_with_code,
            connect::commands::connect_pair_with_qr,
            connect::commands::connect_scan_begin,
            connect::commands::connect_scan_frame,
            connect::commands::connect_scan_end,
            connect::commands::connect_remove,
            connect::commands::connect_set_device_allowed,
            connect::commands::connect_stop_now,
            connect::commands::connect_load_on,
            connect::commands::connect_list_engines,
            connect::commands::connect_clear_rpc_cache,
            // 0.6.5 Wave 1: pinned chats and start notices.
            chat::set_chat_pinned,
            // 1.1.0 V1: archived chats, and what the models have written.
            chat::set_chat_archived,
            chat::chat_usage_stats,
            start_notice::take_start_notices,
            // 0.6.5 Wave 2: full backup & restore, reply redo & diff.
            backup::format::backup_inspect,
            backup::write::backup_overview,
            backup::write::backup_create,
            backup::restore::backup_restore,
            checkpoints::redo_reply_changes,
            checkpoints::reply_change_diff,
            saved_prompts::list_saved_prompts,
            saved_prompts::save_saved_prompt,
            saved_prompts::delete_saved_prompt,
            saved_prompts::restore_starter_prompts,
            saved_prompts::list_prompt_tools,
            saved_prompts::start_chat_with_prompt,
            mcp_prompts::list_mcp_prompts,
            mcp_prompts::preview_mcp_prompt,
            mcp_prompts::list_mcp_resources,
            mcp_prompts::preview_mcp_resource,
            projects::list_projects,
            projects::create_project,
            projects::update_project,
            projects::delete_project,
            projects::set_chat_project,
            projects::approve_project_folder,
            projects::remove_project_folder,
            mcp_cmd::list_project_tools,
            mcp_cmd::set_project_tools,
            // 0.6.5 Wave 4: Ask my folder (C1) & project libraries (C3.9).
            library::commands::library_status,
            library::commands::library_rescan,
            library::commands::library_set_paused,
            library::folders::library_add_folder,
            library::folders::library_remove_folder,
            library::folders::library_files,
            library::folders::library_delete_index,
            library::libraries::library_create,
            library::libraries::library_delete,
            library::open::library_open_file,
            library::open::library_show_in_folder,
            library::open::library_model_download,
            library::open::library_model_remove,
            // 0.6.5 Wave 5: idle model unload (D3.2) and incremental long chats (D6.2).
            models_cmd::keep_chat_model_awake,
            chat::get_messages_after,
            // 0.6.5 Wave 6: confinement (E3), sealed previews (E5), and Retina clicks (E9).
            toolset::get_terminal_confinement,
            toolset::set_terminal_unconfined,
            webview_net::preview_network_status,
            computer_cmd::test_clicks,
            // 0.7.0 C14: scheduled tasks.
            schedule::schedules_list,
            schedule::schedule_save,
            schedule::schedule_delete,
            schedule::schedule_set_paused,
            schedule::schedule_runs,
            schedule::schedule_run_now,
            // 0.7.0 D3.3-D3.5: saved chat KV cache snapshots on disk.
            chat_memory::chat_memory_status,
            chat_memory::set_chat_memory_enabled,
            chat_memory::clear_chat_memory,
            // 0.7.0 C19: MCP OAuth 2.1 sign-in.
            mcp_oauth::mcp_sign_in,
            mcp_oauth::mcp_cancel_sign_in,
            mcp_oauth::mcp_sign_out,
            // 0.7.0 C6 & C9: Studio live preview, upscalers, and chat media lookup.
            studio::commands::studio_run,
            studio::commands::studio_run_preview,
            studio::upscalers::studio_upscalers,
            studio::upscalers::studio_upscaler_download,
            studio::upscalers::studio_upscaler_delete,
            studio::upscalers::studio_upscale,
            // 0.8.0: Studio Remix workbench projects, ingredients, and SceneBuilder timeline.
            studio::remix::studio_remix_list_projects,
            studio::remix::studio_remix_create_project,
            studio::remix::studio_remix_update_project,
            studio::remix::studio_remix_delete_project,
            studio::remix::studio_remix_add_ingredient,
            studio::remix::studio_remix_update_ingredient,
            studio::remix::studio_remix_delete_ingredient,
            studio::remix::studio_remix_add_clip,
            studio::remix::studio_remix_update_clip,
            studio::remix::studio_remix_reorder_clips,
            studio::remix::studio_remix_remove_clip,
            studio::remix::studio_remix_export_scene,
            voice::commands::voice_clip,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            logging::init(&handle);
            tracing::info!(version = %app.package_info().version, "starting");
            // The local (non-roaming) folder: SQLite's WAL mode does not work on the
            // network shares roaming profiles are often redirected to (ARCHITECTURE.md 12).
            let data_dir = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            // 0.6.5 A1.6: consume previous crash marker and install scrubbed panic hook
            // before opening the database or starting background work.
            let prev_crash = logging::take_previous_crash(&data_dir);
            app.manage(logging::PreviousCrash::new(prev_crash));
            if let Ok(log_dir) = app.path().app_log_dir() {
                logging::install_panic_hook(
                    log_dir,
                    data_dir.clone(),
                    app.package_info().version.to_string(),
                );
            }
            app.manage(start_notice::DbProblem::default());
            app.manage(backup::BackupState::default());
            // 0.6.5 A1.5b: finish any interrupted database recovery before opening app.db.
            // One that fails opens nothing: app.db may be aside, and an empty one would take its
            // place.
            if let Err(e) = startup_failure::finish_recovery(&data_dir, DATABASE_FILE) {
                tracing::error!("could not finish database recovery: {e}");
                app.manage(startup_failure::StartupFailed);
                startup_failure::show(
                    app.handle(),
                    startup_failure::Kind::CannotOpen,
                    data_dir,
                    DATABASE_FILE,
                );
                return Ok(());
            }
            // 0.6.5 C2.5e: open keychain handle before Store::open_with so any staged
            // restore can clear planned keys and swap app.db before SQLite touches it.
            let secrets: Arc<dyn store::secrets::SecretStore> =
                Arc::from(store::secrets::platform_default(&app.config().identifier));
            match backup::apply::apply_pending_restore(&data_dir, DATABASE_FILE, secrets.as_ref()) {
                backup::apply::Applied::None => {}
                backup::apply::Applied::Applied => {
                    tracing::info!("pending backup restore applied at startup");
                }
                backup::apply::Applied::Dropped => {
                    tracing::warn!("pending backup restore was dropped; current database kept");
                }
                backup::apply::Applied::Partial => {
                    tracing::warn!(
                        "pending backup restore completed partially; leftover files preserved"
                    );
                }
            }
            // The reaper client needs a Tokio context.
            let children =
                tauri::async_runtime::block_on(async { children::Children::init(&handle) });
            app.manage(children);

            let db_path = data_dir.join(DATABASE_FILE);
            // 0.5.0 A1.1 & 0.6.5 E2.4: copy before upgrade + disk-space probe for compaction.
            let options = store::OpenOptions {
                copy_before_upgrade: upgrade_copy(
                    database_bytes(&db_path),
                    reverse::diskspace::free_bytes(&data_dir),
                    app.package_info().version.to_string(),
                ),
                free_bytes: Some(Arc::new(|p: &Path| reverse::diskspace::free_bytes(p))),
            };
            // 0.5.0 A1.2 & 0.6.5 A1.5b: when the database can't be opened, a system box says
            // so (offering recovery from a copy or starting fresh when damaged).
            let store =
                match tauri::async_runtime::block_on(store::Store::open_with(&db_path, options)) {
                    Ok(store) => store,
                    Err(e) => {
                        tracing::error!("could not open the database: {e}");
                        app.manage(startup_failure::StartupFailed);
                        startup_failure::show(
                            app.handle(),
                            startup_failure::classify(&e),
                            data_dir,
                            DATABASE_FILE,
                        );
                        return Ok(());
                    }
                };
            let runtime = Arc::new(runtime_manager::RuntimeManager::new(
                handle.clone(),
                runtime_manager::layout(&handle),
            ));
            let model_busy: Arc<state::BusyCounter> = Default::default();
            // 0.6.5 D3.2: seed idle-unload minutes from saved LocalModelSettings and tick once
            // a minute so an unused local chat model frees the graphics card.
            {
                let saved_local =
                    tauri::async_runtime::block_on(load_settings::read_defaults(&store)).settings;
                runtime.set_idle_minutes(saved_local.unload_after_minutes);
                let rt = runtime.clone();
                let busy = model_busy.clone();
                tauri::async_runtime::spawn(async move {
                    let mut ticker = tokio::time::interval(Duration::from_secs(60));
                    ticker.tick().await;
                    loop {
                        ticker.tick().await;
                        rt.tick_idle(&busy).await;
                    }
                });
            }
            // 0.1.0: one graphics-card tenant at a time, the chat model or a local Studio
            // job; a chat load waits while a job holds the card.
            let lease = gpu_lease::GpuLease::new(Arc::new(gpu_lease::RuntimeChat {
                runtime: runtime.clone(),
                busy: model_busy.clone(),
            }));
            app.manage(lease.clone());
            runtime.set_studio_gate(lease.clone());
            // 0.1.0: the Studio engine's runs on this computer. The count of its processes
            // is shared with the engine's download and Remove, which never replace or delete
            // the folder a process runs from.
            let local_provider = Arc::new(studio::local::LocalMediaProvider::new(
                store.clone(),
                Arc::new(studio::local::AppGenCatalog(handle.clone())),
                {
                    let handle = handle.clone();
                    Arc::new(move || studio::engine_cmd::current_engine(&handle))
                },
                Arc::new(studio::local::AppModelsFolder(handle.clone())),
            ));
            app.manage(local_provider.engine_use());
            // 0.1.0: Studio's runs, holding Settings → Studio as saved.
            let studio = Arc::new(studio::manager::StudioManager::new(
                studio::manager::StudioDeps {
                    store: store.clone(),
                    providers: Arc::new(studio::deps::StoreProviders {
                        store: store.clone(),
                        secrets: secrets.clone(),
                    }),
                    sink: Arc::new(studio::deps::AppSink(handle.clone())),
                    fetch: Arc::new(studio::deps::GuardedFetch(
                        search::Fetcher::new(format!(
                            "{}/{}",
                            app.package_info().name,
                            app.package_info().version
                        ))
                        .with_reason(net::Reason::Studio)
                        .with_timeout(Duration::from_secs(600)),
                    )),
                    clock: Arc::new(studio::deps::SystemClock),
                    default_gallery: studio::gallery::Gallery::default_root(
                        &app.path()
                            .home_dir()
                            .unwrap_or_else(|_| std::path::PathBuf::from(".")),
                        &app.package_info().name,
                    ),
                    thumbs: Some(attachments::PictureWorker::thumbs()),
                    limits: agent::media::MediaLimits::default(),
                    poll: studio::manager::PollPlan::default(),
                    // Runs on this computer: the installed models with the engine found now
                    // (looked for again after a download), the one lease the chat loads ask
                    // too, and this computer's hardware.
                    local: Some(studio::deps::LocalLane {
                        provider: local_provider,
                        lease: Arc::new(studio::deps::AppLease(lease.clone())),
                        hardware: Arc::new(studio::deps::AppHardware(handle.clone())),
                    }),
                },
                tauri::async_runtime::block_on(studio::prefs::load(&store)),
            ));
            app.manage(studio.clone());
            // 0.2.0: the headers of the Hugging Face files Studio read, and each repo's verdict.
            app.manage(Arc::new(studio::detect::DetectService::new()));
            // 0.3.0: the voice engine (its server starts at its first use), with how long it
            // stays loaded and where it runs as Voice's settings have them saved.
            let voice_engine =
                voice::engine::VoiceEngine::new(voice::engine::app_deps(handle.clone()));
            voice_engine.set_prefs(&tauri::async_runtime::block_on(voice::prefs::load(&store)));
            // 0.3.0: clips, made one at a time by the voice engine, and read aloud. A clip the
            // app closed on while it was being made is marked as failed first.
            let voice_folder = voice::prefs::app_default_folder(&handle);
            let started = std::time::SystemTime::now();
            if let Err(e) = tauri::async_runtime::block_on(voice::clips::repair(&store)) {
                tracing::warn!("clips the app closed on could not be marked as failed: {e}");
            }
            // 0.6.5 A1.5c: when the database was just replaced, sweeps run in set-aside mode
            // and clear the marker once both Voice and Studio sweeps finish.
            let replaced_marker = set_aside::read_replaced(&data_dir);
            let sweep_mode = replaced_marker
                .as_ref()
                .map_or(set_aside::SweepMode::Delete, |m| m.sweep_mode());
            let sweeps_left = Arc::new(std::sync::atomic::AtomicUsize::new(2));
            let finish_sweep = |sweeps_left: &Arc<std::sync::atomic::AtomicUsize>,
                                clear_dir: &Option<std::path::PathBuf>| {
                if sweeps_left.fetch_sub(1, std::sync::atomic::Ordering::SeqCst) == 1
                    && let Some(dir) = clear_dir
                {
                    set_aside::clear_replaced(dir);
                }
            };
            let clear_replaced_dir = replaced_marker.map(|_| data_dir.clone());
            // The Voice folder's files are swept off the start (Task RW3), as its disk may be
            // slow or not there: the files of clips left half written or that no clip owns,
            // and a voice's folder the app closed on before its row was saved.
            {
                let (store, folder, mode, sweeps_left, clear_dir) = (
                    store.clone(),
                    voice_folder.clone(),
                    sweep_mode.clone(),
                    sweeps_left.clone(),
                    clear_replaced_dir.clone(),
                );
                tauri::async_runtime::spawn(async move {
                    // Sweeps that do not run (another copy's folder, or a drive not connected)
                    // keep the marker, so the next start still sets files aside.
                    let Some(mode) =
                        voice::owner::sweep_mode_at_start(&store, &folder, &mode).await
                    else {
                        return;
                    };
                    let clips =
                        voice::clips::sweep_with_mode(&store, &folder, started, &mode).await;
                    voice::voices::sweep_orphans_with_mode(&store, &folder, &mode).await;
                    match clips {
                        Ok(_) => finish_sweep(&sweeps_left, &clear_dir),
                        Err(e) => tracing::warn!(
                            "the Voice folder's clip files could not be swept: {e}"
                        ),
                    }
                });
            }
            // 0.6.5 A1.5c: prune checkpoints.set-aside-* folders older than 30 days.
            {
                let cp_dir = data_dir.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    set_aside::remove_old_checkpoint_copies(
                        &cp_dir,
                        jiff::Timestamp::now().as_millisecond(),
                    );
                });
            }
            // 0.6.5 A1.5a: rolling daily copies of app.db in <data>/backups/.
            daily_copy::start(handle.clone(), store.clone(), data_dir.clone(), db_path.clone());
            // 0.7.0 E2.6: prune audit log rows older than the configured retention period.
            permissions::start_audit_retention_task(store.clone());
            // So does a send's file the app closed on before it was given its name (Task RW2),
            // off this thread: the attachments folder holds every attached file.
            if let Ok(attached) = attachments::store_dir(&handle) {
                tauri::async_runtime::spawn_blocking(move || {
                    attachments::sweep_temporary(&attached, std::time::SystemTime::now())
                });
            }
            app.manage(voice::clips::Clips::new(voice::clips::ClipDeps {
                store: store.clone(),
                speaker: voice_engine.clone(),
                sink: Arc::new(voice::clips::AppClipSink(handle.clone())),
                default_folder: voice_folder.clone(),
            }));
            let app_exe = std::env::current_exe().unwrap_or_default();
            let books = voice::books::Books::new(voice::books::BookDeps {
                store: store.clone(),
                speaker: voice_engine.clone(),
                sink: Arc::new(voice::books::AppBookSink(handle.clone())),
                default_folder: voice_folder.clone(),
                app_exe,
            });
            if let Err(e) = tauri::async_runtime::block_on(books.repair()) {
                tracing::warn!("interrupted audiobooks could not be marked as paused: {e}");
            }
            let of_books = Arc::clone(&books);
            tauri::async_runtime::spawn(async move {
                if let Err(e) = of_books.drop_lost_chapters().await {
                    tracing::warn!("the audiobooks' files could not be looked for: {e}");
                }
            });
            app.manage(books);
            app.manage(Arc::new(voice::speak::Reading::new(
                store.clone(),
                voice_engine.clone(),
                voice_folder,
            )));
            app.manage(voice_engine);
            // 0.4.0: speaking instead of typing: the dictation engine, started on first use.
            app.manage(Arc::new(dictate::engine::DictateEngine::new(
                dictate::engine::app_deps(handle.clone()),
            )));
            app.manage(dictate::transcribe::Cancels::default());
            app.manage(dictate::live::LiveSessions::default());
            app.manage(dictate::quit::QuitHold::default());
            app.manage(engine_speed::EngineSpeedRunner::default());
            let skills = Arc::new(tools::SkillsServer::new());
            let pass_through: Vec<String> =
                tauri::async_runtime::block_on(store.get_setting(toolset::TERMINAL_PASS_THROUGH))
                    .ok()
                    .flatten()
                    .unwrap_or_default();
            let unconfined: bool =
                tauri::async_runtime::block_on(store.get_setting(toolset::TERMINAL_UNCONFINED))
                    .ok()
                    .flatten()
                    .unwrap_or(false);
            let identity: git_cmd::GitIdentity =
                tauri::async_runtime::block_on(store.get_setting(git_cmd::IDENTITY))
                    .ok()
                    .flatten()
                    .unwrap_or_default();
            // 0.4.0 B1: the copies kept before a reply changes a file. Old ones are removed
            // off the start (by age and size, and those of chats that are gone).
            let checkpoints = tools::Checkpoints::new(data_dir.join("checkpoints"));
            {
                let (store, cp) = (store.clone(), checkpoints.clone());
                tauri::async_runtime::spawn(async move {
                    let live: Option<std::collections::HashSet<i64>> = store
                        .list_chats(store::ListChats {
                            include_archived: true,
                            ..Default::default()
                        })
                        .await
                        .ok()
                        .map(|rows| rows.into_iter().map(|c| c.id.0).collect());
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        cp.prune(
                            tools::checkpoint::now_ms(),
                            tools::checkpoint::KEEP_MS,
                            tools::checkpoint::MAX_TOTAL_BYTES,
                            live.as_ref(),
                        )
                    })
                    .await;
                });
            }
            let host = tauri::async_runtime::block_on(toolset::build_host(
                &handle,
                store.clone(),
                secrets.clone(),
                skills.clone(),
                pass_through,
                unconfined,
                identity,
                checkpoints.clone(),
            ));
            app.manage(mcp_oauth::McpOAuthFlows::default());
            let browser = tauri::async_runtime::block_on(browser_cmd::build(&handle, &store));
            host.add_builtin(browser.clone());
            app.manage(browser_cmd::BrowserHandle(browser));
            let computer = computer_cmd::build(&handle);
            if let Some(server) = &computer {
                host.add_builtin(server.clone());
            }
            app.manage(computer_cmd::ComputerHandle(computer));
            app.manage(state::AppState {
                store,
                secrets,
                runtime,
                generation: state::Generation::default(),
                host: host.clone(),
                skills,
                grants: Default::default(),
                model_busy,
                offload: Default::default(),
                usage: Default::default(),
                checkpoints,
                tools_refused: Default::default(),
                mcp_previews: Default::default(),
            });
            app.manage(turns::PendingApprovals::default());
            app.manage(attention::Attention::default());
            app.manage(kill::CallKills::default());
            app.manage(handsfree::HandsFreeManager::default());
            // 0.3.0 Task RW3: a voice model's files recorded relative to the models folder are
            // recorded whole (the database only), so a change of the folder strands no model.
            {
                let state = handle.state::<state::AppState>();
                let models_dir = tauri::async_runtime::block_on(hub::models_dir(&handle));
                if let Err(e) = tauri::async_runtime::block_on(voice::models::pin_file_paths(
                    &state.store,
                    &models_dir,
                )) {
                    tracing::warn!(code = %e.code, "voice models' files stay recorded as they were");
                }
            }
            // 0.0.6 item 5: the decompiler chosen in Settings → Reverse engineering.
            reverse_cmd::load_saved_choice(&handle);
            // 0.0.5: sharing the loaded model with other apps; listens again only if the
            // user left it on.
            let sharing = share::Sharing::default();
            let peer_shared = {
                let state = handle.state::<state::AppState>();
                sharing
                    .peer_shared(&share::Env::from_state(&state))
                    .map_err(|e| std::io::Error::other(format!("connect peer proxy init: {e}")))?
            };
            app.manage(sharing);
            share::start_saved(&handle);
            // 0.6.0: Connect Part 1 (LAN pairing and encrypted sharing between own computers).
            {
                let state = handle.state::<state::AppState>();
                let connect = connect::ConnectState::for_app(
                    handle.clone(),
                    state.store.clone(),
                    state.secrets.clone(),
                    peer_shared,
                    state.model_busy.clone(),
                );
                app.manage(connect.clone());
                tauri::async_runtime::spawn(async move {
                    connect.start_saved().await;
                });
            }
            // 0.6.5 Wave 4: Ask my folder (C1) — library engines, background queue, hybrid search,
            // and built-in `library` tool server.
            {
                let state = handle.state::<state::AppState>();
                // Infallible: manages LibraryEngines, Queue, and LibraryRuntime on `app`.
                let _ = library::commands::init_library(&handle, &state);
            }
            // 0.0.5: the coding apps found when the user last turned that group on.
            {
                let handle = handle.clone();
                tauri::async_runtime::spawn(
                    async move { outside_agent::register_saved(&handle).await },
                );
            }
            // "Allow all in every chat", if the user switched it on (a saved setting).
            approvals::load_default(&handle);
            // Before the automatic check below, which records what it finds here.
            app.manage(updates::Updates::default());
            toolset::forward_events(handle.clone(), host);
            {
                let handle = handle.clone();
                tauri::async_runtime::spawn(async move {
                    toolset::reload_skills(&handle).await;
                    toolset::start_saved_servers(&handle).await;
                    // Never returns: checks now, then every six hours (when turned on).
                    updates::check_regularly(handle.clone()).await;
                });
            }
            app.manage(packs_cmd::PackDownloads::default());
            // 0.1.0: the Studio engine's Windows pack, one download at a time.
            app.manage(studio::engine_cmd::EngineDownloads::default());
            app.manage(studio::dropped::DroppedFiles::default());
            app.manage(hotkey::Hotkey::default());
            {
                let handle = handle.clone();
                tauri::async_runtime::spawn(async move { hotkey::init(&handle).await });
            }
            // 0.7.0 C14: start the wall-clock task scheduler loop.
            schedule::start(handle.clone());
            // 0.7.0 D3.4: manage saved chat KV cache coordination state.
            app.manage(chat_memory::ChatMemoryState::default());
            let downloads = Arc::new(downloads::DownloadManager::default());
            app.manage(downloads.clone());
            {
                let handle = handle.clone();
                tauri::async_runtime::spawn(
                    async move { downloads.resume_interrupted(&handle).await },
                );
            }
            // 0.2.0: the files replaced picture or video models used, kept back while a run
            // held them, removed now that nothing needs them. No run from before this start
            // holds one: each run reads its model's files when it starts.
            {
                let handle = handle.clone();
                let started = std::time::SystemTime::now();
                tauri::async_runtime::spawn(async move {
                    let store = handle.state::<state::AppState>().store.clone();
                    let models_dir = hub::models_dir(&handle).await;
                    // And the copies imports left when the app stopped while they were made.
                    let models = models_dir.clone();
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        studio::import::remove_cut_off_copies(&models, started)
                    })
                    .await;
                    let none = |_: &str| false;
                    if let Err(e) =
                        studio::local_models::remove_kept_files(&store, &models_dir, &none, None)
                            .await
                    {
                        tracing::warn!(code = %e.code, "the files kept back were not removed");
                    }
                });
            }
            // 0.1.0 & 0.6.5 A1.5c: the Studio runs the app left unfinished, and yesterday's
            // spending stubs (using set-aside mode when the database was just replaced).
            tauri::async_runtime::spawn(async move {
                studio.resume_interrupted_with_mode(&sweep_mode).await;
                finish_sweep(&sweeps_left, &clear_replaced_dir);
            });
            // 0.6.5 E5: start the refusing loopback proxy before any webview window is built.
            let webview_net = webview_net::WebviewNet::start();
            app.manage(webview_net.clone());
            create_windows(app, &webview_net)?;
            #[cfg(debug_assertions)]
            if std::env::var_os("HARNESS_TEST_CRASH").is_some() {
                panic!("HARNESS_TEST_CRASH requested");
            }
            Ok(())
        });

    if with_updater {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    let app = match builder.build(context) {
        Ok(app) => app,
        Err(err) => {
            // There is no window to show an error in at this point; write it where a
            // support request can find it and exit with a failure code.
            tracing::error!("the app failed to start: {err}");
            eprintln!("the app failed to start: {err}");
            std::process::exit(1);
        }
    };
    app.run(|handle, event| {
        // 0.1.0: a local Studio job cannot outlive the app, so closing the main window, or
        // quitting from the app menu or with ⌘Q, asks first while one works (*Quit and stop*
        // exits with a code, which is not asked again).
        match &event {
            RunEvent::ExitRequested { code, api, .. }
                if dictate::quit::hold_back(handle, *code)
                    || studio::quit::hold_back(handle, *code) =>
            {
                api.prevent_exit();
            }
            RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::CloseRequested { api, .. },
                ..
            } if label == MAIN_WINDOW
                && (dictate::quit::hold_back(handle, None)
                    || studio::quit::hold_back(handle, None)) =>
            {
                api.prevent_close();
            }
            _ => {}
        }
        // Closing the main window quits the app. Without this the process lived on,
        // invisibly: the hidden border and Stop bar of computer use are windows too, and
        // the app only ends by itself when its last window is gone. Starting the app again
        // then reached that invisible copy (single instance) and nothing appeared.
        if let RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } = &event
            && label == MAIN_WINDOW
        {
            handle.exit(0);
        }
        if let RunEvent::Exit = event {
            // 0.3.0 Task RW1: the voice engine starts nothing more, so a clip that waited its
            // turn starts no llama-server while the app ends (nothing would stop it on macOS
            // and Linux). Taken before anything here waits, and never let go.
            voice::hold_starts_for_good(handle);
            // 0.4.0: and so does the dictation engine.
            dictate::hold_starts_for_good(handle);
            // 0.6.5 C1: and so do the library engines.
            library::hold_starts_for_good(handle);
            // Stop llama-server cleanly; the Job Object / reaper is the backstop.
            if let Some(state) = handle.try_state::<state::AppState>() {
                let runtime = state.runtime.clone();
                let host = state.host.clone();
                let browser = handle
                    .try_state::<browser_cmd::BrowserHandle>()
                    .map(|b| b.0.clone());
                let studio = handle
                    .try_state::<Arc<studio::manager::StudioManager>>()
                    .map(|s| s.inner().clone());
                let connect = handle
                    .try_state::<Arc<connect::ConnectState>>()
                    .map(|c| c.inner().clone());
                // Stop any active Hands Free vision loop, pending confirmation, and overlay.
                handsfree::stop_now(handle);
                if let Some(c) = handle.try_state::<computer_cmd::ComputerHandle>()
                    && let Some(server) = c.0.clone()
                {
                    server.shutdown();
                }
                tauri::async_runtime::block_on(async move {
                    // 0.6.0: Connect says Bye, withdraws announcements, and stops tunnels within 2s.
                    if let Some(connect) = connect {
                        connect.shutdown().await;
                    }
                    // 0.1.0: Studio's run tasks stop where they are and record nothing, so the
                    // next start finds each run as it was.
                    if let Some(studio) = studio {
                        studio.shutdown().await;
                    }
                    // 0.0.6 item 5: rea gets its grace to end Kuna or Java itself (WP9g).
                    if let Some(rea) = reverse::handle() {
                        rea.restart(reverse::RestartReason::Quit).await;
                    }
                    if let Some(b) = browser {
                        b.shutdown().await;
                    }
                    host.shutdown().await;
                    // 0.3.0: the voice engine's own llama-server stops too.
                    voice::stop(handle).await;
                    // 0.4.0: and the dictation engine's.
                    dictate::stop(handle).await;
                    // 0.6.5 C1: and the library engines and indexing queue.
                    library::stop_all(handle).await;
                    runtime.shutdown().await;
                });
            }
            // 0.6.5 A1.6: clean exit removes any crash marker left by a caught panic.
            if let Ok(dir) = handle.path().app_local_data_dir() {
                logging::clear_crash_marker(&dir);
            }
            tracing::info!("stopped");
        }
    });
}

/// Builds the windows declared in `tauri.conf.json` (they have `"create": false`)
/// so navigation and pop-up handlers can be attached. Navigation away from the app's
/// own origin is blocked, and so is `window.open` (ARCHITECTURE.md 13.2).
/// The page background (`--bg` in src/styles.css) for the system theme, as the colour of
/// the main window before its page has painted.
fn startup_background(dark: bool) -> (u8, u8, u8) {
    if dark {
        (0x0a, 0x13, 0x18)
    } else {
        (0xf8, 0xfa, 0xf9)
    }
}

fn create_windows(
    app: &mut tauri::App,
    webview_net: &webview_net::WebviewNet,
) -> tauri::Result<()> {
    let product_name = app
        .config()
        .product_name
        .clone()
        .unwrap_or_else(|| "App".to_string());
    let window_configs = app.config().app.windows.clone();
    let proxy_port = webview_net.port();

    // [0.6.5 E5.4] macOS 14+: set proxy on the default WKWebsiteDataStore before windows
    // are created; WebRTC is disabled on every webview inside `windows::build_webview_window`
    // and `mark_route_set` is called only if BOTH proxy setup and main WebRTC disable succeed.
    #[cfg(target_os = "macos")]
    let macos_proxy_ok =
        proxy_port.is_some_and(webview_net::macos::configure_default_data_store_proxy);

    // [0.6.5 E5.2] Windows: compute one shared argument string outside the loop so every
    // window gets the exact same WebView2 environment arguments.
    #[cfg(windows)]
    let win_args = {
        #[cfg(debug_assertions)]
        let smoke_port = std::env::var(WINDOWS_SMOKE_CDP_PORT_ENV).ok();
        #[cfg(not(debug_assertions))]
        let smoke_port: Option<String> = None;
        webview2_args_with_smoke_port(proxy_port, smoke_port.as_deref(), cfg!(debug_assertions))
    };

    app.manage(windows::SharedWebviewEnv {
        proxy_port,
        #[cfg(windows)]
        win_args: win_args.clone(),
    });

    for config in &window_configs {
        // 0.7.0 C15: Quick ask and Hands Free are built lazily on first open through
        // `windows::build_lazy_window`.
        if config.label == quickask::QUICKASK_WINDOW || config.label == handsfree::HANDSFREE_WINDOW
        {
            continue;
        }
        let window = windows::build_webview_window(
            app.handle(),
            config,
            &product_name,
            proxy_port,
            #[cfg(windows)]
            &win_args,
        )?;
        if config.label == MAIN_WINDOW {
            #[cfg(target_os = "macos")]
            webview_net::macos::seal_main_window(&window, webview_net, macos_proxy_ok);
            let dark = matches!(window.theme(), Ok(tauri::Theme::Dark));
            let (r, g, b) = startup_background(dark);
            let _ = window.set_background_color(Some(tauri::window::Color(r, g, b, 255)));
            // Shown whatever the calls above returned: a window that stays hidden is
            // worse than a flash.
            window.show()?;
        }
        // Click-through has no config key; it is a runtime call. On Linux (development
        // only) GTK has no native window until the overlay is first shown, so the call is
        // made when M7 shows it.
        #[cfg(not(target_os = "linux"))]
        if config.label == OVERLAY_WINDOW {
            window.set_ignore_cursor_events(true)?;
        }
        #[cfg(target_os = "linux")]
        let _ = &window;
    }

    #[cfg(any(windows, target_os = "linux"))]
    if proxy_port.is_some() {
        webview_net.mark_route_set();
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::startup_background;

    /// The window's first colour must be the page's, or the start still flashes.
    #[test]
    fn the_startup_background_is_the_page_background() {
        let css = include_str!("../../src/styles.css");
        let hex = |(r, g, b): (u8, u8, u8)| format!("--bg: #{r:02x}{g:02x}{b:02x};");
        let light = hex(startup_background(false));
        let dark = hex(startup_background(true));
        // Light is declared once (:root); dark twice (system setting, and chosen).
        assert_eq!(css.matches(&light).count(), 1, "{light}");
        assert_eq!(css.matches(&dark).count(), 2, "{dark}");
    }

    #[test]
    fn the_window_state_plugin_skips_every_window_but_the_main_one() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let labels: Vec<&str> = conf["app"]["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["label"].as_str().unwrap())
            .collect();
        assert!(labels.contains(&crate::MAIN_WINDOW));
        for label in labels.into_iter().filter(|l| *l != crate::MAIN_WINDOW) {
            assert!(crate::UNTRACKED_WINDOWS.contains(&label), "{label}");
        }
        assert!(!crate::UNTRACKED_WINDOWS.contains(&crate::MAIN_WINDOW));
    }

    /// 0.5.0 A1.1 (OD-5, safe default): a copy before a schema upgrade is asked for only
    /// when the free disk space is at least twice the database's size.
    #[test]
    fn a_copy_before_an_upgrade_needs_twice_the_room() {
        let copy = |db, free| super::upgrade_copy(db, free, "0.5.0".to_owned());
        let asked = Some(store::UpgradeCopy {
            label: "0.5.0".to_owned(),
            keep: 2,
        });
        assert_eq!(copy(Some(1000), Some(2000)), asked);
        assert_eq!(copy(Some(1000), Some(u64::MAX)), asked);
        assert_eq!(copy(Some(1000), Some(1999)), None);
        assert_eq!(copy(Some(u64::MAX), Some(u64::MAX)), None);
        // Free space that can't be read is not taken to be enough.
        assert_eq!(copy(Some(1000), None), None);
        // No database yet, or an empty one: there is nothing to copy.
        assert_eq!(copy(None, Some(2000)), None);
        assert_eq!(copy(Some(0), Some(2000)), None);
    }

    /// 0.5.0 A1.1: the database's size includes its write-ahead log, whose pages a copy holds
    /// too.
    #[test]
    fn the_database_size_includes_its_write_ahead_log() {
        struct Scratch(std::path::PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let dir = Scratch(std::env::temp_dir().join(format!("a1-size-{}", uuid::Uuid::new_v4())));
        std::fs::create_dir_all(&dir.0).unwrap();
        let db = dir.0.join("app.db");
        assert_eq!(super::database_bytes(&db), None, "no database yet");
        std::fs::write(&db, vec![0u8; 1000]).unwrap();
        assert_eq!(super::database_bytes(&db), Some(1000));
        std::fs::write(dir.0.join("app.db-wal"), vec![0u8; 500]).unwrap();
        assert_eq!(super::database_bytes(&db), Some(1500));
    }

    #[test]
    fn neither_plugin_is_open_to_the_webview() {
        for caps in [
            include_str!("../capabilities/main.json"),
            include_str!("../capabilities/overlay.json"),
            include_str!("../capabilities/indicator.json"),
            include_str!("../capabilities/quickask.json"),
            include_str!("../capabilities/handsfree.json"),
        ] {
            assert!(!caps.contains("notification:"));
            assert!(!caps.contains("window-state:"));
        }
    }

    #[test]
    fn webview2_smoke_port_is_only_applied_when_allowed() {
        assert_eq!(
            super::WINDOWS_SMOKE_CDP_PORT_ENV,
            "HARNESSUI_WINDOWS_SMOKE_CDP_PORT"
        );
        let base = super::WEBVIEW2_ARGS;
        assert_eq!(
            super::webview2_args_with_smoke_port(None, Some("9222"), true),
            format!("{base} --remote-debugging-port=9222")
        );
        assert_eq!(
            super::webview2_args_with_smoke_port(None, Some(" 9333 "), true),
            format!("{base} --remote-debugging-port=9333")
        );
        // Never applied in release builds or for invalid / zero ports.
        assert_eq!(
            super::webview2_args_with_smoke_port(None, Some("9222"), false),
            base
        );
        assert_eq!(
            super::webview2_args_with_smoke_port(None, Some("0"), true),
            base
        );
        assert_eq!(
            super::webview2_args_with_smoke_port(None, Some("9222 --evil"), true),
            base
        );
        assert_eq!(super::webview2_args_with_smoke_port(None, None, true), base);
    }

    #[test]
    fn webview2_arguments_carry_the_proxy_and_the_webrtc_rule() {
        let args = super::webview2_args(Some(43210));
        assert!(
            args.contains("--proxy-server=http://127.0.0.1:43210"),
            "{args}"
        );
        assert!(
            args.contains("--force-webrtc-ip-handling-policy=disable_non_proxied_udp"),
            "{args}"
        );
    }

    #[test]
    fn webview2_arguments_keep_the_crash_and_smartscreen_switches() {
        let args = super::webview2_args(Some(43210));
        assert!(args.contains("msSmartScreenProtection"), "{args}");
        assert!(args.contains("--disable-breakpad"), "{args}");
        assert!(args.contains("--disable-crash-reporter"), "{args}");
    }

    #[test]
    fn without_a_proxy_the_arguments_are_todays() {
        assert_eq!(super::webview2_args(None), super::WEBVIEW2_ARGS);
    }

    #[test]
    fn every_window_gets_the_same_arguments() {
        // Every window shares one WebView2 environment, so `create_windows` computes
        // `win_args` once before iterating over `window_configs`, stores it in
        // `windows::SharedWebviewEnv`, and delegates lazy windows (`quickask`, `handsfree`)
        // to `windows::build_lazy_window`.
        let src = include_str!("lib.rs");
        let fn_body = src
            .split("fn create_windows(")
            .nth(1)
            .and_then(|s| s.split("#[cfg(test)]").next())
            .unwrap();
        let win_args_pos = fn_body
            .find("let win_args =")
            .expect("win_args before loop");
        let manage_pos = fn_body
            .find("app.manage(windows::SharedWebviewEnv {")
            .expect("SharedWebviewEnv managed before loop");
        let loop_pos = fn_body
            .find("for config in &window_configs")
            .expect("window loop");
        assert!(win_args_pos < manage_pos);
        assert!(manage_pos < loop_pos);
        assert!(fn_body[loop_pos..].contains("windows::build_webview_window("));

        let win_src = include_str!("windows.rs");
        assert!(win_src.contains("additional_browser_args(win_args)"));
        assert!(win_src.contains("pub fn build_lazy_window("));
        assert!(win_src.contains("try_state::<SharedWebviewEnv>()"));
        assert!(win_src.contains("try_state::<Arc<webview_net::WebviewNet>>()"));

        let qa_src = include_str!("quickask.rs");
        assert!(qa_src.contains("windows::build_lazy_window("));
        assert!(
            !qa_src.contains("try_state::<crate::webview_net::WebviewNet>()"),
            "quickask.rs must not query un-Arc'd WebviewNet"
        );
        let hf_src = include_str!("handsfree/window.rs");
        assert!(hf_src.contains("windows::build_lazy_window("));
        assert!(
            !hf_src.contains("try_state::<crate::webview_net::WebviewNet>()"),
            "handsfree/window.rs must not query un-Arc'd WebviewNet"
        );
    }

    #[test]
    fn linux_windows_get_the_proxy_url() {
        let url = crate::webview_net::proxy_url_for(41234);
        assert_eq!(url.as_str(), "http://127.0.0.1:41234/");
        let win_src = include_str!("windows.rs");
        assert!(win_src.contains("builder.proxy_url(webview_net::proxy_url_for(port))"));
    }
}
