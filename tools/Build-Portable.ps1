#Requires -Version 7.3
# Build with an already populated Cargo cache and a frozen pnpm install.
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$out = Join-Path $root 'release'
$app = Join-Path $out 'portable'
$target = 'x86_64-pc-windows-msvc'
$config = Get-Content -Raw "$root/desktop/src-tauri/tauri.conf.json" | ConvertFrom-Json
$version = $config.version
$archive = "$out/BimmerStein-Tuning-Suite-$version-windows-x64.zip"
if ((Test-Path $app) -or (Test-Path $archive) -or (Test-Path "$out/Rust-dependencies.zip")) {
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
Push-Location $root
try {
    $env:CARGO_TARGET_DIR = "$out/target"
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
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    pnpm.cmd --dir desktop run check
    if ($LASTEXITCODE) { throw 'Frontend checks failed.' }
    pnpm.cmd --dir desktop exec vite build
    if ($LASTEXITCODE) { throw 'Frontend build failed.' }
    cargo build --locked --offline --release --target $target --manifest-path desktop/src-tauri/Cargo.toml
    if ($LASTEXITCODE) { throw 'Desktop build failed.' }
    cargo build --locked --offline --release --target $target --manifest-path engine/Cargo.toml --bin suite
    if ($LASTEXITCODE) { throw 'CLI build failed.' }
} finally {
    Pop-Location
    $env:CARGO_TARGET_DIR = $oldTarget
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
}

$bin = "$out/target/$target/release"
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
& "$PSScriptRoot/Collect-RustNotices.ps1" -OutDir $out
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
