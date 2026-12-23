// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // The same binary is the macOS crash-safety reaper when started with the hidden
    // flag (ARCHITECTURE.md 4.1). It never opens a window.
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some(flag) if flag == app_lib::REAPER_FLAG => {
            let parent = args.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
            runtime::reaper_main(parent);
        }
        // PDF parsing runs in this binary as a short-lived worker (ARCHITECTURE.md 8.6).
        Some(flag) if flag == tools::pdf::WORKER_FLAG => {
            let path = args.next().unwrap_or_default();
            if args.next().as_deref() == Some(tools::pdf::PAGES_MODE) {
                tools::pdf::worker_pages_main(&path);
            } else {
                tools::pdf::worker_main(&path);
            }
        }
        // [0.6.5 C1.5b] Word (.docx) extraction runs in this binary as a short-lived worker.
        Some(flag) if flag == tools::docx::WORKER_FLAG => {
            tools::docx::worker_main(&args.next().unwrap_or_default());
        }
        // libgit2 network operations (clone, pull, push) run in this binary as a
        // short-lived worker so Stop can kill them (ARCHITECTURE.md 4, 9.3).
        Some(flag) if flag == tools::git::WORKER_FLAG => {
            tools::git::worker_main();
        }
        // [0.0.6] WebP pictures are decoded in this binary as a short-lived worker with a
        // memory cap: a crafted file can make the decoder take gigabytes (attachments.rs).
        // [0.1.0] The next argument picks the mode: none for WebP, `thumb` for Studio's
        // thumbnails.
        Some(flag) if flag == app_lib::PICTURE_WORKER_FLAG => {
            app_lib::picture_worker_main(args.next().as_deref());
        }
        _ => {}
    }
    app_lib::run();
}
