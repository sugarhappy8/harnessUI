//! [0.4.0] Telling people when long jobs finish: a system notice when a picture, a video or
//! a download is ready or an approval waits (only while the main window is not in front),
//! progress on the taskbar or Dock while downloads and Studio runs work, and a mark while an
//! approval waits. Everything stays on this computer: the notices are made by the operating
//! system, and they carry only the constant words below, never a chat, prompt, tool, model or
//! file name. The decisions are pure ([`Tracker`]); the Tauri calls are in the glue at the
//! bottom. Both plugins are used from Rust only: the webview has no permission for them.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use agent::media::MediaKind;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::downloads::DownloadGroupDto;
use crate::dto::RunDto;
use crate::state::AppState;

pub const NOTICE_TITLE_PICTURE: &str = "Your picture is ready";
pub const NOTICE_TITLE_VIDEO: &str = "Your video is ready";
pub const NOTICE_TITLE_DOWNLOAD: &str = "Download finished";
pub const NOTICE_TITLE_APPROVAL: &str = "Waiting for your approval";
/// The text under a picture, video or download notice.
pub const NOTICE_BODY_OPEN: &str = "Open harnessUI to see it.";
/// The text under the approval notice.
pub const NOTICE_BODY_APPROVAL: &str = "Open harnessUI to allow or deny it.";
/// [0.7.0 C14] Title for a finished scheduled task notice (never names the task or chat).
pub const NOTICE_TITLE_SCHEDULED: &str = "A scheduled task finished";
/// [0.7.0 C21] Title for a finished audiobook notice (never names the book).
pub const NOTICE_TITLE_AUDIOBOOK: &str = "Your audiobook is ready";

/// A notice. No payload, by design: nothing the user wrote can reach a lock screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Picture,
    Video,
    Download,
    Approval,
    Scheduled,
    Audiobook,
}

impl Notice {
    pub fn title(self) -> &'static str {
        match self {
            Notice::Picture => NOTICE_TITLE_PICTURE,
            Notice::Video => NOTICE_TITLE_VIDEO,
            Notice::Download => NOTICE_TITLE_DOWNLOAD,
            Notice::Approval => NOTICE_TITLE_APPROVAL,
            Notice::Scheduled => NOTICE_TITLE_SCHEDULED,
            Notice::Audiobook => NOTICE_TITLE_AUDIOBOOK,
        }
    }

    pub fn body(self) -> &'static str {
        match self {
            Notice::Approval => NOTICE_BODY_APPROVAL,
            _ => NOTICE_BODY_OPEN,
        }
    }
}

/// What the taskbar (Windows) or Dock (macOS) progress shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bar {
    None,
    Indeterminate,
    Percent(u8),
}

/// What to do after one change: the notice to consider, and the bar and badge as they are now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Effects {
    pub notice: Option<Notice>,
    pub bar: Bar,
    pub badge: usize,
}

/// What is running now, and which jobs this session has seen work.
#[derive(Default)]
pub struct Tracker {
    downloads: HashMap<String, (u64, u64)>,
    seen_download: HashSet<String>,
    runs: HashMap<String, Option<f64>>,
    seen_run: HashSet<String>,
    approvals: usize,
}

impl Tracker {
    fn effects(&self, notice: Option<Notice>) -> Effects {
        let downloads: Vec<(u64, u64)> = self.downloads.values().copied().collect();
        let runs: Vec<Option<f64>> = self.runs.values().copied().collect();
        Effects {
            notice,
            bar: bar_of(&downloads, &runs),
            badge: self.approvals,
        }
    }

    /// A download group changed. Only a group seen working in this session notifies when it is
    /// done: the manager repeats "done", and a first-seen "done" is no news.
    pub fn download(&mut self, id: &str, status: &str, done: u64, total: u64) -> Effects {
        let mut notice = None;
        if matches!(status, "downloading" | "queued") {
            self.downloads.insert(id.to_string(), (done, total));
            self.seen_download.insert(id.to_string());
        } else {
            self.downloads.remove(id);
            if status == "done" {
                if self.seen_download.remove(id) {
                    notice = Some(Notice::Download);
                }
            } else if status != "cancelling" {
                // Paused, failed or cancelled: a later "done" after a resume starts from
                // "downloading" again, so forget it; "cancelling" is not an end.
                self.seen_download.remove(id);
            }
        }
        self.effects(notice)
    }

    /// A Studio run changed. Only a run seen working notifies, and only when it is done.
    pub fn studio_run(
        &mut self,
        id: &str,
        kind: MediaKind,
        status: &str,
        progress: Option<f64>,
    ) -> Effects {
        let mut notice = None;
        if matches!(
            status,
            "queued" | "sending" | "waiting" | "running" | "downloading"
        ) {
            self.runs.insert(id.to_string(), progress);
            self.seen_run.insert(id.to_string());
        } else {
            self.runs.remove(id);
            if self.seen_run.remove(id) && status == "done" {
                notice = Some(match kind {
                    MediaKind::Image => Notice::Picture,
                    MediaKind::Video => Notice::Video,
                });
            }
        }
        self.effects(notice)
    }

    /// The number of approval cards waiting is now `waiting`. The notice comes when the first
    /// card waits; more cards queued behind it do not notify again.
    pub fn approvals(&mut self, waiting: usize) -> Effects {
        let notice = (self.approvals == 0 && waiting > 0).then_some(Notice::Approval);
        self.approvals = waiting;
        self.effects(notice)
    }
}

/// The bar for what is running. All downloads are one job (bytes done over bytes total);
/// each Studio run is one job. No jobs: none. A job with no known fraction: indeterminate.
/// Otherwise the mean of the jobs' fractions.
pub fn bar_of(downloads: &[(u64, u64)], runs: &[Option<f64>]) -> Bar {
    let mut fractions: Vec<Option<f64>> = Vec::new();
    if !downloads.is_empty() {
        let done: u128 = downloads.iter().map(|d| u128::from(d.0)).sum();
        let total: u128 = downloads.iter().map(|d| u128::from(d.1)).sum();
        fractions.push((total > 0).then(|| (done as f64 / total as f64).clamp(0.0, 1.0)));
    }
    fractions.extend(runs.iter().map(|p| p.filter(|p| p.is_finite())));
    if fractions.is_empty() {
        return Bar::None;
    }
    let Some(known) = fractions.iter().copied().collect::<Option<Vec<f64>>>() else {
        return Bar::Indeterminate;
    };
    let mean = known.iter().sum::<f64>() / known.len() as f64;
    Bar::Percent((mean.clamp(0.0, 1.0) * 100.0).round() as u8)
}

/// Whether the user is looking at the window: it has focus, shows, and is not minimized.
pub fn in_front(focused: bool, visible: bool, minimized: bool) -> bool {
    focused && visible && !minimized
}

/// The mark for "an approval waits" where the platform has no badge count (the Windows
/// overlay icon): a red dot, 16 by 16, RGBA, with transparent corners.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn badge_icon() -> (Vec<u8>, u32, u32) {
    const N: u32 = 16;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    let c = (N as f32 - 1.0) / 2.0;
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (x as f32 - c, y as f32 - c);
            if (dx * dx + dy * dy).sqrt() <= 7.0 {
                rgba.extend_from_slice(&[0xdc, 0x26, 0x26, 0xff]);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    (rgba, N, N)
}

/// What was last applied to the window (progress events come many times a second; the window
/// is only touched when something changed).
#[derive(Default)]
struct Inner {
    tracker: Tracker,
    applied: (Option<Bar>, Option<usize>),
}

impl Inner {
    /// Records `effects` as applied and says whether the bar and the badge differ from before.
    fn record(&mut self, effects: &Effects) -> (bool, bool) {
        let changed = (
            self.applied.0 != Some(effects.bar),
            self.applied.1 != Some(effects.badge),
        );
        self.applied = (Some(effects.bar), Some(effects.badge));
        changed
    }
}

/// Managed state. One lock covers the tracker and what was applied, and it is held while the
/// window is touched, so two updates can never reach the taskbar out of order.
#[derive(Default)]
pub struct Attention {
    inner: Mutex<Inner>,
}

/// Computes the effects of one change and applies them, all under the one lock.
fn update(app: &AppHandle, change: impl FnOnce(&mut Tracker) -> Effects) {
    let Some(state) = app.try_state::<Attention>() else {
        return;
    };
    let mut inner = match state.inner.lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    let effects = change(&mut inner.tracker);
    let changed = inner.record(&effects);
    apply(app, effects, changed);
}

/// A download group changed (called from `DownloadManager::emit`).
pub fn download_changed(app: &AppHandle, dto: &DownloadGroupDto) {
    update(app, |t| {
        t.download(&dto.id, &dto.status, dto.bytes_done, dto.bytes_total)
    });
}

/// A Studio run changed (called from `AppSink::progress`).
pub fn run_changed(app: &AppHandle, run: &RunDto) {
    update(app, |t| {
        t.studio_run(&run.id, run.kind, &run.status, run.progress)
    });
}

/// An approval card was raised or closed (called from turns.rs). The cards are counted under
/// the lock; the cards' own lock is never held while this is called.
pub fn approvals_changed(app: &AppHandle) {
    let Some(pending) = app.try_state::<crate::turns::PendingApprovals>() else {
        return;
    };
    update(app, |t| t.approvals(pending.cards().len()));
}

/// Shows a one-off notice (e.g. scheduled task or audiobook finished) when notifications
/// are enabled and the main window is not in front.
pub fn notify(app: &AppHandle, notice: Notice) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        show_notice(&app, notice).await;
    });
}

fn apply(app: &AppHandle, effects: Effects, (bar_changed, badge_changed): (bool, bool)) {
    let Some(window) = app.get_webview_window(crate::MAIN_WINDOW) else {
        return;
    };
    if bar_changed {
        use tauri::window::{ProgressBarState, ProgressBarStatus};
        let (status, progress) = match effects.bar {
            Bar::None => (ProgressBarStatus::None, None),
            Bar::Indeterminate => (ProgressBarStatus::Indeterminate, None),
            Bar::Percent(p) => (ProgressBarStatus::Normal, Some(u64::from(p))),
        };
        if let Err(e) = window.set_progress_bar(ProgressBarState {
            status: Some(status),
            progress,
        }) {
            tracing::debug!("the progress bar was not set: {e}");
        }
    }
    if badge_changed {
        let n = effects.badge;
        #[cfg(not(windows))]
        let result = window.set_badge_count(if n > 0 { Some(n as i64) } else { None });
        #[cfg(windows)]
        let result = {
            let (rgba, w, h) = badge_icon();
            window.set_overlay_icon(if n > 0 {
                Some(tauri::image::Image::new_owned(rgba, w, h))
            } else {
                None
            })
        };
        if let Err(e) = result {
            tracing::debug!("the approval mark was not set: {e}");
        }
    }
    if let Some(notice) = effects.notice {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            show_notice(&app, notice).await;
        });
    }
}

/// Shows the notice if the setting is on and the window is not in front. A window query that
/// fails skips the notice rather than guessing.
async fn show_notice(app: &AppHandle, notice: Notice) {
    let stored = match app
        .state::<AppState>()
        .store
        .get_setting::<serde_json::Value>(crate::settings::NOTIFICATIONS)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::debug!("the notices setting was not read: {e}");
            return;
        }
    };
    if !crate::settings::notifications_on(stored.as_ref()) {
        return;
    }
    let Some(window) = app.get_webview_window(crate::MAIN_WINDOW) else {
        return;
    };
    let (Ok(focused), Ok(visible), Ok(minimized)) = (
        window.is_focused(),
        window.is_visible(),
        window.is_minimized(),
    ) else {
        return;
    };
    if in_front(focused, visible, minimized) {
        return;
    }
    if let Err(e) = app
        .notification()
        .builder()
        .title(notice.title())
        .body(notice.body())
        .show()
    {
        tracing::debug!("a notice was not shown: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_is_none_with_nothing_running() {
        assert_eq!(bar_of(&[], &[]), Bar::None);
    }

    #[test]
    fn bar_is_the_summed_download_percent() {
        assert_eq!(bar_of(&[(50, 100), (0, 100)], &[]), Bar::Percent(25));
    }

    #[test]
    fn bar_is_indeterminate_when_a_run_reports_no_progress() {
        assert_eq!(bar_of(&[(50, 100)], &[None]), Bar::Indeterminate);
        assert_eq!(bar_of(&[], &[Some(0.5), None]), Bar::Indeterminate);
    }

    #[test]
    fn bar_averages_downloads_and_runs() {
        assert_eq!(bar_of(&[(100, 100)], &[Some(0.5)]), Bar::Percent(75));
    }

    #[test]
    fn bar_is_indeterminate_when_total_is_unknown() {
        assert_eq!(bar_of(&[(0, 0)], &[]), Bar::Indeterminate);
    }

    #[test]
    fn percent_is_clamped_to_100() {
        assert_eq!(bar_of(&[(300, 100)], &[]), Bar::Percent(100));
        assert_eq!(bar_of(&[], &[Some(7.0)]), Bar::Percent(100));
        assert_eq!(bar_of(&[], &[Some(-1.0)]), Bar::Percent(0));
    }

    #[test]
    fn a_download_seen_working_notifies_once_when_done() {
        let mut t = Tracker::default();
        let mut notices = 0;
        for (status, done) in [
            ("queued", 0),
            ("downloading", 50),
            ("done", 100),
            ("done", 100),
        ] {
            if t.download("g", status, done, 100).notice == Some(Notice::Download) {
                notices += 1;
            }
        }
        assert_eq!(notices, 1);
        assert_eq!(t.download("g", "done", 100, 100).bar, Bar::None);
    }

    #[test]
    fn a_download_first_seen_done_does_not_notify() {
        let mut t = Tracker::default();
        assert_eq!(t.download("g", "done", 100, 100).notice, None);
    }

    #[test]
    fn paused_error_and_cancelled_downloads_leave_the_bar() {
        for status in ["paused", "error", "cancelled"] {
            let mut t = Tracker::default();
            assert_eq!(
                t.download("g", "downloading", 10, 100).bar,
                Bar::Percent(10)
            );
            let e = t.download("g", status, 10, 100);
            assert_eq!(e.bar, Bar::None, "{status}");
            assert_eq!(e.notice, None, "{status}");
        }
    }

    #[test]
    fn a_finished_picture_and_video_have_their_own_words() {
        let mut t = Tracker::default();
        t.studio_run("a", MediaKind::Image, "running", Some(0.5));
        t.studio_run("b", MediaKind::Video, "waiting", None);
        assert_eq!(
            t.studio_run("a", MediaKind::Image, "done", Some(1.0))
                .notice,
            Some(Notice::Picture)
        );
        assert_eq!(
            t.studio_run("b", MediaKind::Video, "done", None).notice,
            Some(Notice::Video)
        );
        assert_eq!(Notice::Picture.title(), "Your picture is ready");
        assert_eq!(Notice::Video.title(), "Your video is ready");
    }

    #[test]
    fn failed_blocked_cancelled_and_interrupted_runs_do_not_notify() {
        for status in ["failed", "blocked", "cancelled", "interrupted"] {
            let mut t = Tracker::default();
            t.studio_run("a", MediaKind::Image, "running", None);
            let e = t.studio_run("a", MediaKind::Image, status, None);
            assert_eq!(e.notice, None, "{status}");
            assert_eq!(e.bar, Bar::None, "{status}");
        }
    }

    #[test]
    fn a_run_first_seen_done_does_not_notify() {
        let mut t = Tracker::default();
        assert_eq!(
            t.studio_run("a", MediaKind::Video, "done", Some(1.0))
                .notice,
            None
        );
    }

    #[test]
    fn the_approval_notice_comes_when_the_first_card_waits_only() {
        let mut t = Tracker::default();
        assert_eq!(t.approvals(1).notice, Some(Notice::Approval));
        assert_eq!(t.approvals(2).notice, None);
        assert_eq!(t.approvals(1).notice, None);
        let e = t.approvals(0);
        assert_eq!((e.notice, e.badge), (None, 0));
        assert_eq!(t.approvals(1).notice, Some(Notice::Approval));
    }

    #[test]
    fn the_badge_is_the_number_of_waiting_cards() {
        let mut t = Tracker::default();
        assert_eq!(t.approvals(3).badge, 3);
        assert_eq!(t.download("g", "downloading", 1, 2).badge, 3);
    }

    #[test]
    fn the_window_is_in_front_only_when_focused_visible_and_not_minimized() {
        for focused in [false, true] {
            for visible in [false, true] {
                for minimized in [false, true] {
                    assert_eq!(
                        in_front(focused, visible, minimized),
                        focused && visible && !minimized
                    );
                }
            }
        }
    }

    #[test]
    fn the_notices_carry_no_user_text() {
        assert_eq!(std::mem::size_of::<Notice>(), 1);
        let all = [
            (Notice::Picture, NOTICE_TITLE_PICTURE, NOTICE_BODY_OPEN),
            (Notice::Video, NOTICE_TITLE_VIDEO, NOTICE_BODY_OPEN),
            (Notice::Download, NOTICE_TITLE_DOWNLOAD, NOTICE_BODY_OPEN),
            (
                Notice::Approval,
                NOTICE_TITLE_APPROVAL,
                NOTICE_BODY_APPROVAL,
            ),
        ];
        for (n, title, body) in all {
            assert_eq!(n.title(), title);
            assert_eq!(n.body(), body);
            assert!(!title.contains('{') && !body.contains('{'));
        }
    }

    #[test]
    fn the_badge_icon_is_a_16_by_16_dot() {
        let (rgba, w, h) = badge_icon();
        assert_eq!((w, h), (16, 16));
        assert_eq!(rgba.len(), 16 * 16 * 4);
        let alpha = |x: usize, y: usize| rgba[(y * 16 + x) * 4 + 3];
        assert_eq!(alpha(8, 8), 255);
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(15, 15), 0);
    }

    #[test]
    fn only_what_changed_is_applied() {
        let mut i = Inner::default();
        let e = i.tracker.download("g", "downloading", 10, 100);
        assert_eq!(i.record(&e), (true, true));
        let e = i.tracker.download("g", "downloading", 10, 100);
        assert_eq!(i.record(&e), (false, false));
        let e = i.tracker.approvals(1);
        assert_eq!(i.record(&e), (false, true));
        let e = i.tracker.download("g", "paused", 10, 100);
        assert_eq!(i.record(&e), (true, false));
    }

    #[test]
    fn the_window_is_touched_only_under_the_one_lock() {
        let src = include_str!("attention.rs");
        let from = src.find("fn update(").unwrap();
        let body = &src[from..src.find("pub fn download_changed").unwrap()];
        assert!(body.contains("let mut inner = match state.inner.lock()"));
        assert!(body.find("inner.record").unwrap() < body.find("apply(app").unwrap());
        assert!(!src.contains(&format!("applied: {}<", "Mutex")));
    }

    #[test]
    fn the_hooks_are_in_place() {
        let downloads = include_str!("downloads.rs");
        let at = downloads
            .find("fn emit(&self, app: &AppHandle, dto: DownloadGroupDto)")
            .unwrap();
        assert!(downloads[at..at + 300].contains("attention::download_changed("));
        assert!(include_str!("studio/deps.rs").contains("attention::run_changed("));
        let turns = include_str!("turns.rs");
        let drop_at = turns
            .find("impl Drop for CardGuard")
            .expect("CardGuard drop");
        assert!(turns[drop_at..drop_at + 1500].contains("attention::approvals_changed("));
        assert_eq!(turns.matches("attention::approvals_changed(").count(), 3);
    }
}
