<p align="center">
  <img src="assets/mark.png" width="96" height="96" alt="">
</p>
<h1 align="center">CursorLite</h1>

CursorLite keeps the mouse pointer inside a game window or on the monitor where the game is running. It applies the limit when the game gains focus and releases the pointer when you switch to an app without a profile.

![CursorLite's Profiles screen showing the cursor area, margins, and check interval](docs/profiles.png)

## Getting started

[Download CursorLite.exe](https://github.com/lorymasia/CursorLite/releases/latest/download/CursorLite.exe) for Windows x64. The app requires Windows App Runtime 2 (x64).

CursorLite starts in English by default. Select **EN** or **IT** in the upper-right corner to switch the interface and system tray menu between English and Italian. CursorLite saves your choice automatically and uses it the next time you start the app.

1. Run `CursorLite.exe` and open **Add game**.
2. Select an open game window or click **Choose .exe** to browse for the game's executable. You can do this even when the game is closed.
3. Open **Profiles**, choose the game window or the entire monitor, and set the margins in pixels. Each margin moves the corresponding boundary inward.

Changes are saved automatically. For numeric fields, press Enter or move to the next field to confirm the value.

**Check every (ms)** controls how often CursorLite checks the limit while a game profile is active. `0` selects an automatic 16 ms interval. If the game releases the pointer or lets it move outside the selected area, CursorLite restores the limit on the next check. A tighter limit set by the game stays in place. Windows timer scheduling can delay a check.

### Importing profiles from a backup

If you have a backup of `settings.json`, go to **Add game → Import profiles** and select the file. CursorLite adds missing games with their saved cursor area, margins, and check interval. Existing profiles and general settings stay unchanged.

You don't need a JSON file to add a game manually.

## Settings

- **Keep running on close** keeps CursorLite in the system tray when you click **X**. Turn it off to exit the app when you close the window.
- **Start with Windows** starts the engine in the background when you sign in. Use the shortcut or the system tray icon to reopen the settings window.
- **Pause shortcut** lets you pause and resume cursor locking with a key combination such as `Ctrl+Alt+F9`. Leave the field blank to disable the shortcut.

CursorLite stores profiles and settings in `%APPDATA%\CursorLite-WinUI\settings.json`.

## Updates

Open **Settings → Check for updates** to check the latest stable GitHub release. **Automatic checks** is off by default. When enabled, opening Settings triggers a check at most once every 24 hours. The tray engine never checks for updates.

Select **What's new** to read the release notes or **Download and install** to update. Keep CursorLite in the foreground until it restarts in the system tray. Profiles, language and shortcuts are kept. The app needs write access to its folder.

CursorLite checks the Windows x64 executable against the size and SHA-256 digest reported by GitHub over HTTPS. This trusts the GitHub repository and is not an independent publisher signature. The old executable stays beside the new one as `CursorLite.exe.<version>.bak`. If the new engine fails to start, CursorLite attempts to restore the previous version. To restore manually, exit CursorLite, move the current executable aside and rename the backup to `CursorLite.exe`.

## Building from source

CursorLite uses Rust, Win32, and WinUI 3. To build and run it on 64-bit Windows, install the following prerequisites.

- Stable Rust with the MSVC toolchain
- Visual Studio C++ Build Tools
- Windows SDK with `rc.exe`
- Windows App Runtime 2 (x64) compatible with [windows-reactor 0.101.0](https://docs.rs/crate/windows-reactor/0.101.0)

From the repository root, run the release script in PowerShell.

```powershell
.\scripts\build-release.ps1
```

The script runs the tests, remaps local paths during compilation, and scans the executable for local paths and account or computer names. On success it writes `dist\CursorLite.exe` and prints its SHA-256 hash. Use this file for distribution. A plain `cargo build` skips these release checks.

The [Build CursorLite workflow](.github/workflows/build-release.yml) runs the same script when you push a `v*` tag or start it manually. Download the verified executable from the **CursorLite-windows-x64** artifact. Publishing a GitHub release is a separate step.

CursorLite ships as a single executable. The target PC needs the Windows App Runtime listed above.

Run `CursorLite.exe --tray` to start the background engine or `CursorLite.exe --settings` to open the settings window. The window runs in a separate process that exits when you close it.

[MIT license](LICENSE)
