# Build BimmerStein Tuning Suite for Windows x64

Use the application source ZIP for this preview. The installer and portable ZIP contain the same compiled programs. The two dependency archives are for source review. The build uses the lockfiles to fetch complete packages.

- `Rust-dependencies.zip` includes unmodified registry archives and `notices/Rust-packages.csv`. The index gives each package's source path in the ZIP or its exact registry URL, SHA-256 digest and license notices.
- `Frontend-dependencies.zip` contains selected runtime sources and notices. Its README identifies the complete upstream packages.

## Tools

Use Windows x64 with the Visual Studio C++ build tools, a Windows SDK, PowerShell 7.3 or newer, Node.js 24, pnpm 11, and Rust stable for `x86_64-pc-windows-msvc` with the rust-docs component. The preview build used Rust 1.100.0, Node.js 24.24.0 and pnpm 11.25.0. Running the desktop and its UI checks requires Microsoft Edge WebView2 Runtime.

## Portable build

Extract the source to a fresh directory. In PowerShell, open that directory and install the locked dependencies. These preparation commands use the npm and crates.io registries.

```powershell
pnpm.cmd --dir desktop install --frozen-lockfile --ignore-scripts
cargo fetch --locked --target x86_64-pc-windows-msvc --manifest-path desktop/src-tauri/Cargo.toml
cargo fetch --locked --target x86_64-pc-windows-msvc --manifest-path engine/Cargo.toml
pwsh -NoProfile -File ./tools/Build-Portable.ps1
```

The build checks the frontend, embeds the offline guide, compiles the desktop and CLI, and collects notices from the locked packages and Rust toolchain. Keep the default Cargo registry cache and pnpm directory layout for this script. It writes the unpacked application to `release/portable`, with the portable ZIP, Rust dependency source archive and SHA-256 files beside it. Use a fresh source extraction for another candidate. The preview is unsigned.

## Windows installer

After the portable build, run the following command from the same source directory with [Inno Setup](https://jrsoftware.org/isinfo.php) 6.7.3 on PATH. To use a different compiler location, append `-CompilerPath` followed by the quoted full path to `ISCC.exe`.

```powershell
pwsh -NoProfile -File ./tools/Build-Installer.ps1
```

The script checks the unpacked files against the ZIP, then writes `*-windows-x64-Setup.exe` and its SHA-256 file in `release`. Setup uses a separate Rust Preview application ID, folder and shortcuts. It installs for the current account and leaves WebView2 and file associations unchanged.

## Focused checks

Run these from the source root. They use generated data, isolated settings and the unpacked portable. No vehicle or interface is required.

```powershell
$env:PILOT_BUILD = "portable"
$env:PILOT_SCALE = "1.25"
node desktop/tests/desktop-completion.mjs
node desktop/tests/first-save.mjs
node desktop/tests/maf-transfers.mjs
node desktop/tests/dyno-capture.mjs
```

For a manual check, run `./release/portable/BimmerStein-Tuning-Suite.exe --demo`. See the [user guide](USER_GUIDE.md) and [source credits](../THIRD_PARTY_NOTICES.md).
