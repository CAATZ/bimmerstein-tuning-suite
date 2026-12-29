# Build BimmerStein Tuning Suite for Windows x64

Use the Beta 5 application source ZIP for all four Windows targets. The two dependency archives are for source review. The build uses the lockfiles to fetch complete packages.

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

## Additional installers

Use the same Windows x64 build machine and frozen frontend install. Keep the default Rust toolchain on stable. Additional builds write to `release/<platform>/` and each installer has its own installation directory, shortcut and uninstall entry.

For Windows 10 x86, install the MSVC x86 tools alongside x64 and run

```powershell
rustup target add i686-pc-windows-msvc
cargo fetch --locked --target i686-pc-windows-msvc --manifest-path desktop/src-tauri/Cargo.toml
cargo fetch --locked --target i686-pc-windows-msvc --manifest-path engine/Cargo.toml
./tools/Build-Portable.ps1 -Platform windows-x86
./tools/Build-Installer.ps1 -Platform windows-x86
```

For experimental Windows 7 SP1 support, download the original [Microsoft.Web.WebView2 1.0.1518.46 NuGet package](https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.1518.46) to the source root. The build verifies its SHA-256 and uses its architecture-specific loader and notices. The Windows 7 targets require building the standard library from source. Supply the matching Microsoft WebView2 fixed runtime 109.0.1518.78 in `runtime/x64` and `runtime/x86` with `msedgewebview2.exe` directly inside each folder. The script checks the full file inventory for each architecture. See `packaging/WebView2-109.txt` for runtime license terms. Run the following in a separate PowerShell 7 session.

```powershell
$env:RUSTUP_TOOLCHAIN = 'nightly-2026-12-16'
rustup toolchain install nightly-2026-12-16 --profile minimal --component rust-src,rust-docs
$sdk = (Resolve-Path ./microsoft.web.webview2.1.0.1518.46.nupkg).Path
$std = Join-Path (rustc --print sysroot) 'lib/rustlib/src/rust/library/Cargo.toml'
foreach ($arch in 'x86','x64') {
    $target = if ($arch -eq 'x86') { 'i686-win7-windows-msvc' } else { 'x86_64-win7-windows-msvc' }
    foreach ($manifest in $std,'desktop/src-tauri/Cargo.toml','engine/Cargo.toml') {
        cargo fetch --locked --target $target --manifest-path $manifest
    }
    ./tools/Build-Portable.ps1 -Platform "win7-$arch-experimental" -WebView2Sdk $sdk -WebView2Runtime "./runtime/$arch"
    ./tools/Build-Installer.ps1 -Platform "win7-$arch-experimental"
}
```

Windows 7 requires the [Universal C Runtime](https://support.microsoft.com/en-us/servicing/os/windows/2020/04/update-for-universal-c-runtime-in-windows) on the target computer. Both Windows 7 installers include WebView2 109 for the application only. It no longer receives security updates. Windows 10 and 11 builds use the system runtime and reject the fixed runtime option.

To stage another build without replacing earlier packages, pass the same fresh folder to both scripts with `-OutputRoot .local/candidate`. The scripts keep the Cargo build cache at `release/target`. For non-default platforms, the output still goes under the platform name within that folder.

## Windows update packages

Beta 1 users install or extract their first updater-capable release manually. The first build must already trust the public key used to sign later releases. Builds made without a key keep the manual release link. An offline installation can continue editing without an update check.

1. Build each platform with `tools/Build-Portable.ps1 -UpdateCertificate <public.cer>`, adding the platform arguments above. Use the release signing certificate for Windows updates with a 3072 or 4096 bit RSA key and exponent 65537. The script embeds the public modulus in the desktop executable. Never put the private key in the build tree. To rotate keys, ship both public certificates in the transition build, sign that release with the previously trusted key and retain a manual upgrade path.
2. Run the corresponding installer build. Keep the existing per-user identity and application directory for each target. Installed copies use their matching Setup package. Extracted copies use the matching ZIP and the user chooses a new folder. Publish only the variants you support. A missing variant sends people to the release page.
3. Include the reviewed source, dependency archives, notices and release checksums. Verify the final package bytes before signing. The signed manifest binds the repository, channel, tag, release notes, file names, sizes and SHA-256 hashes. This signature is separate from Windows executable signing.

Example offline signing step in PowerShell 7 for a single architecture, on the release workstation with the corresponding signing certificate already in the current user's certificate store. The output file must be new.

```powershell
$version = (Get-Content -Raw ./desktop/src-tauri/tauri.conf.json | ConvertFrom-Json).version
$base = "./release/BimmerStein-Tuning-Suite-$version-windows-x64"
$packages = @("$base-Setup.exe", "$base.zip")
./tools/Sign-UpdateManifest.ps1 -Version $version -Packages $packages `
    -UpdateCertificate ./editor-public.cer -NotesFile ./RELEASE_NOTES.md -OutputFile ./windows.json
```

The script writes a local file only. For an authorized release, upload and verify the exact packages on tag `v<version>` in `CAATZ/bimmerstein-tuning-suite` before updating `updates/windows.json` on the public `rust-preview` branch. Keep the previous release available for recovery. Test upgrades with a copy of the Rust profile and restore that matching profile if rolling back. Do not replace the Python installation or its settings.

### Offline update rehearsal

Use a disposable checkout and a fresh output folder. Run the Rust checks with PowerShell 7 available. The fixture generator makes a temporary in-memory key and inert sample files. It offers the next beta or patch version based on `tauri.conf.json`. Use `-Version` to override the offer. The UI rehearsal requires a version newer than the running app. No test signer, network or installation is needed outside this rehearsal.

```powershell
cargo test --offline --locked --manifest-path desktop/src-tauri/Cargo.toml updates::tests
./tools/New-UpdateFixture.ps1 -Destination ./rehearsal
./tools/Build-Portable.ps1 -UpdateFixtureKey ./rehearsal/public.txt
$env:PILOT_BUILD = "portable"
$env:BIMMERSTEIN_UPDATE_FIXTURE_DIR = (Resolve-Path ./rehearsal).Path
node desktop/tests/updates.mjs
```

The pilot harness provides an isolated profile. Only a fixture build with this profile and the fixture directory can read the local feed. Fixture builds cannot check the public feed or run Setup. To exercise the Setup confirmation screens, compile a debug desktop with `BIMMERSTEIN_UPDATE_FIXTURE_KEY` set to the content of `public.txt`. Keep the same fixture directory, set `$env:PILOT_BUILD = "debug"` and run `node desktop/tests/update-review.mjs`. The test cancels the save prompt and restores the demo edit. Keep fixture output private. Use a fresh source and output directory for release builds.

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
