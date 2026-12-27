#Requires -Version 7.3
# Build with an already populated Cargo cache and a frozen pnpm install.
[CmdletBinding()]
param(
    [ValidateSet('windows-x64','windows-x86','win7-x64-experimental','win7-x86-experimental')]
    [string]$Platform = 'windows-x64',
    [string]$WebView2Sdk,
    [string]$WebView2Runtime,
    [string[]]$UpdateCertificate,
    [string]$UpdateFixtureKey,
    [string]$OutputRoot
)

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/UpdateManifest.ps1"
if ($UpdateCertificate -and $UpdateFixtureKey) { throw 'Choose release pins or an offline rehearsal.' }
$pins = @(foreach ($file in $UpdateCertificate) { Get-SuiteUpdatePin $file })
if ($UpdateFixtureKey) {
    $fixturePin = (Get-Content -Raw -LiteralPath $UpdateFixtureKey).Trim()
    if ([Convert]::FromBase64String($fixturePin).Length -notin 384,512) { throw 'Invalid fixture key.' }
    Write-Warning 'Offline fixture build. Do not distribute.'
}
$root = Split-Path -Parent $PSScriptRoot
$cache = Join-Path $root 'release/target'
$out = if ($OutputRoot) {
    $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputRoot)
} else { Join-Path $root 'release' }
if ($Platform -ne 'windows-x64') { $out = Join-Path $out $Platform }
$app = Join-Path $out 'portable'
$arch = $Platform.Split('-')[1]
$cpu = if ($arch -eq 'x86') { 'i686' } else { 'x86_64' }
$legacy = $Platform.StartsWith('win7-')
if ($legacy) {
    if (!$WebView2Runtime) { throw 'Supply the fixed WebView2 109 runtime directory for this target.' }
    $WebView2Runtime = (Resolve-Path -LiteralPath $WebView2Runtime).Path
    # Pin the entire application-local payload, including the architecture-specific loader.
    $expected = @{
        x64 = '402F13DA63F1F295B6EBD881A20D2B1D66D2824206294F7E6BEA2FA09AB70E01'
        x86 = '471BE0639844F2E062BD23521217F3E9A9E8EB9050B5981AE7B8850328889310'
    }
    [string[]]$inventory = foreach ($file in Get-ChildItem -LiteralPath $WebView2Runtime -Recurse -Force) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Unexpected runtime link.' }
        if ($file.PSIsContainer) { continue }
        $path = [IO.Path]::GetRelativePath($WebView2Runtime, $file.FullName).Replace('\','/')
        $path + ' ' + (Get-FileHash -LiteralPath $file.FullName).Hash
    }
    [Array]::Sort($inventory, [StringComparer]::Ordinal)
    $bytes = [Text.Encoding]::UTF8.GetBytes(($inventory -join [char]10))
    if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)) -ne $expected[$arch]) {
        throw "Expected the complete WebView2 109.0.1518.78 $arch fixed runtime."
    }
} elseif ($WebView2Runtime) {
    throw 'Only Windows 7 builds include WebView2.'
}
$vendor = if ($legacy) { 'win7' } else { 'pc' }
$target = "$cpu-$vendor-windows-msvc"
$config = Get-Content -Raw "$root/desktop/src-tauri/tauri.conf.json" | ConvertFrom-Json
$version = $config.version
$archive = "$out/BimmerStein-Tuning-Suite-$version-$Platform.zip"
if ((Test-Path -LiteralPath $app) -or (Test-Path -LiteralPath $archive) -or
    (Test-Path -LiteralPath "$out/Rust-dependencies.zip") -or (Test-Path -LiteralPath "$out/notices") -or
    (Test-Path -LiteralPath "$archive.sha256") -or (Test-Path -LiteralPath "$out/Rust-dependencies.zip.sha256")) {
    throw 'Use a fresh output directory for this candidate.'
}
if ($config.identifier -ne 'com.bimmerstein.tuningsuite.rust' -or
    $version -ne (Get-Content -Raw "$root/desktop/package.json" | ConvertFrom-Json).version) {
    throw 'Check the application identity and release version.'
}
foreach ($project in 'engine','desktop/src-tauri') {
    if ((Get-Content "$root/$project/Cargo.toml") -notcontains ('version = "' + $version + '"')) {
        throw "Version mismatch in $project."
    }
}
if ((Get-FileHash "$root/desktop/pnpm-lock.yaml").Hash -ne
    (Get-FileHash "$root/desktop/node_modules/.pnpm/lock.yaml").Hash) {
    throw 'Install the locked frontend dependencies before building.'
}

$oldTarget = $env:CARGO_TARGET_DIR
$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
$oldPins = $env:BIMMERSTEIN_UPDATE_KEYS
$oldFixture = $env:BIMMERSTEIN_UPDATE_FIXTURE_KEY
Push-Location $root
try {
    # A build without explicit arguments cannot inherit a signer or a test feed.
    $env:BIMMERSTEIN_UPDATE_KEYS = if ($pins.Count) { $pins -join ';' } else { $null }
    $env:BIMMERSTEIN_UPDATE_FIXTURE_KEY = if ($UpdateFixtureKey) { $fixturePin } else { $null }
    $env:CARGO_TARGET_DIR = $cache
    # Pass flags separately so paths containing spaces also work. Apply the
    # specific source and registry mappings after the broader home mapping.
    $flags = @(
        "--remap-path-prefix=$env:USERPROFILE=/user"
        "--remap-path-prefix=$HOME\.cargo=/cargo"
        "--remap-path-prefix=$root=/src"
        '-Cstrip=symbols'
        '-Clink-arg=/PDBALTPATH:%_PDB%'
    )
    if ($env:CARGO_HOME) { $flags += "--remap-path-prefix=$env:CARGO_HOME=/cargo" }
    $extra = @()
    if ($legacy) {
        # The Windows 7 targets require building the standard library from source.
        if (!$WebView2Sdk -or (Get-FileHash -LiteralPath $WebView2Sdk).Hash -ne
            '63020B2D569D09A2098AE1CA20DD4CC281885F794AA00FC8812C6AB52DD49618') {
            throw 'Supply the original Microsoft.Web.WebView2 1.0.1518.46 NuGet package.'
        }
        $sdk = Join-Path $cache "webview2-109-$arch"
        if (!(Test-Path $sdk)) { [IO.Compression.ZipFile]::ExtractToDirectory($WebView2Sdk,$sdk) }
        # The current MSVC bindings request this library name. Link the SDK 109
        # import library instead of the static loader that imports newer APIs.
        Copy-Item -LiteralPath "$sdk/build/native/$arch/WebView2Loader.dll.lib" -Destination "$sdk/WebView2LoaderStatic.lib"
        $flags += @('--cfg=windows_slim_errors', '-Ctarget-feature=+crt-static', "-Lnative=$sdk")
        $extra += '-Zbuild-std=std,panic_unwind'
    }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    pnpm.cmd --dir desktop run check
    if ($LASTEXITCODE) { throw 'Frontend checks failed.' }
    pnpm.cmd --dir desktop exec vite build
    if ($LASTEXITCODE) { throw 'Frontend build failed.' }
    if ($legacy) {
        # Resolve these imports from Ole32 before the bindings pull in Combase
        # (Windows 8+). The x86 import names use stdcall decoration.
        $symbols = if ($arch -eq 'x86') {
            '_CoTaskMemAlloc@4','_CoTaskMemFree@4','_CoCreateFreeThreadedMarshaler@8'
        } else { 'CoTaskMemAlloc','CoTaskMemFree','CoCreateFreeThreadedMarshaler' }
        $link = foreach ($symbol in $symbols) { "-Zpre-link-arg=/INCLUDE:__imp_$symbol" }
        cargo rustc @extra --locked --offline --release --target $target --manifest-path desktop/src-tauri/Cargo.toml -- @link '-Zpre-link-arg=ole32.lib'
    } else {
        cargo build --locked --offline --release --target $target --manifest-path desktop/src-tauri/Cargo.toml
    }
    if ($LASTEXITCODE) { throw 'Desktop build failed.' }
    cargo build @extra --locked --offline --release --target $target --manifest-path engine/Cargo.toml --bin suite
    if ($LASTEXITCODE) { throw 'CLI build failed.' }
} finally {
    Pop-Location
    $env:CARGO_TARGET_DIR = $oldTarget
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
    $env:BIMMERSTEIN_UPDATE_KEYS = $oldPins
    $env:BIMMERSTEIN_UPDATE_FIXTURE_KEY = $oldFixture
}

$bin = "$cache/$target/release"
if ((Get-Item "$bin/suite-desktop.exe").VersionInfo.ProductVersion -ne $version) {
    throw 'Check the version in the desktop executable.'
}
$docs = if (Test-Path "$root/docs/preview/README.md") { "$root/docs/preview" } else { $root }
$null = New-Item -ItemType Directory -Path "$app/notices/Frontend"
Copy-Item -LiteralPath "$bin/suite-desktop.exe" -Destination "$app/BimmerStein-Tuning-Suite.exe"
Copy-Item -LiteralPath "$bin/suite.exe","$root/LICENSE","$root/THIRD_PARTY_NOTICES.md",
    "$docs/README.md","$docs/RELEASE_NOTES.md" -Destination $app
foreach ($file in 'docs/BUILD.md','docs/USER_GUIDE.md','desktop/public/fonts/OFL.txt','desktop/public/icons/LICENSE-lucide.txt') {
    $null = New-Item -ItemType Directory -Force -Path (Split-Path "$app/$file")
    Copy-Item -LiteralPath "$root/$file" -Destination "$app/$file"
}
Copy-Item -LiteralPath "$root/docs/notices" -Destination "$app/docs/notices" -Recurse
if ($legacy) {
    Copy-Item -LiteralPath "$sdk/build/native/$arch/WebView2Loader.dll" -Destination $app
    Copy-Item -LiteralPath "$sdk/LICENSE.txt" -Destination "$app/docs/notices/WebView2-SDK-LICENSE.txt"
    Copy-Item -LiteralPath "$sdk/NOTICE.txt" -Destination "$app/docs/notices/WebView2-SDK-NOTICE.txt"
    Copy-Item -LiteralPath $WebView2Runtime -Destination "$app/WebView2" -Recurse -Force
    Copy-Item -LiteralPath "$root/packaging/WebView2-109.txt" -Destination "$app/docs/notices/WebView2-Runtime-LICENSE.txt"
}
$modules = "$root/desktop/node_modules"
$licenses = @{
    'Svelte-MIT.md' = 'svelte/LICENSE.md'
    'clsx-MIT.txt' = '.pnpm/clsx@2.1.1/node_modules/clsx/license'
    'Three-MIT.txt' = 'three/LICENSE'
    'Tauri-API-MIT.txt' = '@tauri-apps/api/LICENSE-MIT'
    'Tauri-API-Apache.txt' = '@tauri-apps/api/LICENSE-APACHE-2.0'
}
foreach ($entry in $licenses.GetEnumerator()) {
    Copy-Item -LiteralPath "$modules/$($entry.Value)" -Destination "$app/notices/Frontend/$($entry.Key)"
}
& "$PSScriptRoot/Collect-RustNotices.ps1" -OutDir $out -Target $target
Copy-Item -LiteralPath "$out/notices" -Destination "$app/notices/Rust" -Recurse
$hashes = foreach ($file in Get-ChildItem $app -Recurse -File | Sort-Object FullName) {
    $name = [IO.Path]::GetRelativePath($app,$file.FullName).Replace('\','/')
    (Get-FileHash -LiteralPath $file.FullName).Hash.ToLowerInvariant() + '  ' + $name
}
$hashes | Set-Content "$app/SHA256SUMS" -Encoding ascii
[IO.Compression.ZipFile]::CreateFromDirectory($app,$archive,[IO.Compression.CompressionLevel]::Optimal,$false)
foreach ($file in $archive,"$out/Rust-dependencies.zip") {
    (Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant() + '  ' + (Split-Path $file -Leaf) |
        Set-Content -LiteralPath "$file.sha256" -Encoding ascii
}
Write-Output $archive
