# BimmerStein Tuning Suite

**0.2.0 Beta 1 · Rust Preview · Windows x64**

The redesigned workspace brings tables, curves and 3D surfaces together in layouts you can save and reuse. Edit calibration files with XML or XDF definitions, compare ROMs, preview changes in Map Studio and analyze recorded logs. This preview runs alongside the Python edition and keeps its own settings.

## Choose a Windows download

[Download the Rust Preview](https://github.com/CAATZ/bimmerstein-tuning-suite/releases/tag/v0.2.0-beta.1) for Windows 10 and 11 x64. Both packages require the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). Both are unsigned and contain the same application.

- **Setup.exe** installs **BimmerStein Tuning Suite (Rust Preview)** for your Windows account. Launch it from Start or choose the optional desktop shortcut. Use Windows Settings → Apps to uninstall it.
- **Portable ZIP** runs from a folder of your choice. Extract the entire archive to a new folder and open `BimmerStein-Tuning-Suite.exe`.

Use a separate folder from the Python edition. The installer and portable Rust builds share the same Rust settings.

## Try it without a vehicle

1. Launch the editor for an empty workspace. To explore generated tables, open PowerShell in the application folder and run `.\BimmerStein-Tuning-Suite.exe --demo`.
2. Press **Ctrl+L** for Logger. Choose **More sources → Demo data** to try simulated readings or **Open log…** to review a CSV. **Play** advances readings. **End demo** returns to source selection.
3. In Logger, **F1** starts or stops recording new samples to CSV independently of playback. Open **Help → User Manual** in the editor for detailed steps.

The preview runs without Python or an update service. The optional `suite.exe` command-line tool runs independently of WebView2. Use `.\suite.exe --help` for available commands.

## Work with your own files

Keep an untouched backup. Provide your own ROM and matching XML or XDF definition. Press **Ctrl+O**, add your definitions in **Definition Manager** and open a copy of the ROM. Confirm the ECU family, software version, units and table dimensions before editing.

**Ctrl+S writes the selected ROM in place.** Choose **Ctrl+Shift+S** for a new destination. Check checksum messages and reopen saved files to verify the result. The editor supports file operations and read-only logging. It does not flash ECUs.

The Rust profile lives under `%LOCALAPPDATA%\com.bimmerstein.tuningsuite.rust`. Extracting an update to a different folder preserves that profile. Keep a copy of the profile when comparing versions. CSV recordings default to your home folder. Export temporary graphs, profiles and Dyno runs before quitting.

## Preview limits

Logger testing covers playback and simulated DS2 communication. Physical adapters, vehicle timing and recovery remain unverified. Broader Windows testing, including moving between monitors with different scaling, is still pending. The Rust preview does not load Python plugins or import Python settings automatically.

- [User guide](docs/USER_GUIDE.md)
- [Changes and known limitations](RELEASE_NOTES.md)
- [Build from source](docs/BUILD.md)
- [Report an issue](https://github.com/CAATZ/bimmerstein-tuning-suite/issues) with the preview version, Windows version, display scaling and reproduction steps. Use generated examples. Remove vehicle identifiers, personal details and local paths from screenshots and logs before sharing.

## License

Copyright © 2026 CAATZ and contributors. The combined Rust edition is distributed under the [GNU General Public License, version 3 or later](LICENSE), without warranty. See the [third-party notices](THIRD_PARTY_NOTICES.md) for original licenses, adaptations and credits.
