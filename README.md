<p align="center">
  <img src="assets/readme/icon.png" width="110" alt="Edgelume icon">
</p>

<h1 align="center">Edgelume</h1>

<h3 align="center">A better taskbar for Windows 10 and 11</h3>

<p align="center">
  <a href="https://github.com/tiktakonly5-pixel/Edgelume/releases"><img src="https://img.shields.io/badge/download-latest-4c8bf5" alt="Download"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-2b2b2b" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/made%20with-Rust-2b2b2b" alt="Made with Rust">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-free%2C%20no%20reselling-2b2b2b" alt="License"></a>
</p>

<p align="center">
  <img src="assets/readme/hero.png" width="850" alt="The Edgelume taskbar with the calendar open">
</p>

Edgelume replaces the Windows taskbar with one you can make your own. It's one small file, there is nothing to install, and you can go back to the Windows taskbar any time.

## Get it

1. Download `Edgelume.exe` from [Releases](https://github.com/tiktakonly5-pixel/Edgelume/releases).
2. Put it in a folder where it can stay, and open it.
3. Pick your look, or press **Skip**.

> **Windows shows a blue warning?** The app isn't signed yet. Press **More info**, then **Run anyway**.

Tested on Windows 10, not on Windows 11 yet.

## What it does

- **Widgets:** weather, music, clock, calendar, notes, Steam games, AI limits, followers and more
- **Start menu and search:** finds apps, files and settings, and does quick maths
- **Alt + Tab and notifications:** in the same look as your bar
- **Tools:** copy text from the screen, pick a colour, take a screenshot
- **Clipboard history and a file shelf:** drop files on the bar, take them out later
- **Animations:** windows fly into their icon when you minimize them

There is more in the [guide](GUIDE.md).

## Make it yours

Colours, corners, sizes, fonts, icons, animations: you can change nearly everything and see it right away.

<p align="center">
  <img src="assets/readme/themes.png" width="850" alt="Six different themes">
</p>

| Settings | Sound |
|---|---|
| <img src="assets/readme/settings.png" alt="The settings"> | <img src="assets/readme/sound.png" alt="The sound panel"> |

## Good to know

| | |
|---|---|
| **Move a widget** | Hold it for 1 second, then drag |
| **More options** | Right-click a widget or the bar |
| **Go back to Windows** | Open Edgelume, then **General > Windows default** |
| **Taskbar is gone?** | Run `Edgelume.exe --restore` |
| **Your settings** | Saved on your PC, in `%LOCALAPPDATA%\Edgelume` |

Edgelume has no account and no ads. It goes online for things like weather, updates and the services you add. More in the [privacy policy](PRIVACY.md).

## Build it

You need [Rust](https://rustup.rs) and the Windows SDK.

```
cargo build --release
```

Want to share your build? This keeps your Windows user name out of the file (PowerShell):

```powershell
$env:CARGO_ENCODED_RUSTFLAGS = "-C", "target-feature=+crt-static", "--remap-path-prefix=$env:USERPROFILE=~" -join [char]31
cargo build --release
```

## License

Free to use, change and share. You can't sell it. ([MIT with Commons Clause](LICENSE))

Weather from [Open-Meteo](https://open-meteo.com). Fonts and logos are listed in [THIRD_PARTY.md](THIRD_PARTY.md).
