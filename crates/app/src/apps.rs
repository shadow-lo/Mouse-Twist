//! Which programs are running, and which one is being used.

use std::collections::BTreeMap;
use std::sync::RwLock;

use mousetwist_core::menu::file_name;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
};
use windows::core::{BOOL, PWSTR, w};

/// Programs in which the wheel stays closed, in lower case.
static EXCLUDED: RwLock<Vec<String>> = RwLock::new(Vec::new());

pub fn set_excluded(names: &[String]) {
    if let Ok(mut excluded) = EXCLUDED.write() {
        *excluded = names.iter().map(|name| name.to_lowercase()).collect();
    }
}

/// True if the program being used is one of the excluded ones. Called by the
/// mouse hook, so it must be quick.
pub fn excluded_in_front() -> bool {
    let Ok(excluded) = EXCLUDED.read() else { return false };
    !excluded.is_empty()
        && program_of(unsafe { GetForegroundWindow() }).is_some_and(|name| excluded.contains(&name.to_lowercase()))
}

/// File name of the program that owns a window.
fn program_of(window: HWND) -> Option<String> {
    let name = program(process_of(window)?)?;
    if !name.eq_ignore_ascii_case("ApplicationFrameHost.exe") {
        return Some(name);
    }
    // Windows draws the frame of store apps; the app itself is inside.
    let inside = unsafe { FindWindowExW(Some(window), None, w!("Windows.UI.Core.CoreWindow"), None) };
    inside.ok().and_then(process_of).and_then(program).or(Some(name))
}

fn process_of(window: HWND) -> Option<u32> {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut id)) };
    (id != 0).then_some(id)
}

fn program(id: u32) -> Option<String> {
    // Programs with copy or cheat protection may refuse to be opened. The list
    // of all processes knows their names too, but is slower to read.
    opened(id).or_else(|| listed(id))
}

fn opened(id: u32) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let result = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        result.ok()?;
    }
    Some(file_name(&String::from_utf16_lossy(&path[..length as usize])).to_string())
}

fn listed(id: u32) -> Option<String> {
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        while more && entry.th32ProcessID != id {
            more = Process32NextW(list, &mut entry).is_ok();
        }
        let _ = CloseHandle(list);
        more.then(|| text(&entry.szExeFile))
    }
}

/// Programs with a window: file name and title, sorted by file name.
pub fn running() -> Vec<(String, String)> {
    let mut found: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut windows: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut windows as isize)) };
    for window in windows {
        let title = title(window);
        if title.is_empty() || process_of(window) == Some(unsafe { GetCurrentProcessId() }) {
            continue;
        }
        if let Some(name) = program_of(window) {
            // The first window is the one used last.
            found.entry(name.to_lowercase()).or_insert((name, title));
        }
    }
    found.into_values().collect()
}

unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
    let mut cloaked = 0u32;
    unsafe {
        // Suspended store apps have windows that count as visible but are not.
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<u32>() as u32);
        if IsWindowVisible(window).as_bool() && cloaked == 0 {
            // SAFETY: `running` passes its list, which lives until EnumWindows returns.
            (*(list.0 as *mut Vec<HWND>)).push(window);
        }
    }
    true.into()
}

fn title(window: HWND) -> String {
    let mut buffer = [0u16; 200];
    unsafe { GetWindowTextW(window, &mut buffer) };
    text(&buffer)
}

fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ways_find_the_same_name() {
        let id = std::process::id();
        let own = std::env::current_exe().unwrap();
        assert_eq!(opened(id), Some(own.file_name().unwrap().to_string_lossy().into_owned()));
        assert_eq!(listed(id), opened(id));
        assert_eq!(program(u32::MAX), None);
        assert_eq!(program_of(HWND::default()), None);
    }

    #[test]
    fn the_system_process_is_found_although_it_cannot_be_opened() {
        assert_eq!(program(4).as_deref(), Some("System"));
    }

    #[test]
    fn running_programs_are_listed_once() {
        let programs = running();
        let mut names: Vec<_> = programs.iter().map(|(name, _)| name.to_lowercase()).collect();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count);
        assert!(programs.iter().all(|(name, title)| !name.is_empty() && !title.is_empty()));
    }
}
