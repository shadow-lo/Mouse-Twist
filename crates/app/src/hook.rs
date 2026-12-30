//! Global mouse hook on its own thread.
//!
//! Windows drops a low-level hook that answers too slowly, so the callback only
//! decides whether to swallow the event and posts it to the UI thread.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU64, Ordering::Relaxed};

use mousetwist_core::config::Button;
use mousetwist_core::geometry::Point;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_XDOWN,
    MOUSEEVENTF_XUP, MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, HHOOK, MSG, MSLLHOOKSTRUCT, PostMessageW, SetTimer, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_TIMER, WM_XBUTTONDOWN, WM_XBUTTONUP, XBUTTON1, XBUTTON2,
};
use windows::core::Result;

use crate::apps;

pub const MSG_PRESS: u32 = WM_APP + 1;
pub const MSG_MOVE: u32 = WM_APP + 2;
pub const MSG_RELEASE: u32 = WM_APP + 3;
/// Mouse buttons and wheel while the menu is open.
pub const MSG_CLICK: u32 = WM_APP + 4;
pub const MSG_RIGHT_CLICK: u32 = WM_APP + 5;
/// Carries the distance in `wParam`.
pub const MSG_SCROLL: u32 = WM_APP + 6;

/// Tags the clicks we send ourselves so the hook lets them through.
const REPLAY_TAG: usize = 0x4D54_5457;
/// The system never reports a dropped hook, so it is reinstalled regularly.
const REINSTALL_MS: u32 = 30_000;

static TRIGGER: AtomicU8 = AtomicU8::new(Button::X2 as u8);
static PAUSED: AtomicBool = AtomicBool::new(false);
static TARGET: AtomicIsize = AtomicIsize::new(0);
static HELD: AtomicBool = AtomicBool::new(false);
static MOVE_PENDING: AtomicBool = AtomicBool::new(false);
static CURSOR: AtomicU64 = AtomicU64::new(0);
static OPEN: AtomicBool = AtomicBool::new(false);
static LATCHED: AtomicBool = AtomicBool::new(false);
/// Presses of these buttons were hidden, so their releases must be too.
static LEFT_HIDDEN: AtomicBool = AtomicBool::new(false);
static RIGHT_HIDDEN: AtomicBool = AtomicBool::new(false);

pub fn set_trigger(button: Button) {
    TRIGGER.store(button as u8, Relaxed);
}

/// While paused, the trigger button only has its normal function.
pub fn set_paused(paused: bool) {
    PAUSED.store(paused, Relaxed);
}

pub fn paused() -> bool {
    PAUSED.load(Relaxed)
}

/// While the menu is open its wheel turns pages. While it is latched, it also
/// follows the cursor and takes left and right clicks.
pub fn set_menu(open: bool, latched: bool) {
    OPEN.store(open, Relaxed);
    LATCHED.store(latched, Relaxed);
}

/// True from a hidden press until its release.
pub fn held() -> bool {
    HELD.load(Relaxed)
}

fn is_trigger(button: Button) -> bool {
    TRIGGER.load(Relaxed) == button as u8
}

/// The button of a press or release, and whether it is a press.
fn button_event(message: u32, event: &MSLLHOOKSTRUCT) -> Option<(Button, bool)> {
    let side = || if (event.mouseData >> 16) as u16 == XBUTTON1 { Button::X1 } else { Button::X2 };
    match message {
        WM_MBUTTONDOWN => Some((Button::Middle, true)),
        WM_MBUTTONUP => Some((Button::Middle, false)),
        WM_XBUTTONDOWN => Some((side(), true)),
        WM_XBUTTONUP => Some((side(), false)),
        _ => None,
    }
}

fn pack(p: POINT) -> u64 {
    (p.x as u32 as u64) | ((p.y as u32 as u64) << 32)
}

fn unpack(bits: u64) -> Point {
    Point::new(bits as u32 as i32 as f32, (bits >> 32) as u32 as i32 as f32)
}

/// Position carried by `MSG_PRESS` and `MSG_RELEASE`.
pub fn message_point(lparam: LPARAM) -> Point {
    unpack(lparam.0 as u64)
}

/// Latest position for `MSG_MOVE`. Moves are merged while one is still queued.
pub fn take_move() -> Point {
    MOVE_PENDING.store(false, Relaxed);
    unpack(CURSOR.load(Relaxed))
}

fn post(message: u32, point: POINT) -> bool {
    post_with(message, 0, point)
}

fn post_with(message: u32, value: isize, point: POINT) -> bool {
    let target = HWND(TARGET.load(Relaxed) as _);
    unsafe { PostMessageW(Some(target), message, WPARAM(value as usize), LPARAM(pack(point) as isize)) }.is_ok()
}

/// Takes a click if the menu waits for one.
fn take_click(hidden: &AtomicBool, message: u32, point: POINT) -> bool {
    let take = LATCHED.load(Relaxed) && post(message, point);
    hidden.store(take, Relaxed);
    take
}

/// Returns true if other programs must not see the event.
fn handle(message: u32, event: &MSLLHOOKSTRUCT) -> bool {
    if message == WM_MOUSEMOVE {
        if held() || LATCHED.load(Relaxed) {
            CURSOR.store(pack(event.pt), Relaxed);
            if !MOVE_PENDING.swap(true, Relaxed) && !post(MSG_MOVE, event.pt) {
                MOVE_PENDING.store(false, Relaxed);
            }
        }
        return false;
    }
    match message {
        WM_LBUTTONDOWN => return take_click(&LEFT_HIDDEN, MSG_CLICK, event.pt),
        WM_RBUTTONDOWN => return take_click(&RIGHT_HIDDEN, MSG_RIGHT_CLICK, event.pt),
        WM_LBUTTONUP => return LEFT_HIDDEN.swap(false, Relaxed),
        WM_RBUTTONUP => return RIGHT_HIDDEN.swap(false, Relaxed),
        WM_MOUSEWHEEL if OPEN.load(Relaxed) => {
            // The high word is a signed distance.
            return post_with(MSG_SCROLL, (event.mouseData >> 16) as i16 as isize, event.pt);
        }
        _ => {}
    }
    match button_event(message, event) {
        Some((button, true))
            if is_trigger(button) && !paused() && (OPEN.load(Relaxed) || !apps::excluded_in_front()) =>
        {
            let sent = post(MSG_PRESS, event.pt);
            HELD.store(sent, Relaxed);
            sent
        }
        // A release is hidden only if its press was hidden too.
        Some((button, false)) if is_trigger(button) && HELD.swap(false, Relaxed) => {
            post(MSG_RELEASE, event.pt);
            true
        }
        _ => false,
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION Windows passes a valid MSLLHOOKSTRUCT.
        let event = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        if event.dwExtraInfo != REPLAY_TAG && handle(wparam.0 as u32, event) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn install() -> Result<HHOOK> {
    unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), Some(GetModuleHandleW(None)?.into()), 0) }
}

/// Starts the hook thread and waits until the hook is installed.
pub fn start(target: HWND) -> Result<()> {
    TARGET.store(target.0 as isize, Relaxed);
    let (ready, started) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut hook = install();
        let failed = hook.is_err();
        let _ = ready.send(hook.as_ref().map(|_| ()).map_err(Clone::clone));
        if failed {
            return;
        }
        unsafe { SetTimer(None, 0, REINSTALL_MS, None) };
        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            if msg.message == WM_TIMER && !HELD.load(Relaxed) {
                if let Ok(old) = hook {
                    let _ = unsafe { UnhookWindowsHookEx(old) };
                }
                hook = install();
            }
        }
    });
    started.recv().expect("hook thread stopped before reporting")
}

/// Sends the swallowed click so the button keeps its normal function.
pub fn replay_click() {
    let (data, down, up) = if is_trigger(Button::Middle) {
        (0, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP)
    } else {
        let side = if is_trigger(Button::X1) { XBUTTON1 } else { XBUTTON2 };
        (side.into(), MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP)
    };
    let input = |flags: MOUSE_EVENT_FLAGS| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { mouseData: data, dwFlags: flags, dwExtraInfo: REPLAY_TAG, ..Default::default() },
        },
    };
    unsafe { SendInput(&[input(down), input(up)], size_of::<INPUT>() as i32) };
}
