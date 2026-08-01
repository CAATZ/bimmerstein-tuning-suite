# BimmerStein Tuning Suite 0.1.0 Beta 12

**ECU Calibration and Data Logging**

Released 2026-08-01

Beta 12 hardens definition inheritance, table scaling, and ROM reload behavior across supported
definition framings. It remains beta software intended for testing and feedback.

## Windows packages

- The **PyInstaller** build is available as a Windows installer and portable ZIP.
- The **Nuitka** build is also available as a Windows installer and portable ZIP. The `Nuitka`
  filename suffix identifies the build backend.
- Both builds use the same source, version, legal notices, dependency-license inventory, bundled
  resources, and external-plugin layout.
- Exact Python, backend, and dependency versions are recorded in separate build-environment files.
  Portable ZIPs, installers, source ZIP, and unpacked launchers are covered by `SHA256SUMS.txt`.

## Included changes

- Corrected inherited RomRaider scaling fields when a derived definition supplies only a partial
  `<scaling>` override. This fixes the inflated MS41.2/ID12 MAF values that prompted the audit.
- Added fail-closed definition validation for unresolved or cyclic inheritance, unsupported storage
  declarations, invalid dimensions, and table data that would fall outside the matched ROM.
- Multi-byte table values are now read and written through each mapped byte address, including the
  non-contiguous boundary produced by MS41 full-read address translation.
- Paired Partial BIN and Full BIN sections filter duplicate tables by physical data footprint while
  retaining genuinely unique full-image tables.
- Map Studio snapshots include definition-owned scaling metadata, preventing an old conversion from
  being reused after the matched definition changes.
- **Reload ROM from Disk** and **F5** now reopen the BIN and reparse the configured definition files
  in their current priority order.
- Compatible open tables, expanded tree categories, 3D views, Map Studio, MAF Scaling, and comparison
  references are preserved across reload. If the new priority definition lacks an open table, the
  suite asks whether to cancel unchanged or close only the unavailable views and continue.
- Force-load choices now come from the same freshly validated definition library used by reload.

## Existing capabilities

- Native, definition-aware MAF scaling supports recognized tables and explicit 256-cell manual
  destinations, current-table or catalog sources, MS41/MS43/custom electrical models, and atomic
  application through the destination definition's real scaling and storage limits.
- The **MAF Transfer Functions** manager provides editable 256-point records, default tube diameters,
  RomRaider-compatible copy/paste, and local undo/redo.

- Full files can expose separate **Partial BIN** and **Full BIN** definition sections when paired
  RomRaider definitions prove one consistent in-bounds mapping.
- Editing, undo, aliases, Save, Save As, comparison, table search, inspection, and reload preserve
  each section's address and endian rules while sharing one working BIN buffer.
- Integrated Map Studio provides interpolation, extrapolation, repair, smoothing, local history,
  changes review, safety reports, transactional apply-to-ROM, and destination-wide **Linear**,
  **Local trend (4 × 4)**, and **Global trend** extrapolation.
- DS2 live polling, recording, graphs, gauges, dashboards, and virtual-dyno analysis remain part of
  the beta.

## Safety and scope

- Always keep an untouched backup of every BIN before editing or saving it.
- BimmerStein Tuning Suite edits files on disk and reads live ECU data. It does not flash or write
  to the ECU.
- Definition XML files are supplied by the user and are not bundled with the application.
- Native automatic checksum correction remains limited to verified MS41 partial and full framings.
- Treat this beta as non-production software and independently verify every saved file.

## Known limitations

- MAF scaling currently requires an editable numeric destination containing exactly 256 cells.
- Unknown or uncertain catalog tube diameters must be verified against the actual installation.
- MAF mode cannot be verified when the loaded ECU definition does not expose the corresponding
  switch.
- Checksum algorithms for non-MS41 ECU families are not yet built in.
- Multi-byte live-logger channel endianness still benefits from validation against additional real
  capture sessions and ECU versions.
- Live CAL-ID remains intentionally unavailable until a labeled capture or verified DS2 command
  identifies it without guessing.
- The Windows executables are not code-signed, so Windows may display an unknown-publisher warning.
- Flashing, Subaru SSM, OBD-II/ELM327, J2534, and Bluetooth transports are not implemented.

## Useful acceptance feedback

Please include the ECU/ROM version, Windows version, display-scaling percentage, application theme,
definition-file version, affected table or parameter, and exact reproduction steps. Screenshots are
especially useful for layout or scaling findings. Do not attach proprietary or personal files unless
you intend to share them.

## License

BimmerStein Tuning Suite is distributed under `GPL-2.0-or-later`. Complete project and dependency
notices are included with both the portable build and installer.
