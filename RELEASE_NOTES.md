# BimmerStein Tuning Suite 0.1.0 Beta 18

December 1, 2026

Beta 18 adds XDF calibration definitions and built-in MS42/MS43 checksum correction. It also corrects the program checksum calculation for MS41 full reads and improves editing, MAF scaling and logging.

## Definitions and checksums

- Add XML-format `.xdf` files in **File > Definition Manager**. Recognized MS42/MS43 XDFs match the BIN by software ID, family and size. You can select a generic XDF by filename. Definition Manager identifies unsupported entries, such as code patches, while keeping supported scalars, curves, maps and flags available.
- Edit hexadecimal fields in their original base. Tables can use fixed labels, breakpoints stored in the BIN or axes linked to another table.
- **Save** and **Save As** correct boot, program and calibration checksums for supported 512 KiB MS42 and MS43 full BINs, including MS43 monitor sums. MS42 also supports 32 KiB calibration BINs. For a 64 KiB MS43 calibration BIN, choose **File > Select Checksum Reference…** and supply the full BIN with the exact program for that calibration. Save prompts for the reference when needed.
- MS41 full-image program checksums use the region boundaries in the BIN header. Saving preserves the existing verification-switch setting.

## Editor and map tools

- Save follows the ROM selected with the keyboard and commits a valid scalar entry. Escape cancels the entry. Replacing an existing file with **Save As** asks for confirmation once.
- Table titles, units and commands remain accessible with larger fonts and smaller windows. Windows recover their prior size and position when space returns. The Inspector follows edits and uses the current theme's colors.
- Map Studio respects fixed XDF breakpoints, copies vertical curves as one-dimensional tables and closes an applied preview without asking to discard it. Sparse pastes retain their cell positions.
- MAF Scaling uses defined voltage breakpoints and recognizes a voltage curve that covers the same cells as a folded MAF table. Identified MS43 images select the appropriate electrical preset. Edits apply to the selected ROM section.

## Logger and analysis

- Connection runs in the background. Reconnecting restores supported channels. Recording keeps CSV channels and units consistent, and an armed recording switch is polled even when hidden from the live views.
- Dashboard gauge styles persist. MAF and injector analysis plots update as samples arrive, and an unusable fit clears the previous result. Graph export supports SVG copy and save, and exports follow the selected plot or scene.

## Windows packages

- **Windows-x64** is the standard Windows build. **Windows-x64-Nuitka** is the compiled edition.
- **Win7-x64-Nuitka** targets Windows 7 SP1 x64 and requires the Universal C Runtime and KB2533623 or their replacements. Compatibility on Windows 7 itself still needs verification.
- Choose one edition. Run its **Setup.exe** to install, or extract its entire portable ZIP before launching. All editions use the same application name and installation folder. Windows may show an unknown-publisher warning for the unsigned installers.

Keep an untouched backup of each BIN, use a definition for its exact software and size, and independently verify saved edits. The suite edits files and reads live ECU data. It **does not flash** the ECU.
