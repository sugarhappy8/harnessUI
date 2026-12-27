//! macOS capture, input, permissions and the overlay window helper (ARCHITECTURE.md 9.3).
//!
//! - **Capture:** on macOS 14 and later, ScreenCaptureKit's `SCScreenshotManager` with a
//!   content filter that excludes this app's processes (the overlay included). On macOS
//!   13 only, the older `CGWindowListCreateImageFromArray` over every on-screen window
//!   except this app's. Bindings: `objc2-screen-capture-kit`, from the objc2 family Tauri
//!   already uses, with no Swift build step (the `screencapturekit` crate compiles a Swift
//!   bridge, which needs Xcode on every build machine).
//! - **Input:** enigo (CGEvent), keyboard and pointer, every call on the main thread
//!   through [`MainThread`]. Points are global display coordinates (top-left origin).
//! - **Targets:** `CGWindowListCopyWindowInfo` front to back, the first window that
//!   contains the point (skipping transparent windows and this app's click-through
//!   windows), and its owner pid; this app's window beneath a window that may let clicks
//!   through counts as hit (see [`super::hit`]). The menu bar belongs to the application
//!   in front. Keyboard input goes to the application Accessibility reports as focused
//!   (it follows non-activating panels such as Spotlight or a password manager's quick
//!   access window), else to `NSWorkspace.frontmostApplication`.
//! - **Permissions:** `screen_recording_granted` (`CGPreflightScreenCaptureAccess`) and
//!   `accessibility_granted` (`AXIsProcessTrusted`) only check status without prompting.
//!   `request_screen_recording` (`CGRequestScreenCaptureAccess`) and `request_accessibility`
//!   (`AXIsProcessTrustedWithOptions`) show the native system prompt when triggered by the user.
//! - **Behind this app** (stepping aside, 9.3): the same window list without this app's
//!   windows ([`super::hit::hit_test_behind`], [`super::hit::front_window`]). Minimising a
//!   window leaves macOS's keyboard with its application, so handing the keyboard back
//!   activates the application the input was planned for (`NSRunningApplication`), while
//!   this app is still the active one, which macOS 14 and later require: checked on the
//!   main thread in the same step, with Stop. Activation brings that application's key
//!   window forward, which is not always the window the input was planned for; the guard
//!   then refuses input that would reach another application, and typing into another
//!   window of the same application is what the card approved (the application).
//! - **Latest input:** `CGEventSourceSecondsSinceLastEventType` for any input event in the
//!   HID system state (the guard leaves out this app's own events, should they count).
//!
//! The window list cannot see `ignoresMouseEvents`, so the overlay's window number must
//! be registered with [`SelfProcess::with_click_through_windows`] while it is
//! click-through; otherwise the injector treats it as this app's window and refuses
//! every point under it (safe, but unusable).

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSRunningApplication, NSScreen, NSWindow,
    NSWindowCollectionBehavior, NSWorkspace,
};
use objc2_core_foundation::{
    CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGDirectDisplayID, CGDisplayBounds,
    CGDisplayCopyDisplayMode, CGDisplayIsBuiltin, CGDisplayMode, CGError, CGEvent, CGEventField,
    CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventType,
    CGGetActiveDisplayList, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo, CGMainDisplayID,
    CGMouseButton, CGPreflightScreenCaptureAccess, CGRectMakeWithDictionaryRepresentation,
    CGRequestScreenCaptureAccess, CGWindowImageOption, CGWindowListCopyWindowInfo,
    CGWindowListOption, kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer, kCGWindowName,
    kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID,
};
use objc2_foundation::{NSArray, NSError, NSNumber, NSString};
use objc2_screen_capture_kit::{
    SCContentFilter, SCRunningApplication, SCScreenshotManager, SCShareableContent,
    SCStreamConfiguration, SCWindow,
};

use crate::apps::{AppInfo, Target};
use crate::geometry::{GlobalPoint, MonitorInfo, Rect};
use crate::keys::Key;
use crate::platform::chars::{mac_char_key, send_char};
use crate::platform::hit::{Hit, ListedWindow as WinInfo, front_window, hit_test, hit_test_behind};
use crate::platform::{
    Backends, Capture, CaptureError, Captured, Gate, Injector, InputError, InputEvent,
    MAIN_THREAD_TIMEOUT, MainThread, MouseButton, PlatformError, Pressable, SelfProcess, WindowRef,
    run_on_main, run_on_main_even_late,
};

/// System Settings → Privacy & Security → Screen Recording.
pub const SCREEN_RECORDING_SETTINGS_URL: &str = crate::MACOS_SCREEN_RECORDING_URL;
/// System Settings → Privacy & Security → Accessibility.
pub const ACCESSIBILITY_SETTINGS_URL: &str = crate::MACOS_ACCESSIBILITY_URL;

/// How long ScreenCaptureKit may take to answer.
const SCK_TIMEOUT: Duration = Duration::from_secs(5);
/// How long an Accessibility query may take (the default is about 6 s).
const AX_TIMEOUT_SECONDS: f32 = 0.5;

/// Screen Recording is granted (no system prompt).
pub fn screen_recording_granted() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// Asks macOS for Screen Recording permission, registering this app in System Settings →
/// Privacy & Security → Screen Recording and showing the system dialog if not yet decided.
pub fn request_screen_recording() -> bool {
    CGRequestScreenCaptureAccess()
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    /// `Boolean AXIsProcessTrusted(void)`; `Boolean` is an unsigned char.
    fn AXIsProcessTrusted() -> u8;
    /// `Boolean AXIsProcessTrustedWithOptions(CFDictionaryRef options)`.
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
    /// `const CFStringRef kAXTrustedCheckOptionPrompt`.
    static kAXTrustedCheckOptionPrompt: *const c_void;
    /// `AXUIElementRef AXUIElementCreateSystemWide(void)` (Create rule).
    fn AXUIElementCreateSystemWide() -> *mut c_void;
    /// `AXError AXUIElementCopyAttributeValue(AXUIElementRef, CFStringRef, CFTypeRef *)`
    /// (the value follows the Create rule).
    fn AXUIElementCopyAttributeValue(
        element: *mut c_void,
        attribute: *const c_void,
        value: *mut *const c_void,
    ) -> i32;
    /// `AXError AXUIElementGetPid(AXUIElementRef, pid_t *)`.
    fn AXUIElementGetPid(element: *mut c_void, pid: *mut i32) -> i32;
    /// `AXError AXUIElementSetMessagingTimeout(AXUIElementRef, float)`.
    fn AXUIElementSetMessagingTimeout(element: *mut c_void, seconds: f32) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    /// `const CFBooleanRef kCFBooleanTrue`.
    static kCFBooleanTrue: *const c_void;
    /// `const CFDictionaryKeyCallBacks kCFTypeDictionaryKeyCallBacks`.
    static kCFTypeDictionaryKeyCallBacks: u8;
    /// `const CFDictionaryValueCallBacks kCFTypeDictionaryValueCallBacks`.
    static kCFTypeDictionaryValueCallBacks: u8;
    /// `CFDictionaryRef CFDictionaryCreate(...)` (Create rule).
    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        num_values: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> *mut c_void;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    /// `const CFStringRef kTISPropertyUnicodeKeyLayoutData`.
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    /// `TISInputSourceRef TISCopyCurrentKeyboardLayoutInputSource(void)` (Create rule).
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
    /// `TISInputSourceRef TISCopyCurrentASCIICapableKeyboardLayoutInputSource(void)` (Create
    /// rule).
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> *mut c_void;
    /// `void *TISGetInputSourceProperty(TISInputSourceRef, CFStringRef)` (Get rule).
    fn TISGetInputSourceProperty(source: *mut c_void, key: *const c_void) -> *const c_void;
    /// `const UInt8 *CFDataGetBytePtr(CFDataRef)`.
    fn CFDataGetBytePtr(data: *const c_void) -> *const c_void;
    /// `UInt8 LMGetKbdType(void)`.
    fn LMGetKbdType() -> u8;
    /// `OSStatus UCKeyTranslate(const UCKeyboardLayout *, UInt16 virtualKeyCode, UInt16
    /// keyAction, UInt32 modifierKeyState, UInt32 keyboardType, OptionBits, UInt32
    /// *deadKeyState, UniCharCount maxStringLength, UniCharCount *actualStringLength, UniChar *)`.
    fn UCKeyTranslate(
        layout: *const c_void,
        key_code: u16,
        action: u16,
        modifiers: u32,
        keyboard_type: u32,
        options: u32,
        dead_key_state: *mut u32,
        max_length: usize,
        length: *mut usize,
        text: *mut u16,
    ) -> i32;
}

/// The key that types `c` on the keyboard layout in use while `modifiers` (a layout's modifier
/// state: 1 is Command, 2 is Shift) are held. Main thread only.
fn layout_key(c: char, modifiers: u32) -> Option<u16> {
    const KEY_DOWN: u16 = 0;
    let mut wanted = [0u16; 2];
    let wanted: &[u16] = c.encode_utf16(&mut wanted);
    // SAFETY: the input source is owned (Create rule) and released by CFRetained after the last
    // use of its layout data; every pointer passed is valid for the call.
    unsafe {
        let with_layout = |source: *mut c_void| {
            let source = CFRetained::<CFType>::from_raw(NonNull::new(source)?.cast::<CFType>());
            let source_ptr = (&*source as *const CFType).cast_mut().cast::<c_void>();
            let data = TISGetInputSourceProperty(source_ptr, kTISPropertyUnicodeKeyLayoutData);
            (!data.is_null()).then_some((source, data))
        };
        // Some input methods have no layout data of their own.
        let (_source, data) = with_layout(TISCopyCurrentKeyboardLayoutInputSource())
            .or_else(|| with_layout(TISCopyCurrentASCIICapableKeyboardLayoutInputSource()))?;
        let layout = CFDataGetBytePtr(data);
        let keyboard = u32::from(LMGetKbdType());
        // The main keys come before the number pad.
        (0u16..128).find(|&code| {
            let mut dead = 0u32;
            let mut length = 0usize;
            let mut text = [0u16; 4];
            let status = UCKeyTranslate(
                layout,
                code,
                KEY_DOWN,
                modifiers,
                keyboard,
                0,
                &mut dead,
                text.len(),
                &mut length,
                text.as_mut_ptr(),
            );
            status == 0 && dead == 0 && text.get(..length) == Some(wanted)
        })
    }
}

/// The application with the keyboard focus, as Accessibility reports it. Unlike
/// `NSWorkspace.frontmostApplication` this follows non-activating panels (Spotlight, a
/// password manager's quick-access window, launchers) that take the keyboard without
/// becoming the frontmost application. `None` without the Accessibility permission (input
/// cannot be posted then anyway) or when the query fails.
fn ax_focused_pid() -> Option<u32> {
    // SAFETY: the system-wide element and the attribute value are owned (Create rule) and
    // released by CFRetained; every pointer passed is valid for the call; the attribute
    // name is a CFString that outlives the call.
    unsafe {
        let system = CFRetained::<CFType>::from_raw(
            NonNull::new(AXUIElementCreateSystemWide())?.cast::<CFType>(),
        );
        let system_ptr = (&*system as *const CFType).cast_mut().cast::<c_void>();
        let _ = AXUIElementSetMessagingTimeout(system_ptr, AX_TIMEOUT_SECONDS);
        let attribute = CFString::from_static_str("AXFocusedApplication");
        let mut value: *const c_void = std::ptr::null();
        let err = AXUIElementCopyAttributeValue(
            system_ptr,
            (&*attribute as *const CFString).cast::<c_void>(),
            &mut value,
        );
        if err != 0 {
            return None;
        }
        let app = CFRetained::<CFType>::from_raw(NonNull::new(value.cast_mut())?.cast::<CFType>());
        let mut pid: i32 = 0;
        let err = AXUIElementGetPid(
            (&*app as *const CFType).cast_mut().cast::<c_void>(),
            &mut pid,
        );
        (err == 0 && pid > 0).then_some(pid as u32)
    }
}

/// Accessibility (needed to post input events) is granted. Uses `AXIsProcessTrusted`,
/// which never shows the system prompt.
pub fn accessibility_granted() -> bool {
    // SAFETY: no arguments, no preconditions.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Checks Accessibility and asks macOS to prompt the user (adding this app to
/// System Settings → Privacy & Security → Accessibility) when not yet trusted.
pub fn request_accessibility() -> bool {
    // SAFETY: `kAXTrustedCheckOptionPrompt` and `kCFBooleanTrue` are immutable CoreFoundation /
    // ApplicationServices framework constants; `CFDictionaryCreate` follows the Create rule so
    // the returned dictionary is owned and released by `CFRetained`.
    unsafe {
        let keys = [kAXTrustedCheckOptionPrompt];
        let values = [kCFBooleanTrue];
        let dict_raw = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            1,
            (&raw const kCFTypeDictionaryKeyCallBacks).cast::<c_void>(),
            (&raw const kCFTypeDictionaryValueCallBacks).cast::<c_void>(),
        );
        let Some(non_null) = NonNull::new(dict_raw) else {
            return AXIsProcessTrusted() != 0;
        };
        let options = CFRetained::<CFType>::from_raw(non_null.cast::<CFType>());
        AXIsProcessTrustedWithOptions((&*options as *const CFType).cast::<c_void>()) != 0
    }
}

/// Lets the overlay appear on every Space, including over another app's full-screen
/// Space: adds the full-screen-auxiliary and can-join-all-spaces collection behaviour
/// (and removes the flags macOS refuses to combine with them).
///
/// # Safety
///
/// `ns_window` must be a valid `NSWindow *` (Tauri's `WebviewWindow::ns_window()`) that
/// stays alive for the call.
pub unsafe fn set_overlay_window_behavior(ns_window: *mut c_void) -> Result<(), String> {
    if MainThreadMarker::new().is_none() {
        return Err("set_overlay_window_behavior must run on the main thread".into());
    }
    // SAFETY: the caller passes a valid NSWindow pointer; we are on the main thread.
    let Some(win) = (unsafe { (ns_window as *const NSWindow).as_ref() }) else {
        return Err("no window".into());
    };
    let mut b = win.collectionBehavior();
    b.remove(
        NSWindowCollectionBehavior::MoveToActiveSpace
            | NSWindowCollectionBehavior::FullScreenPrimary
            | NSWindowCollectionBehavior::FullScreenNone,
    );
    b |= NSWindowCollectionBehavior::FullScreenAuxiliary
        | NSWindowCollectionBehavior::CanJoinAllSpaces;
    win.setCollectionBehavior(b);
    Ok(())
}

/// Puts one of this app's windows in front of other applications' windows, even while this
/// app is not the active one, without taking the keyboard: how the main window is brought
/// back for the user after it stepped aside (9.3), when macOS does not let this app
/// activate itself.
///
/// # Safety
///
/// As [`set_overlay_window_behavior`].
pub unsafe fn order_window_front(ns_window: *mut c_void) -> Result<(), String> {
    if MainThreadMarker::new().is_none() {
        return Err("order_window_front must run on the main thread".into());
    }
    // SAFETY: the caller passes a valid NSWindow pointer; we are on the main thread.
    let Some(win) = (unsafe { (ns_window as *const NSWindow).as_ref() }) else {
        return Err("no window".into());
    };
    win.orderFrontRegardless();
    Ok(())
}

/// Whether the window is visible on the active Space (the computer tool refuses to act
/// when the overlay is not; 9.3). `None` off the main thread or for a null pointer.
///
/// # Safety
///
/// As [`set_overlay_window_behavior`].
pub unsafe fn window_is_on_active_space(ns_window: *mut c_void) -> Option<bool> {
    MainThreadMarker::new()?;
    // SAFETY: as above.
    let win = unsafe { (ns_window as *const NSWindow).as_ref() }?;
    Some(win.isOnActiveSpace())
}

pub(super) fn native(
    main: Arc<dyn MainThread>,
    me: SelfProcess,
) -> Result<Backends, PlatformError> {
    let capture = MacCapture {
        main: main.clone(),
        me: me.clone(),
    };
    let injector = MacInjector { main, me };
    Ok((Arc::new(capture), Arc::new(injector)))
}

/// Moves a value to the thread waiting for a completion handler.
struct SendBox<T>(T);
// SAFETY: used only for ScreenCaptureKit results (SCShareableContent, CGImage) and
// error strings, which are immutable once delivered; the value is moved to exactly one
// waiting thread and never used from two threads at once.
unsafe impl<T> Send for SendBox<T> {}

fn dict_value(d: &CFDictionary, key: &CFString) -> *const c_void {
    // SAFETY: d is a valid dictionary from the window list and key a CFString constant;
    // CFDictionaryGetValue returns null for a missing key.
    unsafe { d.value((key as *const CFString).cast()) }
}

fn dict_number<'a>(d: &'a CFDictionary, key: &CFString) -> Option<&'a CFNumber> {
    let v = dict_value(d, key);
    // SAFETY: the window list stores CFNumbers under these keys.
    (!v.is_null()).then(|| unsafe { &*(v as *const CFNumber) })
}

fn dict_string(d: &CFDictionary, key: &CFString) -> Option<String> {
    let v = dict_value(d, key);
    // SAFETY: the window list stores CFStrings under these keys.
    (!v.is_null()).then(|| unsafe { &*(v as *const CFString) }.to_string())
}

/// On-screen windows, front to back, without desktop elements.
fn window_list() -> Vec<WinInfo> {
    let Some(list) = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
        0,
    ) else {
        return Vec::new();
    };
    // SAFETY: the window-info keys are constant CFStrings exported by CoreGraphics.
    let (k_num, k_pid, k_layer, k_alpha, k_bounds, k_owner, k_name) = unsafe {
        (
            kCGWindowNumber,
            kCGWindowOwnerPID,
            kCGWindowLayer,
            kCGWindowAlpha,
            kCGWindowBounds,
            kCGWindowOwnerName,
            kCGWindowName,
        )
    };
    let mut out = Vec::new();
    for i in 0..list.count() {
        // SAFETY: i is in bounds; the list holds one CFDictionary per window and is not
        // mutated while we read it.
        let d = unsafe { &*(list.value_at_index(i) as *const CFDictionary) };
        let bounds_dict = dict_value(d, k_bounds);
        let mut r = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(0.0, 0.0));
        // SAFETY: the bounds entry is a CGRect dictionary representation; r is valid.
        let has_bounds = !bounds_dict.is_null()
            && unsafe {
                CGRectMakeWithDictionaryRepresentation(
                    Some(&*(bounds_dict as *const CFDictionary)),
                    &mut r,
                )
            };
        if !has_bounds {
            continue;
        }
        out.push(WinInfo {
            number: dict_number(d, k_num).and_then(|n| n.as_i64()).unwrap_or(0) as u32,
            pid: dict_number(d, k_pid).and_then(|n| n.as_i64()).unwrap_or(0) as u32,
            layer: dict_number(d, k_layer)
                .and_then(|n| n.as_i64())
                .unwrap_or(0),
            alpha: dict_number(d, k_alpha)
                .and_then(|n| n.as_f64())
                .unwrap_or(1.0),
            bounds: Rect::new(r.origin.x, r.origin.y, r.size.width, r.size.height),
            owner: dict_string(d, k_owner).unwrap_or_default(),
            name: dict_string(d, k_name),
        });
    }
    out
}

/// Bundle id, name and executable path of a process.
fn app_of_pid(pid: u32, fallback_name: &str) -> AppInfo {
    let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32);
    match app {
        Some(a) => {
            let bundle = a.bundleIdentifier().map(|s| s.to_string());
            let name = a
                .localizedName()
                .map(|s| s.to_string())
                .unwrap_or_else(|| fallback_name.to_string());
            let exe = a
                .executableURL()
                .and_then(|u| u.path())
                .map(|s| s.to_string());
            AppInfo::from_macos(bundle.as_deref(), &name, exe.as_deref())
        }
        None => AppInfo::from_macos(None, fallback_name, None),
    }
}

fn self_app() -> AppInfo {
    AppInfo {
        id: "this-app".into(),
        name: "this app".into(),
        exe_name: String::new(),
        bundle_id: None,
    }
}

/// Nothing but the desktop, which Finder draws.
fn desktop_target() -> Target {
    Target {
        pids: Vec::new(),
        app: AppInfo::from_macos(Some("com.apple.finder"), "Finder", None),
        elevated: false,
        window_title: None,
        window_id: 0,
        window_rect: None,
        console: false,
    }
}

/// The frontmost application's pid, read on the main thread (where NSWorkspace keeps it
/// current).
fn frontmost_pid(main: &dyn MainThread) -> Option<u32> {
    run_on_main(main, MAIN_THREAD_TIMEOUT, || {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|a| a.processIdentifier() as u32)
    })
    .ok()
    .flatten()
}

struct MacInjector {
    main: Arc<dyn MainThread>,
    me: SelfProcess,
}

impl MacInjector {
    fn target_for_pid(&self, pid: u32, owner: &str, window: Option<&WinInfo>) -> Target {
        if self.me.owns_any(&[pid]) {
            return Target {
                pids: vec![pid],
                app: self_app(),
                elevated: false,
                window_title: None,
                window_id: window.map_or(0, |w| u64::from(w.number)),
                window_rect: window.map(|w| w.bounds),
                console: false,
            };
        }
        Target {
            pids: vec![pid],
            app: app_of_pid(pid, owner),
            elevated: false,
            window_title: window.and_then(|w| w.name.clone()),
            window_id: window.map_or(0, |w| u64::from(w.number)),
            window_rect: window.map(|w| w.bounds),
            console: false,
        }
    }

    /// The application in front. `keyboard`: the one keyboard input reaches, which is the
    /// application Accessibility reports as focused when that differs (a non-activating
    /// panel); both pids are then in the target, so either being this app refuses it.
    fn frontmost_target(&self, keyboard: bool) -> Result<Target, InputError> {
        let front = frontmost_pid(&*self.main);
        let focused = if keyboard { ax_focused_pid() } else { None };
        let pid = focused
            .or(front)
            .ok_or_else(|| InputError::NoTarget("no application is in front right now".into()))?;
        let windows = window_list();
        let win = windows
            .iter()
            .find(|w| w.pid == pid && w.layer == 0)
            .or_else(|| windows.iter().find(|w| w.pid == pid));
        let owner = win.map(|w| w.owner.clone()).unwrap_or_default();
        let mut target = self.target_for_pid(pid, &owner, win);
        if let Some(f) = front
            && !target.pids.contains(&f)
        {
            target.pids.push(f);
        }
        Ok(target)
    }

    fn enigo_send(&self, event: &InputEvent, gate: &Gate) -> Result<(), InputError> {
        let release = event.is_release();
        let event = event.clone();
        let gate = gate.clone();
        let step = move || {
            // Checked on the main thread, right before enigo sends, so an event queued
            // before Stop cannot land after Stop's releases (which also run here).
            if !gate.is_open() {
                return Err(InputError::Stopped);
            }
            with_enigo(|e| enigo_event(e, &event))
        };
        // A press, move or click the main thread did not get to in time is abandoned
        // (never sent late, after its target check); a release still goes out late.
        if release {
            run_on_main_even_late(&*self.main, MAIN_THREAD_TIMEOUT, step)?
        } else {
            run_on_main(&*self.main, MAIN_THREAD_TIMEOUT, step)?
        }
    }
}

thread_local! {
    /// The main thread's enigo, created on first use (after the permission screen).
    static ENIGO: RefCell<Option<enigo::Enigo>> = const { RefCell::new(None) };
}

fn with_enigo<R>(
    f: impl FnOnce(&mut enigo::Enigo) -> Result<R, InputError>,
) -> Result<R, InputError> {
    ENIGO.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            let settings = enigo::Settings {
                release_keys_when_dropped: true,
                open_prompt_to_get_permissions: false,
                ..Default::default()
            };
            let e = enigo::Enigo::new(&settings).map_err(|e| match e {
                enigo::NewConError::NoPermission => InputError::NoPermission(
                    "Accessibility permission is missing: allow this app in System Settings → Privacy & Security → Accessibility.".into(),
                ),
                other => InputError::Platform(format!("input is unavailable: {other}")),
            })?;
            *slot = Some(e);
        }
        match slot.as_mut() {
            Some(e) => f(e),
            None => Err(InputError::Platform("input is unavailable".into())),
        }
    })
}

fn enigo_key(k: Key) -> Result<enigo::Key, InputError> {
    use enigo::Key as E;
    Ok(match k {
        Key::Shift => E::Shift,
        Key::Control => E::Control,
        Key::Alt => E::Option,
        Key::Meta => E::Meta,
        Key::Enter => E::Return,
        Key::Tab => E::Tab,
        Key::Escape => E::Escape,
        Key::Backspace => E::Backspace,
        Key::Delete => E::Delete,
        Key::Space => E::Space,
        Key::Up => E::UpArrow,
        Key::Down => E::DownArrow,
        Key::Left => E::LeftArrow,
        Key::Right => E::RightArrow,
        Key::Home => E::Home,
        Key::End => E::End,
        Key::PageUp => E::PageUp,
        Key::PageDown => E::PageDown,
        // Mac keyboards have Help where PC keyboards have Insert.
        Key::Insert => E::Help,
        Key::CapsLock => E::CapsLock,
        Key::PrintScreen => {
            return Err(InputError::Platform(
                "Mac keyboards have no Print Screen key; use cmd+shift+3".into(),
            ));
        }
        Key::F(n) => match n {
            1 => E::F1,
            2 => E::F2,
            3 => E::F3,
            4 => E::F4,
            5 => E::F5,
            6 => E::F6,
            7 => E::F7,
            8 => E::F8,
            9 => E::F9,
            10 => E::F10,
            11 => E::F11,
            12 => E::F12,
            13 => E::F13,
            14 => E::F14,
            15 => E::F15,
            16 => E::F16,
            17 => E::F17,
            18 => E::F18,
            19 => E::F19,
            20 => E::F20,
            _ => return Err(InputError::Platform(format!("F{n} is not supported"))),
        },
        Key::Char(c) => E::Unicode(c),
    })
}

/// [0.6.5 E9.1] Pointer state kept on the main thread for macOS CGEvent mouse moves,
/// drags and double-click click-state counting at exact fractional display points.
#[derive(Debug, Clone)]
struct PointerState {
    last_point: GlobalPoint,
    held_button: Option<MouseButton>,
    last_click: Option<(MouseButton, GlobalPoint, std::time::Instant, i64)>,
}

impl Default for PointerState {
    fn default() -> Self {
        Self {
            last_point: GlobalPoint::new(0.0, 0.0),
            held_button: None,
            last_click: None,
        }
    }
}

/// Default macOS double-click interval fallback (0.5 s) and max drift (4 pt).
const DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(500);
const DOUBLE_CLICK_MAX_DRIFT_PT: f64 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct PlannedMouseEvent {
    event_type: CGEventType,
    point: (f64, f64),
    button: CGMouseButton,
    click_state: Option<i64>,
}

fn cg_button(button: MouseButton) -> CGMouseButton {
    match button {
        MouseButton::Left => CGMouseButton::Left,
        MouseButton::Right => CGMouseButton::Right,
        MouseButton::Middle => CGMouseButton::Center,
    }
}

impl PointerState {
    /// Whether a button event belongs at the live cursor rather than where this app last moved
    /// the pointer: no move came before it, or it releases a button the user holds (Stop
    /// releases those as well), wherever the user has dragged to since.
    fn needs_live_point(&self, button: MouseButton, down: bool) -> bool {
        self.last_point == GlobalPoint::new(0.0, 0.0) || (!down && self.held_button != Some(button))
    }

    fn plan_move(&mut self, to: GlobalPoint) -> PlannedMouseEvent {
        self.last_point = to;
        let (event_type, button) = match self.held_button {
            Some(MouseButton::Left) => (CGEventType::LeftMouseDragged, CGMouseButton::Left),
            Some(MouseButton::Right) => (CGEventType::RightMouseDragged, CGMouseButton::Right),
            Some(MouseButton::Middle) => (CGEventType::OtherMouseDragged, CGMouseButton::Center),
            None => (CGEventType::MouseMoved, CGMouseButton::Left),
        };
        PlannedMouseEvent {
            event_type,
            point: to.points(),
            button,
            click_state: None,
        }
    }

    fn plan_button(
        &mut self,
        button: MouseButton,
        down: bool,
        now: std::time::Instant,
        double_click_interval: Duration,
    ) -> PlannedMouseEvent {
        let point = self.last_point;
        let click_state = if down {
            self.held_button = Some(button);
            let count = match self.last_click {
                Some((prev_btn, prev_pt, prev_at, prev_count))
                    if prev_btn == button
                        && now.saturating_duration_since(prev_at) <= double_click_interval
                        && (point.x - prev_pt.x).hypot(point.y - prev_pt.y)
                            <= DOUBLE_CLICK_MAX_DRIFT_PT =>
                {
                    prev_count + 1
                }
                _ => 1,
            };
            self.last_click = Some((button, point, now, count));
            Some(count)
        } else {
            if self.held_button == Some(button) {
                self.held_button = None;
            }
            self.last_click
                .filter(|(b, _, _, _)| *b == button)
                .map(|(_, _, _, c)| c)
        };
        let event_type = match (button, down) {
            (MouseButton::Left, true) => CGEventType::LeftMouseDown,
            (MouseButton::Left, false) => CGEventType::LeftMouseUp,
            (MouseButton::Right, true) => CGEventType::RightMouseDown,
            (MouseButton::Right, false) => CGEventType::RightMouseUp,
            (MouseButton::Middle, true) => CGEventType::OtherMouseDown,
            (MouseButton::Middle, false) => CGEventType::OtherMouseUp,
        };
        PlannedMouseEvent {
            event_type,
            point: point.points(),
            button: cg_button(button),
            click_state,
        }
    }
}

/// Builds a `CGEvent` for a planned mouse event without posting it (called by production
/// and by unit tests alike).
fn build_mouse_cgevent(plan: PlannedMouseEvent) -> Result<CFRetained<CGEvent>, InputError> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState);
    let pt = CGPoint::new(plan.point.0, plan.point.1);
    let ev = CGEvent::new_mouse_event(source.as_deref(), plan.event_type, pt, plan.button)
        .ok_or_else(|| InputError::Platform("could not build CGEvent for pointer input".into()))?;
    if let Some(count) = plan.click_state {
        CGEvent::set_integer_value_field(Some(&ev), CGEventField::MouseEventClickState, count);
    }
    Ok(ev)
}

/// The event flags of the modifiers `held` through enigo.
fn held_flags(held: &[enigo::Key]) -> CGEventFlags {
    use enigo::Key as E;
    let mut flags = CGEventFlags(0);
    for key in held {
        flags |= match key {
            E::Shift => CGEventFlags::MaskShift,
            E::Control => CGEventFlags::MaskControl,
            E::Option => CGEventFlags::MaskAlternate,
            E::Meta => CGEventFlags::MaskCommand,
            _ => CGEventFlags(0),
        };
    }
    flags
}

/// Adds the modifiers this app holds: a mouse event's own source may only know the hardware
/// keys, and Cmd-click would then arrive as a plain click.
fn add_flags(ev: &CGEvent, held: CGEventFlags) {
    CGEvent::set_flags(Some(ev), CGEvent::flags(Some(ev)) | held);
}

thread_local! {
    static POINTER: RefCell<PointerState> = RefCell::new(PointerState::default());
}

fn post_mouse_event(event: &InputEvent, held: CGEventFlags) -> Result<(), InputError> {
    if !accessibility_granted() {
        return Err(InputError::NoPermission(
            "Accessibility permission is missing: allow this app in System Settings → Privacy & Security → Accessibility.".into(),
        ));
    }
    let plan = POINTER.with(|cell| {
        let mut st = cell.borrow_mut();
        match event {
            InputEvent::Move { to } => st.plan_move(*to),
            InputEvent::Button { button, down } => {
                if st.needs_live_point(*button, *down)
                    && let Some(ev) = CGEvent::new(None)
                {
                    let loc = CGEvent::location(Some(&ev));
                    st.last_point = GlobalPoint::new(loc.x, loc.y);
                }
                st.plan_button(
                    *button,
                    *down,
                    std::time::Instant::now(),
                    DOUBLE_CLICK_INTERVAL,
                )
            }
            _ => unreachable!("post_mouse_event called for non-mouse event"),
        }
    });
    let ev = build_mouse_cgevent(plan)?;
    add_flags(&ev, held);
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&ev));
    Ok(())
}

fn enigo_event(e: &mut enigo::Enigo, event: &InputEvent) -> Result<(), InputError> {
    use enigo::{Axis, Direction, Keyboard, Mouse};
    let dir = |down: bool| {
        if down {
            Direction::Press
        } else {
            Direction::Release
        }
    };
    let r = match event {
        InputEvent::Move { .. } | InputEvent::Button { .. } => {
            return post_mouse_event(event, held_flags(&e.held().0));
        }
        InputEvent::Scroll { dx, dy } => {
            // enigo: positive scrolls down / right.
            let mut r = Ok(());
            if *dy != 0 {
                r = e.scroll(*dy, Axis::Vertical);
            }
            if r.is_ok() && *dx != 0 {
                r = e.scroll(*dx, Axis::Horizontal);
            }
            r
        }
        InputEvent::Key {
            key: Key::Char(c),
            down,
        } => {
            return send_char(e, *c, *down, |held, chord| {
                let command = held.contains(&enigo::Key::Meta);
                mac_char_key(*c, command, chord, |state| layout_key(*c, state))
            });
        }
        InputEvent::Key { key, down } => e.key(enigo_key(*key)?, dir(*down)),
        InputEvent::Text { text } => e.text(text),
    };
    r.map_err(|err| InputError::Platform(err.to_string()))
}

impl Injector for MacInjector {
    fn target_at(&self, p: GlobalPoint) -> Result<Target, InputError> {
        let click_through = self.me.click_through_windows();
        let windows = window_list();
        match hit_test(&windows, p, |pid| self.me.owns_any(&[pid]), &click_through) {
            Hit::Window(i) | Hit::SelfBeneath(i) => {
                let w = &windows[i];
                return Ok(self.target_for_pid(w.pid, &w.owner, Some(w)));
            }
            // The menu bar shows the menus of the application in front.
            Hit::MenuBar => return self.frontmost_target(false),
            Hit::Desktop => {}
        }
        Ok(desktop_target())
    }

    fn keyboard_target(&self) -> Result<Target, InputError> {
        self.frontmost_target(true)
    }

    fn target_at_behind(
        &self,
        p: GlobalPoint,
        me: &SelfProcess,
    ) -> Result<Option<Target>, InputError> {
        let windows = window_list();
        Ok(
            match hit_test_behind(&windows, p, |pid| me.owns_any(&[pid])) {
                Hit::Window(i) => {
                    let w = &windows[i];
                    Some(self.target_for_pid(w.pid, &w.owner, Some(w)))
                }
                // The menu bar shows the menus of the application in front, which stays this
                // app when its window is minimised.
                Hit::MenuBar | Hit::SelfBeneath(_) => None,
                Hit::Desktop => Some(desktop_target()),
            },
        )
    }

    fn keyboard_target_behind(&self, me: &SelfProcess) -> Result<Option<Target>, InputError> {
        let windows = window_list();
        Ok(front_window(&windows, |pid| me.owns_any(&[pid])).map(|i| {
            let w = &windows[i];
            self.target_for_pid(w.pid, &w.owner, Some(w))
        }))
    }

    fn bring_to_front(
        &self,
        window: &WindowRef,
        me: &SelfProcess,
        gate: &Gate,
    ) -> Result<bool, InputError> {
        if me.owns_any(&[window.pid]) {
            return Ok(false);
        }
        let pid = window.pid as i32;
        let mine = me.pids();
        let gate = gate.clone();
        // AppKit, on the main thread, where Stop also brings this app's window back: only
        // while this app is the frontmost application and Stop was not pressed, checked in
        // the same step. Activates the application (its key and main windows come
        // forward); a process that quit fails the lookup.
        run_on_main(&*self.main, MAIN_THREAD_TIMEOUT, move || {
            let front_is_mine = NSWorkspace::sharedWorkspace()
                .frontmostApplication()
                .is_some_and(|a| {
                    u32::try_from(a.processIdentifier()).is_ok_and(|p| mine.contains(&p))
                });
            if !front_is_mine || !gate.is_open() {
                return false;
            }
            NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
                .filter(|a| !a.isTerminated())
                .is_some_and(|a| a.activateWithOptions(NSApplicationActivationOptions::empty()))
        })
    }

    fn cursor(&self) -> Option<GlobalPoint> {
        let e = CGEvent::new(None)?;
        let p = CGEvent::location(Some(&e));
        Some(GlobalPoint::new(p.x, p.y))
    }

    fn time_since_input(&self) -> Option<Duration> {
        // kCGAnyInputEventType is (CGEventType)~0.
        let secs = CGEventSource::seconds_since_last_event_type(
            CGEventSourceStateID::HIDSystemState,
            CGEventType(u32::MAX),
        );
        Duration::try_from_secs_f64(secs).ok()
    }

    fn send(&self, event: &InputEvent, gate: &Gate) -> Result<(), InputError> {
        self.enigo_send(event, gate)
    }

    fn is_pressed(&self, what: Pressable) -> Option<bool> {
        let state = CGEventSourceStateID::CombinedSessionState;
        Some(match what {
            Pressable::Button(b) => CGEventSource::button_state(
                state,
                match b {
                    MouseButton::Left => CGMouseButton::Left,
                    MouseButton::Right => CGMouseButton::Right,
                    MouseButton::Middle => CGMouseButton::Center,
                },
            ),
            Pressable::Key(k) => {
                let flags = CGEventSource::flags_state(state);
                let mask = match k {
                    Key::Shift => CGEventFlags::MaskShift,
                    Key::Control => CGEventFlags::MaskControl,
                    Key::Alt => CGEventFlags::MaskAlternate,
                    Key::Meta => CGEventFlags::MaskCommand,
                    _ => return None,
                };
                flags.contains(mask)
            }
        })
    }

    fn mac_keys(&self) -> bool {
        true
    }
}

struct MacCapture {
    main: Arc<dyn MainThread>,
    me: SelfProcess,
}

fn sck_error(err: *mut NSError) -> String {
    // SAFETY: a non-null error from a completion handler is a valid NSError.
    match unsafe { err.as_ref() } {
        Some(e) => e.localizedDescription().to_string(),
        None => "ScreenCaptureKit returned nothing".into(),
    }
}

/// Captures one display with ScreenCaptureKit (macOS 14+), leaving out every window of
/// the given processes.
fn capture_sck(
    display: CGDirectDisplayID,
    size: (u32, u32),
    exclude: &[u32],
) -> Result<CFRetained<CGImage>, CaptureError> {
    let (tx, rx) = sync_channel::<Result<SendBox<Retained<SCShareableContent>>, String>>(1);
    let handler = RcBlock::new(move |content: *mut SCShareableContent, err: *mut NSError| {
        // SAFETY: a non-null content pointer is a valid SCShareableContent; retaining it
        // keeps it alive after the handler returns.
        let r = match unsafe { Retained::retain(content) } {
            Some(c) => Ok(SendBox(c)),
            None => Err(sck_error(err)),
        };
        let _ = tx.send(r);
    });
    // SAFETY: the handler matches the declared block signature and lives until called.
    unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&handler) };
    let content = rx
        .recv_timeout(SCK_TIMEOUT)
        .map_err(|_| CaptureError::Platform("ScreenCaptureKit did not answer".into()))?
        .map_err(CaptureError::Platform)?
        .0;
    // SAFETY: plain getters on a valid SCShareableContent.
    let (displays, apps) = unsafe { (content.displays(), content.applications()) };
    let Some(scd) = displays
        .to_vec()
        .into_iter()
        // SAFETY: plain getter.
        .find(|d| unsafe { d.displayID() } == display)
    else {
        return Err(CaptureError::NoMonitor);
    };
    let excluded: Vec<Retained<SCRunningApplication>> = apps
        .to_vec()
        .into_iter()
        // SAFETY: plain getter.
        .filter(|a| exclude.contains(&(unsafe { a.processID() } as u32)))
        .collect();
    let excluded = NSArray::from_retained_slice(&excluded);
    let no_windows: Retained<NSArray<SCWindow>> = NSArray::new();
    // SAFETY: a freshly allocated filter initialised with valid objects.
    let filter = unsafe {
        SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
            SCContentFilter::alloc(),
            &scd,
            &excluded,
            &no_windows,
        )
    };
    // SAFETY: plain setters on a fresh configuration.
    let config = unsafe {
        let c = SCStreamConfiguration::new();
        c.setWidth(size.0 as usize);
        c.setHeight(size.1 as usize);
        c.setShowsCursor(false);
        c.setCapturesAudio(false);
        c
    };
    let (tx, rx) = sync_channel::<Result<SendBox<CFRetained<CGImage>>, String>>(1);
    let handler = RcBlock::new(move |image: *mut CGImage, err: *mut NSError| {
        let r = match NonNull::new(image) {
            // SAFETY: a non-null CGImage from the handler; retained to outlive it.
            Some(p) => Ok(SendBox(unsafe { CFRetained::retain(p) })),
            None => Err(sck_error(err)),
        };
        let _ = tx.send(r);
    });
    // SAFETY: valid filter, configuration and handler (macOS 14+, checked by the caller).
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &config,
            Some(&handler),
        )
    };
    Ok(rx
        .recv_timeout(SCK_TIMEOUT)
        .map_err(|_| CaptureError::Platform("ScreenCaptureKit did not answer".into()))?
        .map_err(CaptureError::Platform)?
        .0)
}

/// macOS 13: composites every on-screen window except this app's, over the display.
#[allow(deprecated)]
fn capture_legacy(bounds: CGRect, exclude: &[u32]) -> Result<CFRetained<CGImage>, CaptureError> {
    let mut ids: Vec<*const c_void> = window_list()
        .into_iter()
        .filter(|w| !exclude.contains(&w.pid))
        .map(|w| w.number as usize as *const c_void)
        .collect();
    // SAFETY: an array of raw window ids with no callbacks, as
    // CGWindowListCreateImageFromArray expects; `ids` outlives the call.
    let array =
        unsafe { CFArray::new(None, ids.as_mut_ptr(), ids.len() as isize, std::ptr::null()) }
            .ok_or_else(|| CaptureError::Platform("could not build the window list".into()))?;
    // SAFETY: valid bounds and window array.
    unsafe {
        objc2_core_graphics::CGWindowListCreateImageFromArray(
            bounds,
            &array,
            CGWindowImageOption::BestResolution,
        )
    }
    .ok_or_else(|| CaptureError::Platform("the screen could not be read".into()))
}

/// Draws a CGImage into an RGBA buffer of its own size.
fn rgba_of(image: &CGImage) -> Result<(u32, u32, Vec<u8>), CaptureError> {
    let w = CGImage::width(Some(image));
    let h = CGImage::height(Some(image));
    if w == 0 || h == 0 {
        return Err(CaptureError::Platform("the screenshot is empty".into()));
    }
    let mut buf = vec![0u8; w * h * 4];
    let space = CGColorSpace::new_device_rgb();
    // SAFETY: buf holds exactly w*h*4 bytes, rows of w*4 bytes; the context does not
    // outlive buf (dropped below before buf is returned).
    let ctx = unsafe {
        CGBitmapContextCreate(
            buf.as_mut_ptr().cast(),
            w,
            h,
            8,
            w * 4,
            space.as_deref(),
            CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0,
        )
    }
    .ok_or_else(|| CaptureError::Platform("could not read the screenshot's pixels".into()))?;
    CGContext::draw_image(
        Some(&ctx),
        CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)),
        Some(image),
    );
    drop(ctx);
    Ok((w as u32, h as u32, buf))
}

/// [0.6.5 E9.4] Strips control characters from an OS display name and caps it at 64
/// characters, because screen names reach the model.
fn clean_screen_name(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(64)
        .collect();
    (!cleaned.is_empty()).then_some(cleaned)
}

fn fallback_screen_name(builtin: bool, index: usize) -> String {
    if builtin {
        "Built-in display".into()
    } else {
        format!("Display {}", index + 1)
    }
}

fn resolve_screen_name(localized: Option<&str>, builtin: bool, index: usize) -> String {
    localized
        .and_then(clean_screen_name)
        .unwrap_or_else(|| fallback_screen_name(builtin, index))
}

/// [0.6.5 E9.4] Reads `NSScreen.localizedName` keyed by `NSScreenNumber` on the main
/// thread (with the existing main-thread timeout); returns empty on failure or timeout so
/// callers fall back cleanly to the old names.
fn nsscreen_localized_names(
    main: &dyn MainThread,
) -> std::collections::HashMap<CGDirectDisplayID, String> {
    run_on_main(main, MAIN_THREAD_TIMEOUT, || {
        let mut names = std::collections::HashMap::new();
        let Some(mtm) = MainThreadMarker::new() else {
            return names;
        };
        let screens = NSScreen::screens(mtm);
        let key = NSString::from_str("NSScreenNumber");
        for screen in screens.iter() {
            let desc = screen.deviceDescription();
            let Some(val) = desc.objectForKey(&key) else {
                continue;
            };
            let Ok(num) = val.downcast::<NSNumber>() else {
                continue;
            };
            let id = num.unsignedIntValue() as CGDirectDisplayID;
            let name = screen.localizedName().to_string();
            if let Some(cleaned) = clean_screen_name(&name) {
                names.insert(id, cleaned);
            }
        }
        names
    })
    .unwrap_or_default()
}

impl Capture for MacCapture {
    fn monitors(&self) -> Result<Vec<MonitorInfo>, CaptureError> {
        let mut ids = [0 as CGDirectDisplayID; 32];
        let mut n = 0u32;
        // SAFETY: ids has room for 32 entries and n receives the count.
        let err = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) };
        if err != CGError::Success {
            return Err(CaptureError::Platform(format!(
                "the display list is unavailable (error {})",
                err.0
            )));
        }
        let main_id = CGMainDisplayID();
        let localized = nsscreen_localized_names(&*self.main);
        let mut out = Vec::new();
        for (i, &id) in ids.iter().take(n as usize).enumerate() {
            let b = CGDisplayBounds(id);
            let mode = CGDisplayCopyDisplayMode(id);
            let px = CGDisplayMode::pixel_width(mode.as_deref()) as f64;
            let ppu = if b.size.width > 0.0 && px > 0.0 {
                px / b.size.width
            } else {
                1.0
            };
            out.push(MonitorInfo {
                id,
                name: resolve_screen_name(
                    localized.get(&id).map(String::as_str),
                    CGDisplayIsBuiltin(id),
                    i,
                ),
                bounds: Rect::new(b.origin.x, b.origin.y, b.size.width, b.size.height),
                pixels_per_unit: ppu,
                ui_scale: ppu,
                primary: id == main_id,
            });
        }
        Ok(out)
    }

    fn capture(&self, monitor: &MonitorInfo) -> Result<Captured, CaptureError> {
        if !screen_recording_granted() {
            return Err(CaptureError::NoPermission(
                "Screen Recording permission is missing: allow this app in System Settings → Privacy & Security → Screen Recording.".into(),
            ));
        }
        let exclude = self.me.pids();
        let image = if objc2::available!(macos = 14.0) {
            capture_sck(monitor.id, monitor.pixel_size(), &exclude)?
        } else {
            let b = monitor.bounds;
            capture_legacy(
                CGRect::new(CGPoint::new(b.x, b.y), CGSize::new(b.width, b.height)),
                &exclude,
            )?
        };
        let (width, height, rgba) = rgba_of(&image)?;
        Ok(Captured {
            width,
            height,
            rgba,
            self_excluded: true,
            note: None,
        })
    }

    fn foreground_window_rect(&self) -> Option<Rect> {
        let pid = frontmost_pid(&*self.main)?;
        window_list()
            .into_iter()
            .find(|w| w.pid == pid && w.layer == 0)
            .map(|w| w.bounds)
    }

    fn cursor_position(&self) -> Option<GlobalPoint> {
        let e = CGEvent::new(None)?;
        let p = CGEvent::location(Some(&e));
        Some(GlobalPoint::new(p.x, p.y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_point_click_is_not_rounded() {
        let mut st = PointerState::default();
        let moved = st.plan_move(GlobalPoint::new(100.5, 240.5));
        assert_eq!(moved.point, (100.5, 240.5));
        let ev = build_mouse_cgevent(moved).unwrap();
        let loc = CGEvent::location(Some(&ev));
        assert!((loc.x - 100.5).abs() < 1e-6);
        assert!((loc.y - 240.5).abs() < 1e-6);

        let now = std::time::Instant::now();
        let down = st.plan_button(MouseButton::Left, true, now, DOUBLE_CLICK_INTERVAL);
        assert_eq!(down.point, (100.5, 240.5));
        let ev_down = build_mouse_cgevent(down).unwrap();
        let loc_down = CGEvent::location(Some(&ev_down));
        assert!((loc_down.x - 100.5).abs() < 1e-6);
        assert!((loc_down.y - 240.5).abs() < 1e-6);
    }

    #[test]
    fn a_move_with_the_left_button_held_is_a_drag() {
        let mut st = PointerState::default();
        let now = std::time::Instant::now();
        st.plan_move(GlobalPoint::new(10.5, 20.5));
        st.plan_button(MouseButton::Left, true, now, DOUBLE_CLICK_INTERVAL);
        let drag = st.plan_move(GlobalPoint::new(50.5, 80.5));
        assert_eq!(drag.event_type, CGEventType::LeftMouseDragged);
        assert_eq!(drag.point, (50.5, 80.5));
        let ev = build_mouse_cgevent(drag).unwrap();
        assert_eq!(CGEvent::r#type(Some(&ev)), CGEventType::LeftMouseDragged);

        st.plan_button(MouseButton::Left, false, now, DOUBLE_CLICK_INTERVAL);
        let after = st.plan_move(GlobalPoint::new(60.0, 90.0));
        assert_eq!(after.event_type, CGEventType::MouseMoved);
    }

    #[test]
    fn mouse_events_carry_the_modifiers_this_app_holds() {
        let mut st = PointerState::default();
        st.plan_move(GlobalPoint::new(10.0, 20.0));
        let now = std::time::Instant::now();
        let down = st.plan_button(MouseButton::Left, true, now, DOUBLE_CLICK_INTERVAL);
        let ev = build_mouse_cgevent(down).unwrap();
        add_flags(&ev, held_flags(&[enigo::Key::Meta, enigo::Key::Shift]));
        let flags = CGEvent::flags(Some(&ev));
        assert!(flags.contains(CGEventFlags::MaskCommand | CGEventFlags::MaskShift));
        assert_eq!(held_flags(&[enigo::Key::Return]), CGEventFlags(0));
    }

    #[test]
    fn releasing_a_button_the_user_holds_happens_at_the_live_cursor() {
        let mut st = PointerState::default();
        assert!(st.needs_live_point(MouseButton::Left, true));
        st.plan_move(GlobalPoint::new(300.0, 400.0));
        assert!(!st.needs_live_point(MouseButton::Left, true));
        // The user drags; this app pressed nothing.
        assert!(st.needs_live_point(MouseButton::Left, false));
        let now = std::time::Instant::now();
        st.plan_button(MouseButton::Left, true, now, DOUBLE_CLICK_INTERVAL);
        assert!(!st.needs_live_point(MouseButton::Left, false));
        assert!(st.needs_live_point(MouseButton::Right, false));
    }

    #[test]
    fn a_second_click_soon_after_counts_as_a_double_click() {
        let mut st = PointerState::default();
        let t0 = std::time::Instant::now();
        st.plan_move(GlobalPoint::new(200.5, 300.5));
        let down1 = st.plan_button(MouseButton::Left, true, t0, DOUBLE_CLICK_INTERVAL);
        assert_eq!(down1.click_state, Some(1));
        st.plan_button(MouseButton::Left, false, t0, DOUBLE_CLICK_INTERVAL);

        let t1 = t0 + Duration::from_millis(120);
        let down2 = st.plan_button(MouseButton::Left, true, t1, DOUBLE_CLICK_INTERVAL);
        assert_eq!(down2.click_state, Some(2));
        let ev2 = build_mouse_cgevent(down2).unwrap();
        assert_eq!(
            CGEvent::integer_value_field(Some(&ev2), CGEventField::MouseEventClickState),
            2
        );
        st.plan_button(MouseButton::Left, false, t1, DOUBLE_CLICK_INTERVAL);

        // After the interval expires, click count resets to 1.
        let t2 = t1 + Duration::from_secs(2);
        let down3 = st.plan_button(MouseButton::Left, true, t2, DOUBLE_CLICK_INTERVAL);
        assert_eq!(down3.click_state, Some(1));
    }

    #[test]
    fn screen_name_falls_back_when_none() {
        assert_eq!(resolve_screen_name(None, true, 0), "Built-in display");
        assert_eq!(resolve_screen_name(None, false, 1), "Display 2");
        assert_eq!(resolve_screen_name(Some("   \n\t "), false, 2), "Display 3");
    }

    #[test]
    fn a_screen_name_is_cleaned_and_capped() {
        assert_eq!(
            resolve_screen_name(Some("Studio\x07 Display\nEvil"), false, 0),
            "Studio DisplayEvil"
        );
        let long = "A".repeat(120);
        let resolved = resolve_screen_name(Some(&long), false, 0);
        assert_eq!(resolved.chars().count(), 64);
    }
}
