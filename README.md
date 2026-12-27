<p align="center">
  <img src="manual/images/bimmerstein-logo.png" alt="BimmerStein Tuning Suite logo" width="160">
</p>

<h1 align="center">BimmerStein Tuning Suite</h1>

<p align="center"><strong>ECU Calibration and Data Logging</strong></p>

<p align="center">
  A focused Windows workspace for calibration editing, live data, logging, and analysis.
</p>

<p align="center">
  <a href="https://github.com/CAATZ/bimmerstein-tuning-suite/releases/tag/v0.2.0-beta.4"><strong>Download Rust Preview</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="https://github.com/CAATZ/bimmerstein-tuning-suite/blob/rust-preview/docs/USER_GUIDE.md">User Manual</a>
  &nbsp;&middot;&nbsp;
  <a href="https://github.com/CAATZ/bimmerstein-tuning-suite/tree/rust-preview">Rust Source</a>
  &nbsp;&middot;&nbsp;
  <a href="https://github.com/CAATZ/bimmerstein-tuning-suite/issues">Issues &amp; Feedback</a>
</p>

<p align="center">
  <code>0.2.0 Beta 4</code>&nbsp;&nbsp;
  <code>Windows x64</code>&nbsp;&nbsp;
  <code>Windows x86</code>&nbsp;&nbsp;
  <code>GPL-3.0-or-later</code>
</p>

---

BimmerStein Tuning Suite edits ECU calibration files, displays live data, records logs, and
performs virtual-dyno analysis. It corrects checksums on supported BMW MS41, MS42, and MS43 files.

**All new development is in Rust.** The [Python edition](#python-edition) is deprecated.
Its source remains on `main` for existing users.

<p align="center">
  <img src="manual/images/editor-overview.png" alt="Ignition timing table with the ROM tree and Cell Inspector in Python Beta 18" width="920">
  <br>
  <em>Ignition timing table and Cell Inspector · Python Beta 18</em>
</p>

## Beta release

**0.2.0 Beta 4 · Rust Preview** keeps matching maps aligned when you compare two BINs.
Choose **Shared scale** and **Fit** to line up rows and columns in both windows.
For a closer look at one map, turn off **Shared scale** and leave **Link selection** on
to follow the same cells at different zoom levels. Map Studio aligns Source and Result
in **Split view**, and Logger can fit the time axis to readings from both CSV files.

Click a parameter again in the ROM tree to close its table. Applied edits stay in the
open ROM. When several BINs are open, selecting a section or category also selects
its ROM for **Save**. Check the filename and R number in the toolbar before saving.

From Beta 2 or Beta 3, choose **Help → Software updates…** or download the matching package.
Beta 1 users can upgrade directly with a manual download. Installation asks for confirmation.

[Beta 4 release notes and downloads](https://github.com/CAATZ/bimmerstein-tuning-suite/releases/tag/v0.2.0-beta.4)

| Windows | Installer | Portable |
| --- | --- | --- |
| Windows 10 or 11 · 64-bit | [Setup x64](https://github.com/CAATZ/bimmerstein-tuning-suite/releases/download/v0.2.0-beta.4/BimmerStein-Tuning-Suite-0.2.0-beta.4-windows-x64-Setup.exe) | [ZIP x64](https://github.com/CAATZ/bimmerstein-tuning-suite/releases/download/v0.2.0-beta.4/BimmerStein-Tuning-Suite-0.2.0-beta.4-windows-x64.zip) |
| Windows 10 · 32-bit | [Setup x86](https://github.com/CAATZ/bimmerstein-tuning-suite/releases/download/v0.2.0-beta.4/BimmerStein-Tuning-Suite-0.2.0-beta.4-windows-x86-Setup.exe) | — |
| Windows 7 SP1 · Experimental | [Setup x64](https://github.com/CAATZ/bimmerstein-tuning-suite/releases/download/v0.2.0-beta.4/BimmerStein-Tuning-Suite-0.2.0-beta.4-win7-x64-experimental-Setup.exe) · [Setup x86](https://github.com/CAATZ/bimmerstein-tuning-suite/releases/download/v0.2.0-beta.4/BimmerStein-Tuning-Suite-0.2.0-beta.4-win7-x86-experimental-Setup.exe) | — |

Run Setup for your Windows account, or extract the entire portable ZIP and open
`BimmerStein-Tuning-Suite.exe`. The packages are unsigned. Windows 10 and 11 use the system WebView2 Runtime.
You can install Rust alongside Python in a separate folder. Rust keeps its own settings
and does not require Python.

**Windows 7 SP1** requires the Universal C Runtime (KB2999226 or later).
Both experimental installers include WebView2 109 for this app only. This runtime no longer
receives security updates. To update an existing Beta 4 installation on Windows 7, run the
matching installer directly. Setup shows the destination and reuses the existing folder.

## Current capabilities

### Calibration editor

- Open BINs with your own XML or XDF definitions. Set file priority in **File → Definition Manager**.
  Check the ECU family, software ID, and image size before choosing a definition.
- Browse **Partial BIN** and **Full BIN** sections. When two entries refer to the same bytes,
  the ROM tree shows the preferred entry. Press **Ctrl+K** to find a table across open ROMs.
- Edit scalars, switches, individual bits, table values, and axis breakpoints. Inspect raw and
  scaled values, addresses, file offsets, ranges, and other tables that share the same storage.
- Copy and paste values with or without axes, interpolate a selection, undo edits, and set
  revert points. **F5** reloads the selected BIN and its definitions and reopens compatible windows.
- Adjust table density, arrange windows automatically, or switch to **Freeform** and back.
  Select a cell on the grid to locate it on a curve or 3D surface.

### Compare, import, and Map Studio

- Compare a table with its original values, another table in the same BIN, or a table in a
  different BIN. Compare two ROMs by parameter, dimensions, breakpoints, or byte offset.
- Preview **Donor**, **Current**, **Result**, and **Difference** before importing. Copy values
  and axes with repeated edge padding or resample to the destination breakpoints. Check rounding
  and shared fields, then apply the import as one undoable edit.
- In **Map Studio**, expand padded tables, resample editable axes, repair anomalies, and smooth
  values. Scroll either grid in **Split view** to check the same cells before applying changes.
- Scale a 256-value MAF table from the current curve or a saved transfer function. Choose
  MS41, MS43, or custom electrical inputs and review the flow curve before applying it.

### Logger and analysis

- Press **Ctrl+L** to open Logger. Choose **More sources → Demo data** to explore without a
  vehicle, **Open log…** to review a CSV, or **Connect…** to configure a DS2 session.
- View channels in tables, graphs, and gauges. Record samples to CSV, set a recording trigger,
  compare logs, and export plots. Channel units stay fixed during recording.
- Select an interval for virtual-dyno, elapsed-time, AFR, MAF, or injector analysis.
  Dyno and elapsed-time capture continue when you switch tabs.

## Important safety information

- Keep an untouched backup of the original BIN and its definition. **Ctrl+S overwrites the
  selected file.** Use **Ctrl+Shift+S** for Save As, then reopen and verify the result.
- The suite edits files on disk and reads ECU data. It **does not flash or write to an ECU**.
- Automatic checksum correction covers supported MS41 (24 KiB partial or 256 KiB full),
  MS42 (32 KiB partial or 512 KiB full), and MS43 (64 KiB partial or 512 KiB full) images.
  For an MS43 partial, supply the matching full BIN with the exact program revision.
  A matching software ID alone is insufficient.
- If the editor reports **No checksum method**, verify the file independently before using it.
- The Rust Logger offers COM serial and FTDI D2XX connections. Testing covers replay and
  simulated DS2 communication. Physical adapters and vehicle communication remain unverified.
  Check channel units and byte order against your logger XML.
- Virtual-dyno results are estimates. Check the vehicle profile, gear, and units for each run.

## Run from source

For Windows x64, start with the [Rust source](https://github.com/CAATZ/bimmerstein-tuning-suite/tree/rust-preview) and the
[Windows build instructions](https://github.com/CAATZ/bimmerstein-tuning-suite/blob/rust-preview/docs/BUILD.md). From the source root, run these
commands in PowerShell after installing the prerequisites.

```powershell
pnpm.cmd --dir desktop install --frozen-lockfile --ignore-scripts
cargo fetch --locked --target x86_64-pc-windows-msvc --manifest-path desktop/src-tauri/Cargo.toml
cargo fetch --locked --target x86_64-pc-windows-msvc --manifest-path engine/Cargo.toml
pwsh -NoProfile -File ./tools/Build-Portable.ps1
.\release\portable\BimmerStein-Tuning-Suite.exe --demo
```

The [source ZIP](https://github.com/CAATZ/bimmerstein-tuning-suite/releases/download/v0.2.0-beta.4/BimmerStein-Tuning-Suite-0.2.0-beta.4-source.zip)
covers the original Beta 4 builds. Use the [updated Windows 7 source](https://github.com/CAATZ/bimmerstein-tuning-suite/releases/download/v0.2.0-beta.4/Win7-source.zip) for the refreshed installers. The [release](https://github.com/CAATZ/bimmerstein-tuning-suite/releases/tag/v0.2.0-beta.4)
includes dependency archives and SHA-256 checksums for all packages.

Run `.\suite.exe --help` from the application folder to list the available commands.
To check an MS43 partial against its matching full BIN, run

```powershell
.\suite.exe checksum --def ms43.xml --bin partial.bin --reference full.bin
```

Add `--correct --out corrected.bin` to write a separate copy. Using `--correct` alone
updates the input file in place.

## Documentation and support

- [Rust user manual](https://github.com/CAATZ/bimmerstein-tuning-suite/blob/rust-preview/docs/USER_GUIDE.md) · Also available offline under **Help → User Manual**
- [Build and installer instructions](https://github.com/CAATZ/bimmerstein-tuning-suite/blob/rust-preview/docs/BUILD.md)
- [Beta 4 release notes and known limitations](https://github.com/CAATZ/bimmerstein-tuning-suite/releases/tag/v0.2.0-beta.4)
- [Report a bug or request a feature](https://github.com/CAATZ/bimmerstein-tuning-suite/issues)

Include the edition and version, Windows version, display scaling, theme, ECU or ROM version,
definition version, affected table, and steps to reproduce the issue. Remove personal details,
vehicle identifiers, and local paths from screenshots and logs. Keep proprietary files private.

## Python edition

**0.1.0 Beta 18 is deprecated.** The original Windows x64, Windows x64 Nuitka, and Windows 7 SP1
x64 Nuitka builds remain available. Rust does not automatically import Python settings or load
Python plugins. Add your definitions in **Definition Manager** when moving to Rust.

- [Beta 18 downloads](https://github.com/CAATZ/bimmerstein-tuning-suite/releases/tag/v0.1.0b18) · [Release notes](RELEASE_NOTES.md)
- [Python user manual (PDF)](output/pdf/BimmerStein-Tuning-Suite-User-Manual.pdf) · [Web manual](manual/USER_MANUAL.md)
- [Original capabilities](https://github.com/CAATZ/bimmerstein-tuning-suite/blob/v0.1.0b18/README.md#current-capabilities) · [Python setup and CLI](https://github.com/CAATZ/bimmerstein-tuning-suite/blob/v0.1.0b18/README.md#run-from-source) · [Build instructions](BUILDING.md)

## License and provenance

Copyright © 2026 CAATZ and contributors. BimmerStein Tuning Suite is free software distributed
under the GNU General Public License.

- **Rust** — [GPL-3.0-or-later](https://github.com/CAATZ/bimmerstein-tuning-suite/blob/rust-preview/LICENSE) · [Source and third-party notices](https://github.com/CAATZ/bimmerstein-tuning-suite/blob/rust-preview/THIRD_PARTY_NOTICES.md)
- **Python** — [GPL-2.0-or-later](LICENSE) · [Source and third-party notices](THIRD_PARTY_NOTICES.md)

The virtual-dyno calculations include formulas adapted from RomRaider.
The notices for each edition include source references, retained copyright notices, and
separately licensed bundled resources.
