//! Carries out what was chosen in the wheel.

use std::cmp::Reverse;
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use mousetwist_core::config::{Action, MediaKey, SystemCommand, is_shell_name};
use mousetwist_core::menu::{Run, Tab, file_name};
use windows::Win32::Foundation::{ERROR_CANCELLED, HANDLE, HWND};
use windows::Win32::Globalization::{CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM, SearchPathW};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY, VK_LWIN, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
    VK_RETURN, VK_SHIFT, VK_TAB, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows::Win32::UI::Shell::{
    OAIF_EXEC, OPENASINFO, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_UNICODE, SHELLEXECUTEINFOW,
    SHGetNameFromIDList, SHOpenWithDialog, SHParseDisplayName, SIGDN_FILESYSPATH, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetForegroundWindow, GetWindowLongW, SW_MINIMIZE, SW_SHOWNORMAL, ShowWindowAsync, WS_MINIMIZEBOX,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::tray::Tray;

/// Three pages of the outer arc.
const MAX_RECENT: usize = 12;

type Outcome = Result<(), String>;

pub fn run(label: &str, run: &Run, config: &Path, tray: Tray) {
    let start = |job: Box<dyn FnOnce() -> Outcome + Send>| in_background(label, tray, job);
    match run.clone() {
        Run::Action(action) => match action {
            Action::Hotkey { keys } => send_keys(&keys.keys),
            Action::Media { key } => send_keys(&[media_key(key).0]),
            Action::System { command } => system(command),
            Action::App { path, args, .. } => start(Box::new(move || open(&expand(&path), &expand(&args)))),
            Action::File { path } => start(Box::new(move || open(&expand(&path), ""))),
            Action::Folder { path } => start(Box::new(move || open_folder(&path))),
            Action::Url { url } => start(Box::new(move || open(&url, ""))),
            Action::Text { text } => send(&typing(&text)),
            Action::Command { command, window: false } => start(Box::new(move || run_hidden(&command))),
            Action::Command { command, window: true } => start(Box::new(move || run_in_window(&command))),
            Action::Settings => open_settings(config, tray),
            // A group only has tabs.
            Action::Group { .. } => {}
        },
        Run::Admin { path, args } => {
            start(Box::new(move || execute(Some("runas"), &expand(&path), &expand(&args), None)));
        }
        Run::Reveal { path } => {
            start(Box::new(move || open(&expand(EXPLORER), &format!("/select,\"{}\"", locate(&path)?))));
        }
        Run::CopyPath { path } => start(Box::new(move || copy(&locate(&path)?, tray.window()))),
        Run::OpenWith { path } => start(Box::new(move || open_with(&locate(&path)?))),
        Run::Terminal { path } => start(Box::new(move || open_terminal(&locate(&path)?))),
        Run::Found { path } => start(Box::new(move || open(&path, ""))),
        // Handled by the open wheel itself.
        Run::List(_) | Run::Set(_) => {}
    }
}

/// Opens the settings window. It is a process of its own, so that its memory is
/// free again after closing it.
pub fn open_settings(config: &Path, tray: Tray) {
    let args = format!("--settings --config \"{}\"", config.display());
    in_background("Ayarlar", tray, move || {
        let program = std::env::current_exe().map_err(|error| error.to_string())?;
        open(&program.to_string_lossy(), &args)
    });
}

/// Opens the configuration file in Notepad, because `.toml` usually has no
/// program assigned to it.
pub fn edit_file(config: &Path) -> Outcome {
    open(&expand(NOTEPAD), &format!("\"{}\"", config.display()))
}

/// Opening can wait for a sleeping disk or the network, so the wheel does not
/// wait for it.
fn in_background(label: &str, tray: Tray, job: impl FnOnce() -> Outcome + Send + 'static) {
    allow_foreground();
    let label = label.to_string();
    std::thread::spawn(move || {
        if let Err(error) = with_com(job) {
            tray.notify(&format!("Çalışmadı: {label}"), &error);
        }
    });
}

/// The Windows shell functions need COM on the thread that calls them.
pub fn with_com<T>(job: impl FnOnce() -> T) -> T {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let result = job();
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    result
}

fn media_key(key: MediaKey) -> VIRTUAL_KEY {
    match key {
        MediaKey::Previous => VK_MEDIA_PREV_TRACK,
        MediaKey::Play => VK_MEDIA_PLAY_PAUSE,
        MediaKey::Next => VK_MEDIA_NEXT_TRACK,
        MediaKey::Mute => VK_VOLUME_MUTE,
        MediaKey::VolumeUp => VK_VOLUME_UP,
        MediaKey::VolumeDown => VK_VOLUME_DOWN,
    }
}

fn system(command: SystemCommand) {
    match command {
        SystemCommand::Screenshot => send_keys(&[VK_LWIN.0, VK_SHIFT.0, b'S'.into()]),
        SystemCommand::Desktop => send_keys(&[VK_LWIN.0, b'D'.into()]),
        SystemCommand::Lock => {
            let _ = unsafe { LockWorkStation() };
        }
        SystemCommand::Minimize => unsafe {
            // The wheel never takes focus, so this is the window being used.
            let window = GetForegroundWindow();
            // The desktop and the taskbar do not have this style.
            if GetWindowLongW(window, GWL_STYLE) as u32 & WS_MINIMIZEBOX.0 != 0 {
                let _ = ShowWindowAsync(window, SW_MINIMIZE);
            }
        },
    }
}

fn open(path: &str, args: &str) -> Outcome {
    execute(None, path, args, None)
}

pub fn open_folder(path: &str) -> Outcome {
    let mut path = expand(path);
    // "shell:Downloads" and similar names are resolved by Windows.
    if !is_shell_name(&path) {
        if !Path::new(&path).is_dir() {
            return Err(format!("Klasör bulunamadı: {path}"));
        }
        // Without it, a program called "Projeler.exe" could open instead.
        if !path.ends_with('\\') {
            path.push('\\');
        }
    }
    open(&path, "")
}

/// Windows Terminal if it is installed, otherwise PowerShell.
fn open_terminal(folder: &str) -> Outcome {
    if !Path::new(folder).is_dir() {
        return Err(format!("Klasör bulunamadı: {folder}"));
    }
    execute(None, &expand(TERMINAL), "-d .", Some(folder))
        .or_else(|_| execute(None, &expand(POWERSHELL), "", Some(folder)))
}

/// Without `folder`, a program starts in its own folder, as it expects.
fn execute(verb: Option<&str>, path: &str, args: &str, folder: Option<&str>) -> Outcome {
    let folder = match (folder, Path::new(path).parent()) {
        (Some(folder), _) => folder.into(),
        (None, Some(parent)) if Path::new(path).is_absolute() => parent.as_os_str().to_owned(),
        _ => std::env::var_os("USERPROFILE").unwrap_or_default(),
    };
    let verb = verb.map(HSTRING::from);
    let (file, args, folder) = (HSTRING::from(path), HSTRING::from(args), HSTRING::from(folder.as_os_str()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // NOASYNC: this thread ends right after the call.
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC | SEE_MASK_UNICODE,
        lpVerb: verb.as_ref().map_or(PCWSTR::null(), |verb| PCWSTR(verb.as_ptr())),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        lpDirectory: PCWSTR(folder.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    outcome(unsafe { ShellExecuteExW(&mut info) }, path)
}

// Full paths, because Windows looks for a bare name in the folder the program
// starts in first. A file called "wt.exe" among the downloads would be started
// instead of the terminal.
const EXPLORER: &str = r"%SystemRoot%\explorer.exe";
const NOTEPAD: &str = r"%SystemRoot%\System32\notepad.exe";
const TERMINAL: &str = r"%LOCALAPPDATA%\Microsoft\WindowsApps\wt.exe";
/// Every Windows has it.
const POWERSHELL: &str = r"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe";

/// Waits until the command is over and reports it if it failed.
fn run_hidden(command: &str) -> Outcome {
    let mut powershell = Command::new(expand(POWERSHELL));
    powershell.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", command]);
    powershell.creation_flags(CREATE_NO_WINDOW.0).current_dir(expand("%USERPROFILE%"));
    powershell.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let output = powershell.output().map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let errors = console_text(&output.stderr);
    // The first line says what is wrong, the others where.
    let error = errors.lines().map(str::trim).find(|line| !line.is_empty()).map(str::to_string);
    Err(error.unwrap_or_else(|| format!("Komut hata verdi ({})", output.status.code().unwrap_or_default())))
}

/// The window stays open, so that the result can be read. Started by the
/// Windows shell, because a child process would write to the console that
/// MouseTwist itself was started from.
fn run_in_window(command: &str) -> Outcome {
    let args = format!("-NoLogo -NoProfile -NoExit -Command {}", quoted(command));
    execute(None, &expand(POWERSHELL), &args, Some(&expand("%USERPROFILE%")))
}

/// One argument of a command line, as Windows programs read it.
fn quoted(text: &str) -> String {
    let mut quoted = String::from("\"");
    let mut backslashes = 0;
    for c in text.chars() {
        if c == '"' {
            // Backslashes count as such only in front of a quotation mark.
            quoted.extend(std::iter::repeat_n('\\', backslashes + 1));
        }
        backslashes = if c == '\\' { backslashes + 1 } else { 0 };
        quoted.push(c);
    }
    quoted.extend(std::iter::repeat_n('\\', backslashes));
    quoted.push('"');
    quoted
}

/// Console programs write in the old code page of the system language.
fn console_text(bytes: &[u8]) -> String {
    let mut buffer = vec![0; bytes.len()];
    let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    let length = match bytes {
        [] => 0,
        _ => unsafe { MultiByteToWideChar(CP_OEMCP, flags, bytes, Some(&mut buffer)) },
    };
    String::from_utf16_lossy(&buffer[..length as usize])
}

/// Lets the user pick a program for the file.
fn open_with(path: &str) -> Outcome {
    let file = HSTRING::from(path);
    let info = OPENASINFO { pcszFile: PCWSTR(file.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_EXEC };
    outcome(unsafe { SHOpenWithDialog(None, &info) }, path)
}

fn outcome(result: windows::core::Result<()>, path: &str) -> Outcome {
    match result {
        // The user closed the dialog or refused the administrator prompt.
        Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => Ok(()),
        result => result.map_err(|error| format!("{}\n{path}", error.message())),
    }
}

/// Full path of an existing file or folder, from a path as it is written in
/// the configuration file. Also finds "shell:" folders and programs that are
/// given only by name.
fn locate(path: &str) -> Result<String, String> {
    let path = expand(path);
    let found = if is_shell_name(&path) {
        shell_folder(&path)
    } else if Path::new(&path).is_absolute() {
        Some(path.clone())
    } else {
        search(&path)
    };
    found.filter(|found| Path::new(found).exists()).ok_or(format!("Bulunamadı: {path}"))
}

/// Name by which the Windows shell knows a program, from its path as it is
/// written in the configuration file.
pub fn shell_name(path: &str) -> Result<String, String> {
    let expanded = expand(path);
    if is_shell_name(&expanded) { Ok(expanded) } else { locate(path) }
}

fn shell_folder(name: &str) -> Option<String> {
    unsafe {
        let mut id = std::ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(name), None, &mut id, 0, None).ok()?;
        let path = SHGetNameFromIDList(id, SIGDN_FILESYSPATH);
        CoTaskMemFree(Some(id as _));
        let path = path.ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        text
    }
}

fn search(name: &str) -> Option<String> {
    let name = HSTRING::from(name);
    let mut buffer = vec![0; 1024];
    let length = unsafe { SearchPathW(None, &name, w!(".exe"), Some(&mut buffer), None) } as usize;
    // A larger value is the size that would have been needed.
    (1..buffer.len()).contains(&length).then(|| String::from_utf16_lossy(&buffer[..length]))
}

fn copy(text: &str, owner: HWND) -> Outcome {
    let failed = |error: windows::core::Error| format!("Pano kullanılamadı: {}", error.message());
    // Another program may be using the clipboard for a moment.
    let mut tries = 0;
    while let Err(error) = unsafe { OpenClipboard(Some(owner)) } {
        tries += 1;
        if tries == 20 {
            return Err(failed(error));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let result = unsafe { fill_clipboard(text) };
    let _ = unsafe { CloseClipboard() };
    result.map_err(failed)
}

/// The clipboard must be open.
unsafe fn fill_clipboard(text: &str) -> windows::core::Result<()> {
    const UNICODE_TEXT: u32 = 13;
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        EmptyClipboard()?;
        let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(text.as_slice()))?;
        let target = GlobalLock(memory) as *mut u16;
        if target.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        target.copy_from_nonoverlapping(text.as_ptr(), text.len());
        let _ = GlobalUnlock(memory);
        // From here on the memory belongs to the clipboard.
        SetClipboardData(UNICODE_TEXT, Some(HANDLE(memory.0)))?;
    }
    Ok(())
}

/// The newest files directly inside a folder.
pub fn recent_files(folder: &str) -> Result<Vec<Tab>, String> {
    let folder = with_com(|| locate(folder))?;
    let entries = fs::read_dir(&folder).map_err(|error| format!("{folder}: {error}"))?;
    let mut files: Vec<_> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let data = entry.metadata().ok()?;
            let hidden = data.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM).0 != 0;
            (data.is_file() && !hidden).then_some((data.modified().ok()?, entry.path()))
        })
        .collect();
    if files.is_empty() {
        return Err(format!("Klasörde dosya yok: {folder}"));
    }
    files.sort_by_key(|(modified, _)| Reverse(*modified));
    files.truncate(MAX_RECENT);
    let tab = |path: &Path| {
        let path = path.to_string_lossy().into_owned();
        Tab::new(file_name(&path).to_string(), "file", Run::Found { path })
    };
    Ok(files.iter().map(|(_, path)| tab(path)).collect())
}

/// Replaces `%NAME%` with the value of the environment variable.
fn expand(text: &str) -> String {
    let source = HSTRING::from(text);
    unsafe {
        let mut buffer = vec![0; ExpandEnvironmentStringsW(&source, None) as usize];
        let written = ExpandEnvironmentStringsW(&source, Some(&mut buffer)) as usize;
        match written {
            0 => text.to_string(),
            // The count includes the closing zero.
            _ => String::from_utf16_lossy(&buffer[..written.min(buffer.len()) - 1]),
        }
    }
}

/// Windows lets a program bring windows to the front only if it received the
/// latest input. The wheel never has focus, so it sends itself an empty mouse
/// event first; without it new windows would open behind the current one.
fn allow_foreground() {
    let input = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

fn send_keys(keys: &[u16]) {
    send(&combination(keys));
}

/// Presses the keys in order and releases them in the opposite order.
fn combination(keys: &[u16]) -> Vec<INPUT> {
    let input = |code: u16, flags: KEYBD_EVENT_FLAGS| {
        // Without the flag some of these count as their number pad twins.
        let extended = matches!(code, 0x21..=0x28 | 0x2C..=0x2E | 0x5B..=0x5D | 0xAD..=0xB3);
        let flags = if extended { flags | KEYEVENTF_EXTENDEDKEY } else { flags };
        keyboard(KEYBDINPUT { wVk: VIRTUAL_KEY(code), dwFlags: flags, ..Default::default() })
    };
    let down = keys.iter().map(|&code| input(code, KEYBD_EVENT_FLAGS(0)));
    let up = keys.iter().rev().map(|&code| input(code, KEYEVENTF_KEYUP));
    down.chain(up).collect()
}

/// Types a text as if from a keyboard that has every character, so that the
/// clipboard keeps its content.
fn typing(text: &str) -> Vec<INPUT> {
    let mut inputs = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        match unit {
            // Enter alone would send an unfinished message in chat programs.
            0x0A => inputs.extend(combination(&[VK_SHIFT.0, VK_RETURN.0])),
            0x09 => inputs.extend(combination(&[VK_TAB.0])),
            _ => inputs.extend([KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP].map(|flags| {
                keyboard(KEYBDINPUT { wScan: unit, dwFlags: flags | KEYEVENTF_UNICODE, ..Default::default() })
            })),
        }
    }
    inputs
}

fn keyboard(ki: KEYBDINPUT) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

/// Sent in one piece, so that keys of the user cannot get in between.
fn send(inputs: &[INPUT]) {
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_are_expanded() {
        let windows = std::env::var("SystemRoot").unwrap();
        assert_eq!(expand(r"%SystemRoot%\ğüş.txt"), format!(r"{windows}\ğüş.txt"));
        assert_eq!(expand("%NoSuchVariable%"), "%NoSuchVariable%");
        assert_eq!(expand(""), "");
    }

    #[test]
    fn texts_are_typed_without_a_bare_enter() {
        let keys: Vec<_> = typing("ğ\n\t😀")
            .iter()
            .map(|input| unsafe { input.Anonymous.ki })
            .map(|key| (key.wVk.0, key.wScan, key.dwFlags.contains(KEYEVENTF_KEYUP)))
            .collect();
        let (shift, enter, tab) = (VK_SHIFT.0, VK_RETURN.0, VK_TAB.0);
        let letter = |unit| [(0, unit, false), (0, unit, true)];
        let mut expected = letter(0x11F).to_vec();
        expected.extend([(shift, 0, false), (enter, 0, false), (enter, 0, true), (shift, 0, true)]);
        expected.extend([(tab, 0, false), (tab, 0, true)]);
        expected.extend([letter(0xD83D), letter(0xDE00)].concat());
        assert_eq!(keys, expected);
    }

    #[test]
    fn commands_run_and_report_errors() {
        let file = std::env::temp_dir().join(format!("mousetwist ğ'{}.txt", std::process::id()));
        let path = file.display().to_string().replace('\'', "''");
        let command = format!("$a = \"x \\\" + '\"ş\"'\n[IO.File]::WriteAllText('{path}', \"$a|$PWD\")");
        run_hidden(&command).unwrap();
        let written = fs::read_to_string(&file).unwrap();
        fs::remove_file(&file).unwrap();
        assert_eq!(written, format!("x \\\"ş\"|{}", std::env::var("USERPROFILE").unwrap()));
        assert!(run_hidden("Write-Error 'çok kötü ğş'; exit 3").unwrap_err().contains("çok kötü ğş"));
        assert_eq!(run_hidden("exit 3").unwrap_err(), "Komut hata verdi (3)");
        assert!(run_hidden("no-such-command-here").unwrap_err().contains("no-such-command-here"));
    }

    #[test]
    fn arguments_are_quoted() {
        for (text, expected) in [
            ("a b", r#""a b""#),
            (r#"say "x""#, r#""say \"x\"""#),
            (r"C:\a b\", r#""C:\a b\\""#),
            (r#"\""#, r#""\\\"""#),
        ] {
            assert_eq!(quoted(text), expected);
        }
    }

    #[test]
    fn missing_targets_are_reported() {
        assert!(open_folder(r"C:\no\such\folder").unwrap_err().contains("bulunamadı"));
        assert!(open(r"C:\no\such\file.txt", "").is_err());
        assert!(locate(r"C:\no\such\file.txt").is_err());
        assert!(locate("no-such-program-here.exe").is_err());
        assert!(recent_files(r"C:\no\such\folder").is_err());
    }

    #[test]
    fn programs_and_shell_folders_are_located() {
        assert!(locate("notepad").unwrap().to_lowercase().ends_with(r"\notepad.exe"));
        assert!(Path::new(&with_com(|| locate("shell:Personal")).unwrap()).is_dir());
        // A shell folder without a place on the disk.
        assert!(with_com(|| locate("shell:MyComputerFolder")).is_err());
    }

    #[test]
    fn recent_files_are_sorted_and_limited() {
        let folder = std::env::temp_dir().join(format!("mousetwist-test-{}", std::process::id()));
        fs::create_dir_all(folder.join("alt klasör")).unwrap();
        for index in 0..14 {
            let file = fs::File::create(folder.join(format!("{index} %TEMP%.txt"))).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1000 + index)).unwrap();
        }
        let tabs = recent_files(folder.to_str().unwrap());
        fs::remove_dir_all(&folder).unwrap();
        let tabs = tabs.unwrap();
        assert_eq!(tabs.len(), MAX_RECENT);
        assert_eq!(tabs[0].label, "13 %TEMP%.txt");
        assert_eq!(tabs[0].run, Run::Found { path: folder.join("13 %TEMP%.txt").to_str().unwrap().into() });
    }
}
