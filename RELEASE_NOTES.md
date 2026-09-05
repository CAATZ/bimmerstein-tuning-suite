# BimmerStein Tuning Suite 0.1.0 Beta 16

**ECU Calibration and Data Logging**

Prepared 2026-09-05

Beta 16 restores the freshly opened tree layout after **Reload ROM from Disk** (**F5**): BIN and
section headings are expanded, with categories collapsed. Saving an MS41.3 full read now corrects
its program checksum together with boot and calibration checksums. The release retains the 3D
responsiveness improvements, including smoother frame scheduling and reuse of unchanged glyph
layout. This beta is intended for testing and feedback.

## Windows packages

- The standard build provides a Windows installer and portable ZIP.
- The compiled build provides a second Windows installer and portable ZIP.
- Both builds use the same source, version, legal notices, dependency-license inventory, bundled
  resources, and external-plugin layout.
- Exact Python, backend, and dependency versions are recorded in separate build-environment files.
  Portable ZIPs, installers, source ZIP, and unpacked launchers are covered by `SHA256SUMS.txt`.

## Included changes

- Reload rereads the complete selected BIN and configured definition files in their current
  priority order.
- Reload closes the selected BIN's tables, parameters, 3D views, Map Studio, and MAF Scaling
  windows, then returns its tree to the opening state: BIN and section headings expanded,
  categories collapsed. Other BIN workspaces remain open.
- Saving an MS41.3 full read now corrects its program checksum along with boot and calibration
  checksums, while preserving the verification switch. Partial BINs retain calibration-only correction.
- Unsaved BIN edits and unapplied utility work still require confirmation. Cancelling or a reload
  failure leaves the current session unchanged.
- 3D navigation adjusts frame scheduling to the rendering work and keeps the latest pointer
  position ready for the next frame.
- Repeated plot text reuses unchanged glyph layout, while changes to text, fonts, display scale,
  or the renderer use fresh layout.
- Ordinary tables open without loading unrelated calculation modules for a toolbar check.
- Cell selection repaints affected cells and avoids repeated conversion of unchanged values.
- Hidden 3D views and inactive review plots defer drawing until they are displayed, then show
  the latest data and selection.
- 3D navigation reuses unchanged color-scale drawing while preserving the complete surface,
  wireframe, labels, and camera controls.
- Moving the selected cell reuses the unchanged 3D scene and redraws its selection marker.

## Existing capabilities

- Native, definition-aware MAF scaling supports recognized tables and explicit 256-cell manual
  destinations, current-table or catalog sources, MS41/MS43/custom electrical models, and atomic
  application through the destination definition's real scaling and storage limits.
- The **MAF Transfer Functions** manager provides editable 256-point records, default tube diameters,
  compatible table copy/paste, and local undo/redo.

- Full files can expose separate **Partial BIN** and **Full BIN** definition sections when paired
  XML definitions prove one consistent in-bounds mapping.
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
