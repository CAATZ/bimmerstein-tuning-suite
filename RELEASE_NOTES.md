# BimmerStein Tuning Suite 0.2.0 Beta 5 · Rust Preview

Beta 5 makes it easier to review your edits before saving a BIN and export a single pull from a longer recording.

## What’s new

- **Review local changes.** Choose **Compare → Show Local Changes** and use the arrows to step through edited cells and breakpoints. A counter shows your position. This works in a single table or a pair. Toggle the view off to resume your previous comparison.
- **Revert just the selection.** Right-click selected cells or an editable breakpoint and choose **Revert selection**. The editor restores the saved values or your last revert point and leaves other edits in place. One **Undo** brings the selection’s edits back, even for nonadjacent cells.
- **Save part of a recording.** In Logger Review, place cursors **A** and **B** around a pull and choose **Export → Save interval as CSV**. The file includes both endpoints and all recorded channels from the primary log, including hidden channels. To keep the CSV after closing the editor, select it in **Temporary files** and choose **Export…**.
- **First-time setup.** Definition Manager now tells you when the next step is to open a ROM. If you open **Definitions…** on its own, **OK** closes the manager. Confirming an unchanged list after **Apply** skips a second save.

## Getting started

**Upgrading from Beta 2, 3 or 4?** Choose **Help → Software updates…** or download the matching package. Beta 1 users can upgrade directly to Beta 5 with a manual download. Back up your files and settings, then close the editor and Logger before running Setup manually.

- **Windows 10 or 11, 64-bit** — Run the `windows-x64` installer or extract the entire x64 portable ZIP into a fresh folder and run `BimmerStein-Tuning-Suite.exe`.
- **Windows 10, 32-bit** — Run the `windows-x86` installer.
- **Windows 7 SP1, experimental** — Choose **Win7 x64** for 64-bit Windows or **Win7 x86** for 32-bit Windows. Both include WebView2 109 for this app only. You still need the Universal C Runtime (KB2999226 or later). WebView2 109 no longer receives security updates.

Setup shows the destination before installing and reuses the existing folder on upgrades. Windows 10 and 11 packages use the system WebView2 Runtime.

Setup installs for your Windows account. All builds share the same Rust profile. The executables are unsigned. The in-app updater verifies signed release information and checks the downloaded package before use.

To explore without a vehicle, run `.\BimmerStein-Tuning-Suite.exe --demo` in PowerShell from the application folder. Press **Ctrl+L** for Logger and choose **More sources → Demo data**. Open **Help → User Manual** for the offline guide.

## Before using the preview

- Work on a copy. **Save** overwrites the selected file. Use **Save As** for a new file, then check the checksum status and reopen the result.
- Logger testing covers replay and simulation. Physical adapters and vehicle communication remain unverified. The suite does not flash ECUs.
- Testing across different Windows display scales and monitors is ongoing. Python plugins require the Python edition.
- Dyno results are estimates. Check the vehicle profile, gear and units before interpreting a run.
