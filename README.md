<p align="center">
  <img src="resources/icons/app.svg" alt="BimmerStein Tuning Suite logo" width="160">
</p>

<h1 align="center">BimmerStein Tuning Suite</h1>

<p align="center"><strong>ECU Calibration and Data Logging</strong></p>

<p align="center">
  A focused Windows workspace for calibration editing, live data, logging, and analysis.
</p>

<p align="center">
  <a href="RELEASE_NOTES.md"><strong>Beta 18 release notes</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="output/pdf/BimmerStein-Tuning-Suite-User-Manual.pdf">User Manual</a>
  &nbsp;&middot;&nbsp;
  <a href="https://github.com/CAATZ/bimmerstein-tuning-suite/issues">Issues &amp; Feedback</a>
</p>

<p align="center">
  <code>Windows x64</code>&nbsp;&nbsp;
  <code>GPL-2.0-or-later</code>
</p>

---

BimmerStein Tuning Suite edits ECU calibration files, displays live data, records logs, and
performs virtual-dyno analysis. It corrects checksums on supported BMW MS41, MS42, and MS43 files.

<p align="center">
  <img src="manual/images/editor-overview.png" alt="BimmerStein Tuning Suite editor workspace" width="920">
</p>

## Beta release

This build is **0.1.0 Beta 18** (`0.1.0b18`). It adds XDF calibration definitions and MS42/MS43 file checksums, corrects MS41 full-image program checksums, and improves saving, table editing, MAF scaling and logger recording.

Choose the Windows x64, Windows x64 Nuitka or Windows 7 SP1 x64 Nuitka edition. Use the installer or extract the entire portable ZIP. The release also includes corresponding source, build-environment inventories and SHA-256 checksums. Windows may show an unknown-publisher warning for the unsigned installers.

[Beta 18 release notes](RELEASE_NOTES.md)

## Current capabilities

- Open calibration BINs with user-supplied RomRaider XML or XML-format XDF definitions.
  Add files in **File > Definition Manager**. Recognized MS42/MS43 XDFs match the BIN's family,
  software ID and size. For a generic XDF, select its filename when opening the matching BIN.
- Show separate **Partial BIN** and **Full BIN** sections when duplicate definition framings prove
  how the calibration region maps into a full image.
- Edit scalar values, switches, table values, and table axes.
- Propagate edits across tables that share the same physical axis data.
- Copy, paste, interpolate selections, compare, undo, and create revert points.
- Compare open images by table values, dimensions, and X/Y axes, including static axes.
- Import a numeric table from a donor BIN with donor/current/result previews. Copy values and axes
  with repeated edge padding, or resample values onto the current axes. Review storage rounding and
  shared-table effects, then apply the import as one undoable edit from the table toolbar or Edit menu.
- Open curves and maps in the integrated Map Studio to expand padded low-density tables, resample
  onto editable breakpoint grids, repair or smooth values, and review changes before one-step apply.
- Scale the current MAF table or a managed transfer function directly into a definition-backed
  256-cell table, with MS41, MS43, or custom electrical inputs, editable catalog defaults, and an
  explicit override for renamed MAF tables.
- Reload the selected BIN using the current definition-file priority, closing its windows and
  resetting its tree to the freshly opened layout: BIN and sections expanded, categories collapsed.
  Unsaved edits and unapplied utility work require confirmation. Other open BINs remain unchanged.
- Inspect parameter descriptions, storage addresses, scaling, ranges, and related metadata.
- Use deterministic content-sized table windows with compact or normal table density.
- Poll and record DS2 live data through supported serial transports.
- Keep channel units fixed during CSV recording so samples retain the units in the file headers.
- Display live data in tables, graphs, gauges, and dashboards.
- Perform virtual-dyno analysis from recorded data.
- Extend transports, protocols, definitions, checksums, and analyses through plugins.

## Important safety information

- Always keep an untouched backup of every BIN file.
- Verify saved files before using them with any external flashing software.
- BimmerStein Tuning Suite does **not** flash or write to an ECU. It edits files on disk and reads
  live ECU data.
- Supply a calibration definition for your exact ECU software and BIN size. Logger definitions use XML.
- Automatic checksum correction covers MS41 (24 KB partial or 256 KB full), MS42 (32 KB partial
  or 512 KB full), and MS43 (64 KB partial or 512 KB full). For an MS43 partial, supply the
  512 KB full BIN with the exact program used by that calibration. A modified program can keep
  the same software ID and use different calibration monitor settings.
- For other families, use a compatible checksum plugin or verify the saved BIN with a
  family-specific checksum tool.
- Flashing, Subaru SSM, generic OBD-II/ELM327, J2534, and Bluetooth transports are not implemented.

DS2 live-data polling has been exercised on hardware. Beta testing is still needed across more ECU
versions, interfaces, Windows configurations, and display-scaling settings. Multi-byte logger
channels should be checked carefully because channel definitions may require explicit endianness.

## Run from source

Use 64-bit Python 3.11 or newer on Windows:

```powershell
py -3.11 -m venv .venv
.\.venv\Scripts\Activate.ps1
python -m pip install --upgrade pip
python -m pip install -e ".[gui,comms]"
python -m ecueditor
```

The optional `d2xx` dependency adds FTDI D2XX transport support:

```powershell
python -m pip install -e ".[gui,comms,d2xx]"
```

Use `ecueditor-cli --help` to list the headless commands. To check an MS43 partial against
its matching full BIN, run

```powershell
ecueditor-cli checksum --def ms43.xml --bin partial.bin --reference full.bin
```

Add `--correct` to write corrected checksums to the file named by `--bin`.

For Windows executable and installer builds, see [BUILDING.md](BUILDING.md).

## Documentation and support

- [User manual (PDF)](output/pdf/BimmerStein-Tuning-Suite-User-Manual.pdf)
- [User manual (web-readable Markdown)](manual/USER_MANUAL.md)
- [Build and release instructions](BUILDING.md)
- [Beta release notes](RELEASE_NOTES.md)
- [Third-party notices](THIRD_PARTY_NOTICES.md)
- [GNU GPL license](LICENSE)
- [Report a bug or request a feature](https://github.com/CAATZ/bimmerstein-tuning-suite/issues)

Useful bug reports include the ECU/ROM version, Windows version, display-scaling percentage,
application theme, definition-file version, affected table or parameter, exact reproduction steps,
and screenshots when applicable. Do not attach proprietary or personal files unless you intend to
share them.

## License and provenance

BimmerStein Tuning Suite is free software distributed under the GNU General Public License,
version 2 or, at your option, any later version (`GPL-2.0-or-later`). See [LICENSE](LICENSE) for the
complete terms. Copyright (C) 2026 CAATZ and contributors.

Some implementation, especially the virtual-dyno physics formulas, is adapted from RomRaider.
See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for source references, retained copyright
notices, and separately licensed bundled resources.
