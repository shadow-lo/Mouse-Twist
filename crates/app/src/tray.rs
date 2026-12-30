//! Notification area icon and its menu.
//!
//! An open menu blocks its thread, so the tray has a thread of its own and the
//! wheel keeps working meanwhile.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::mark::{self, Ground};
use crate::{hook, launch};

const MSG_ICON: u32 = WM_APP + 1;
const MSG_MENU: u32 = WM_APP + 2;

static ICON: AtomicIsize = AtomicIsize::new(0);
/// Sent by Explorer after a restart, when all icons are gone.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

/// What the menu needs to know about the rest of the program.
struct Links {
    config: PathBuf,
    main: isize,
    quit: u32,
}

static LINKS: OnceLock<Links> = OnceLock::new();

#[derive(Clone, Copy)]
pub struct Tray(isize);

impl Tray {
    /// Shows the icon. "Çıkış" posts the message `quit` to `main`.
    pub fn start(config: PathBuf, main: HWND, quit: u32) -> Result<Self> {
        let _ = LINKS.set(Links { config, main: main.0 as isize, quit });
        let (ready, started) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let window = create_window();
            let _ = ready.send(window.as_ref().map(|window| Self(window.0 as isize)).map_err(Clone::clone));
            let Ok(window) = window else { return };
            add_icon(window);
            let mut msg = MSG::default();
            while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
                if msg.message == MSG_MENU {
                    show_menu(window)
                } else {
                    unsafe { DispatchMessageW(&msg) };
                }
            }
        });
        started.recv().expect("tray thread stopped before reporting")
    }

    pub fn notify(self, title: &str, text: &str) {
        let mut data = icon_data(self.window());
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_WARNING;
        copy(title, &mut data.szInfoTitle);
        copy(text, &mut data.szInfo);
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
        #[cfg(debug_assertions)]
        eprintln!("{title}: {text}");
    }

    pub fn remove(self) {
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &icon_data(self.window())) };
    }

    pub fn window(self) -> HWND {
        HWND(self.0 as _)
    }
}

fn icon_data(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, ..Default::default() }
}

/// Copies text into a fixed buffer, cut to fit and always closed with a zero.
fn copy(text: &str, buffer: &mut [u16]) {
    let room = buffer.len() - 1;
    buffer.fill(0);
    let mut at = 0;
    for c in text.chars() {
        if at + c.len_utf16() > room {
            break;
        }
        at += c.encode_utf16(&mut buffer[at..]).len();
    }
}

fn with_tip(window: HWND) -> NOTIFYICONDATAW {
    let mut data = icon_data(window);
    data.uFlags = NIF_TIP;
    copy(if hook::paused() { "MouseTwist (duraklatıldı)" } else { "MouseTwist" }, &mut data.szTip);
    data
}

fn add_icon(window: HWND) {
    let mut data = with_tip(window);
    data.uFlags |= NIF_ICON | NIF_MESSAGE;
    data.uCallbackMessage = MSG_ICON;
    data.hIcon = HICON(ICON.load(Relaxed) as _);
    let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
}

fn show_menu(window: HWND) {
    const SETTINGS: usize = 1;
    const PAUSE: usize = 2;
    const QUIT: usize = 3;
    let Some(links) = LINKS.get() else { return };
    let choice = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let check = if hook::paused() { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING, SETTINGS, w!("Ayarlar"));
        let _ = AppendMenuW(menu, MF_STRING | check, PAUSE, w!("Duraklat"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, QUIT, w!("Çıkış"));
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Otherwise the menu would stay open after a click elsewhere.
        let _ = SetForegroundWindow(window);
        let choice =
            TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, None, window, None);
        let _ = DestroyMenu(menu);
        choice.0 as usize
    };
    match choice {
        SETTINGS => launch::open_settings(&links.config, Tray(window.0 as isize)),
        PAUSE => {
            hook::set_paused(!hook::paused());
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &with_tip(window)) };
        }
        QUIT => {
            let _ = unsafe { PostMessageW(Some(HWND(links.main as _)), links.quit, WPARAM(0), LPARAM(0)) };
        }
        _ => {}
    }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        MSG_ICON => {
            if matches!(lparam.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU) {
                // Explorer waits for this call, so the menu opens afterwards.
                let _ = unsafe { PostMessageW(Some(window), MSG_MENU, WPARAM(0), LPARAM(0)) };
            }
            LRESULT(0)
        }
        _ if message != 0 && message == TASKBAR_CREATED.load(Relaxed) => {
            add_icon(window);
            LRESULT(0)
        }
        // The colours of Windows have changed.
        WM_SETTINGCHANGE if lparam.0 != 0 => {
            if unsafe { PCWSTR(lparam.0 as _).to_string() }.is_ok_and(|area| area == "ImmersiveColorSet") {
                renew_icon(window);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn create_window() -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
        ICON.store(create_icon()?.0 as isize, Relaxed);
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: w!("MouseTwistTray"),
            ..Default::default()
        };
        RegisterClassW(&class);
        // Never shown. A message-only window would miss "TaskbarCreated".
        let style = WS_EX_TOOLWINDOW;
        CreateWindowExW(style, class.lpszClassName, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)
    }
}

/// The logo, as it can be seen on this taskbar.
fn create_icon() -> Result<HICON> {
    let side = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let ground = if light_taskbar() { Ground::Light } else { Ground::Dark };
    let mut pixels = mark::pixels(side as usize, ground);
    pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    // The alpha channel decides what is visible, the mask is unused.
    let mask = vec![0u8; ((side + 15) / 16 * 2 * side) as usize];
    unsafe { CreateIcon(None, side, side, 1, 32, mask.as_ptr(), pixels.as_ptr()) }
}

fn light_taskbar() -> bool {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let (mut light, mut size) = (0u32, size_of::<u32>() as u32);
    let target = Some((&raw mut light).cast());
    let name = w!("SystemUsesLightTheme");
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, target, Some(&mut size)) }.is_ok()
        && light != 0
}

/// Draws the icon again, for example after a change between light and dark.
fn renew_icon(window: HWND) {
    let Ok(icon) = create_icon() else { return };
    let old = ICON.swap(icon.0 as isize, Relaxed);
    let mut data = icon_data(window);
    data.uFlags = NIF_ICON;
    data.hIcon = icon;
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        let _ = DestroyIcon(HICON(old as _));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_is_drawn_for_every_ground() {
        let side = 64;
        for (ground, ring) in [(Ground::Dark, 0xED), (Ground::Light, 0x16), (Ground::Tile, 0xED)] {
            let pixels = mark::pixels(side, ground);
            let pixel = |x: usize, y: usize| &pixels[(y * side + x) * 4..][..4];
            assert_eq!(pixels.len(), side * side * 4);
            assert_eq!(pixel(0, 0)[3], 0, "{ground:?}");
            // The middle is a hole, the blade at the lower left belongs to the
            // ring and the one at the upper right is the chosen one.
            assert_eq!(pixel(30, 34)[3], if ground == Ground::Tile { 255 } else { 0 }, "{ground:?}");
            assert_eq!(pixel(18, 48), [ring, ring, ring + 2, 255], "{ground:?}");
            assert_eq!(pixel(44, 16), [0xF0, 0x64, 0x2B, 255], "{ground:?}");
        }
    }

    #[test]
    fn long_text_is_cut_and_closed() {
        let mut buffer = [7u16; 5];
        copy("şğüıöç", &mut buffer);
        assert_eq!(String::from_utf16(&buffer).unwrap(), "şğüı\0");
        copy("abc😀", &mut buffer);
        assert_eq!(String::from_utf16(&buffer).unwrap(), "abc\0\0");
    }
}
