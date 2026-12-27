# BimmerStein Tuning Suite

**[Download Rust Preview 0.2.0 Beta 4 for Windows](https://github.com/CAATZ/bimmerstein-tuning-suite/releases/tag/v0.2.0-beta.4)** · [Rust user guide](docs/USER_GUIDE.md) · [Report an issue](https://github.com/CAATZ/bimmerstein-tuning-suite/issues)

All new development is in Rust. The [Python edition](https://github.com/CAATZ/bimmerstein-tuning-suite/tree/main) is deprecated. You can keep both editions installed in separate folders. Rust keeps its own settings and does not require Python.

The redesigned workspace brings tables, curves and 3D surfaces together in layouts you can save and reuse. Edit calibration files with XML or XDF definitions, compare ROMs, preview changes in Map Studio and analyze recorded logs.

Beta 4 keeps matching maps aligned side by side. Use **Shared scale** to fit both grids together, or zoom in on one map and keep **Link selection** on to follow the same cell in both. [See what changed in Map Studio and Logger](RELEASE_NOTES.md).

## Choose a Windows download

Choose the package for your Windows installation from the release assets. All packages are unsigned.

- **Windows 10 or 11, 64-bit** — Use the `windows-x64` installer or extract the entire portable ZIP and open `BimmerStein-Tuning-Suite.exe`.
- **Windows 10, 32-bit** — Choose the `windows-x86` installer. Both modern architectures require the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).
- **Windows 7 SP1, experimental** — Choose `win7-x86-experimental` for 32-bit Windows or `win7-x64-experimental` for 64-bit Windows. Install only on a system with the Universal C Runtime (KB2999226 or later) and WebView2 Runtime 109 already available. Setup does not install these prerequisites. WebView2 109 no longer receives security updates. Native Windows 7 operation remains unverified.

Setup installs for your Windows account. Launch the app from Start or the optional desktop shortcut. Each installer has its own program folder and uninstall entry. All Rust builds share settings. For direct FTDI access, the driver library must match the application's architecture.

## Try it without a vehicle

1. Launch the editor for an empty workspace. To explore generated tables, open PowerShell in the application folder and run `.\BimmerStein-Tuning-Suite.exe --demo`.
2. Press **Ctrl+L** for Logger. Choose **More sources → Demo data** to try simulated readings or **Open log…** to review a CSV. **Play** advances readings. **End demo** returns to source selection.
3. In Logger, **F1** starts or stops recording new samples to CSV independently of playback. Open **Help → User Manual** in the editor for detailed steps.

The editor works offline. In builds with a configured feed, **Help → Software updates…** lets you check for new versions. Checks are enabled by default and downloads are optional. Installation always asks first. Beta 1 users need to upgrade manually once. The optional `suite.exe` command-line tool runs independently of WebView2. Use `.\suite.exe --help` for available commands.

## Work with your own files

Keep an untouched backup. Provide your own ROM and matching XML or XDF definition. Press **Ctrl+O**, add your definitions in **Definition Manager** and open a copy of the ROM. Confirm the ECU family, software version, units and table dimensions before editing.

**Ctrl+S writes the selected ROM in place.** Choose **Ctrl+Shift+S** for a new destination. Check checksum messages and reopen saved files to verify the result. The editor supports file operations and read-only logging. It does not flash ECUs.

The Rust profile lives under `%LOCALAPPDATA%\com.bimmerstein.tuningsuite.rust`. Extracting an update to a different folder preserves that profile. Keep a copy of the profile when comparing versions. CSV recordings default to your home folder. Export temporary graphs, profiles and Dyno runs before quitting.

## Preview limits

Logger testing covers playback and simulated DS2 communication. Physical adapters, vehicle timing and recovery remain unverified. Broader Windows testing, including moving between monitors with different scaling, is still pending. The Rust preview does not load Python plugins or import Python settings automatically.

- [User guide](docs/USER_GUIDE.md)
- [Release notes and known limitations](RELEASE_NOTES.md)
- [Build and update instructions for Windows](docs/BUILD.md)
- [Report an issue](https://github.com/CAATZ/bimmerstein-tuning-suite/issues) with the preview version, Windows version, display scaling and reproduction steps. Use generated examples. Remove vehicle identifiers, personal details and local paths from screenshots and logs before sharing.

## License

Copyright © 2026 CAATZ and contributors. The combined Rust edition is distributed under the [GNU General Public License, version 3 or later](LICENSE), without warranty. See the [third-party notices](THIRD_PARTY_NOTICES.md) for original licenses, adaptations and credits.
