<div align="center">

<img src="docs/images/logo.svg" width="96" height="96" alt="MouseTwist logo" />

# MouseTwist

**A wheel of shortcuts that opens at your mouse cursor.**

Hold a side button, move to a slice, let go. Programs, folders, websites, shortcuts and music are one short movement away.

![Beta](https://img.shields.io/badge/status-beta-F0642B) ![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-2B2B30) [![CI](https://github.com/shadow-lo/Mouse-Twist/actions/workflows/ci.yml/badge.svg)](https://github.com/shadow-lo/Mouse-Twist/actions/workflows/ci.yml) [![MIT license](https://img.shields.io/badge/license-MIT-2B2B30)](LICENSE)

[**Download (Windows)**](https://github.com/shadow-lo/Mouse-Twist/releases) · [Features](#features) · [Security](#security-and-privacy) · [Development](#development) · [Türkçe](README.tr.md)

<img src="docs/images/demo.gif" alt="The wheel opens, a slice is chosen and the media group unfolds" width="460" />

</div>

---

> [!NOTE]
> **MouseTwist is in beta.** It works, but it is new and has been tried on few computers so far. The interface is in Turkish for now, an English one is planned, and the settings file may still change between versions. If something goes wrong, please [open an issue](https://github.com/shadow-lo/Mouse-Twist/issues).

## Why MouseTwist?

- **One movement.** Press, move, release. After a few days your hand knows the direction and you stop looking.
- **It stays out of the way.** A short press of the button still does its normal job, and the wheel never takes the focus from the window you work in.
- **An outer arc for more.** A folder slice also offers its newest files, a program can be started as administrator, a group holds up to 12 more items.
- **Everything is yours to change.** Slices, button, icons, colours and shape, in a settings window with a live preview.
- **Small.** Rust and Direct2D, one program file of about 6 MB. No installer, no account, no background service.

## Screens

<table>
  <tr>
    <td width="50%"><img src="docs/images/settings.png" alt="Adding something to the wheel" /></td>
    <td width="50%"><img src="docs/images/button.png" alt="Choosing the mouse button" /></td>
  </tr>
  <tr>
    <td><b>The wheel.</b> Pick what to add, or drop files, folders and shortcuts straight onto the wheel.</td>
    <td><b>The button.</b> Forward, back or middle; hold or click; and the programs in which the wheel stays closed.</td>
  </tr>
  <tr>
    <td colspan="2"><img src="docs/images/themes.png" alt="The themes Twist, Onyx and Glass" /></td>
  </tr>
  <tr>
    <td colspan="2"><b>Three themes.</b> Twist, Onyx and Glass. Copy one to make your own.</td>
  </tr>
</table>

## Features

| | |
|---|---|
| **Programs** | Picked from a searchable list of everything installed, Microsoft Store apps included. Their logos are grey in the wheel and get their colours back when chosen. |
| **Files and folders** | Open, show in the Explorer, copy the path, open with another program, open a terminal there, or pick one of the newest files. |
| **Websites** | Any address, opened in your usual browser. |
| **Keyboard and text** | Press a shortcut such as `Ctrl+Shift+S`, or type a saved text without touching the clipboard. |
| **Music and system** | Play, skip, volume, screenshot, lock, show the desktop, minimise the window. |
| **PowerShell** | Run a command unseen or in a window that stays open. |
| **Groups** | Up to 12 items in one slice, shown on the outer arc. |
| **Two ways to open** | Hold and release, or click once and keep the wheel open. The mouse wheel turns the pages of a long arc. |
| **Games** | List the programs in which the button should only do its normal job. |
| **Themes** | Colours, shape, gaps and animations. Themes are small text files you can share. |
| **Undo** | Every change is saved at once, and `Ctrl+Z` takes it back. |

## Installation

1. Download the zip file from the [releases page](https://github.com/shadow-lo/Mouse-Twist/releases) and unpack it to a folder of its own.
2. Start `mousetwist.exe`. Its icon appears near the clock, on Windows 11 behind the `^` arrow at first.
3. Hold the forward side button. The last slice, **Ayarlar**, opens the settings.

> Windows SmartScreen may warn about the program because it isn't code-signed yet. Click "More info", then "Run anyway". The release page lists the SHA-256 checksum of the zip file.

**To remove it,** switch off *Windows ile başlat* (start with Windows) in the settings, quit from the icon near the clock, then delete the folder and `%APPDATA%\MouseTwist`.

## Security and privacy

- **Nothing is sent anywhere.** There is no telemetry, no account and no update check. The program contains no code for network connections; a website slice only hands the address to your browser.
- **The mouse, not the keyboard.** To notice the button, MouseTwist sees mouse events. It has no keyboard hook and records nothing. `Esc` is claimed only while the wheel is open.
- **No administrator rights.** It runs with your normal rights and never needs more. Starting a program as administrator goes through the usual Windows prompt.
- **Windows keeps warning.** Opening a file that came from the internet shows the same security warning as in the Explorer.
- **Only Windows' own libraries.** Library files that lie next to the program, for example in a downloads folder, are not loaded.
- **The screen.** The Glass theme blurs what is behind the wheel. That picture stays in memory and is dropped when the wheel closes.
- **What it writes:** its settings and themes in `%APPDATA%\MouseTwist`, and, only if you switch them on, two registry values of your user: start with Windows, and show the icon beside the clock.

**Keep in mind:** saved texts are stored unencrypted in the settings file, so do not put passwords in them. A PowerShell slice can do whatever you can, so only add commands you understand.

**Limits:** while a window that runs as administrator is in front, Windows does not pass mouse buttons on, so the wheel does not open. 64-bit Windows 10 and 11 only.

## Settings file

Everything in the settings window is also in `%APPDATA%\MouseTwist\config.toml`, a commented text file. Changes apply as soon as you save, and a mistake is reported while the last valid settings stay in use.

```toml
[[slices]]
label = "Projects"
action = { type = "folder", path = 'D:\Projects' }

[[slices]]
label = "Save"
icon = "save"
action = { type = "hotkey", keys = "Ctrl+S" }
```

## Development

Requirements: a current stable [Rust](https://rustup.rs) and the Visual Studio Build Tools with the Windows SDK.

```powershell
cargo run --release        # start the wheel
cargo test --workspace     # run the tests
```

| Folder | Contents |
|---|---|
| `crates/core` | Geometry, state machine, settings and themes, without anything specific to Windows |
| `crates/app` | Mouse hook, Direct2D drawing, actions, notification icon and the settings window (egui) |
| `themes` | The built-in themes |

Architecture and roadmap (in Turkish): [PLAN.md](PLAN.md).

### Publishing a release

1. Change the version in `Cargo.toml` and the text in `docs/release-notes.md`, then commit.
2. Push a tag with the same version, such as `v0.1.0`.
3. GitHub Actions tests and builds the program and prepares a draft release with the zip file and its checksum.

## License

[MIT](LICENSE)
