# BimmerStein Tuning Suite 0.2.0 Beta 3 · Rust Preview

Beta 3 makes it easier to tell what you changed and what differs between two BINs. Compare matching tables side by side, switch to your local edits, then return to the same comparison without losing your place.

## What’s new

- **Compare** switches between current values, absolute differences and percentages without resizing the grid. Hover or select a cell to see both values and the change. The arrows follow the active comparison, including changed breakpoints.
- **Table editing** keeps direct entry on the highlighted cells after you Ctrl-click to exclude one. Reloading a ROM with **F5** also refreshes search results when a table description changes.
- **File protection** prevents any open ROM from overwriting a full BIN attached as a checksum reference.
- **Map Studio** asks before discarding custom breakpoints after a preview becomes outdated. Airflow scaling checks the operating mode in combined definitions and rejects negative flow multipliers.
- **Logger** resets the row count and timer when you arm a new recording. Clearing a trigger threshold no longer interferes with recording once Trigger is off. Fixed CSV selections remain available for analysis after **Stop replay**.

## Getting started

**Upgrading from Beta 2?** Choose **Help → Software updates…** or download the matching package. Beta 1 users can upgrade directly to Beta 3 with a manual download. Back up your files and settings, then close the editor and Logger before running Setup manually.

- **Windows 10 or 11, 64-bit** — Run the `windows-x64` installer or extract the entire x64 portable ZIP into a fresh folder and run `BimmerStein-Tuning-Suite.exe`.
- **Windows 10, 32-bit** — Run the `windows-x86` installer.
- **Windows 7 SP1, experimental** — Choose the matching `win7` installer. These builds require the Universal C Runtime and WebView2 109. Native Windows 7 operation remains unverified.

Setup installs for your Windows account. All builds require Microsoft Edge WebView2 Runtime and share the same Rust profile. The executables are unsigned. The in-app updater verifies signed release information and checks the downloaded package before use.

To explore without a vehicle, run `.\BimmerStein-Tuning-Suite.exe --demo` in PowerShell from the application folder. Press **Ctrl+L** for Logger and choose **More sources → Demo data**. Open **Help → User Manual** for the offline guide.

## Before using the preview

- Work on a copy. **Save** overwrites the selected file. Use **Save As** for a new file, then check the checksum status and reopen the result.
- Logger testing covers replay and simulation. Physical adapters and vehicle communication remain unverified. The suite does not flash ECUs.
- Testing across different Windows display scales and monitors is ongoing. Python plugins require the Python edition.
- Dyno results are estimates. Check the vehicle profile, gear and units before interpreting a run.
