#Requires -Version 7.3
# Run after fetching both locked manifests into Cargo's default crates.io cache.
# Never modify a registry tarball. Use the pinned source URL for packages
# distributed separately from the bundled archives.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OutDir,
    [string]$Target = 'x86_64-pc-windows-msvc'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$arch = if ($Target.StartsWith('i686-')) { 'x86' } else { 'x64' }
$legacy = $Target.Contains('-win7-')
$dest = [IO.Path]::GetFullPath($OutDir)
$notices = Join-Path $dest 'notices'
$zip = Join-Path $dest 'Rust-dependencies.zip'
if ((Test-Path $notices) -or (Test-Path $zip)) { throw 'Choose a fresh output folder.' }

# Cargo metadata supplies the Windows graph, including build tools. Its format
# lacks registry checksums, so match those against the two Cargo v4 lockfiles.
$packages = @{}
foreach ($project in 'engine','desktop/src-tauri') {
    $lock = Get-Content -Raw -LiteralPath "$root/$project/Cargo.lock"
    $digests = @{}
    foreach ($block in ($lock -split '\[\[package\]\]')) {
        if ($block -match '(?s)^\s*name = "([^"]+)"\s+version = "([^"]+)"\s+source = "registry\+[^"]+"\s+checksum = "([a-f0-9]{64})"') {
            $digests["$($Matches[1])-$($Matches[2])"] = $Matches[3]
        }
    }
    $json = cargo metadata --offline --locked --format-version 1 --filter-platform $target --manifest-path "$root/$project/Cargo.toml"
    if ($LASTEXITCODE) { throw "Failed to read Cargo metadata for $project" }
    foreach ($p in ($json | ConvertFrom-Json -AsHashtable).packages) {
        if (!$p.source) { continue }
        $id = "$($p.name)-$($p.version)"
        if ($p.source -ne 'registry+https://github.com/rust-lang/crates.io-index' -or !$digests[$id] -or !$p.license) {
            throw "Review source or license for $id"
        }
        if ($packages[$id] -and $packages[$id].sha256 -ne $digests[$id]) { throw "Different sources for $id" }
        $src = [IO.DirectoryInfo]::new((Split-Path $p.manifest_path)).Parent
        $file = Join-Path $src.Parent.Parent.FullName "cache/$($src.Name)/$id.crate"
        if ((Get-FileHash -LiteralPath $file).Hash -ne $digests[$id]) { throw "Registry checksum mismatch for $id" }
        $packages[$id] = [pscustomobject]@{name=$p.name;version=$p.version;license=$p.license;sha256=$digests[$id];file=$file}
    }
}

$sysroot = rustc --print sysroot
if ($LASTEXITCODE -or !(Test-Path "$sysroot/share/doc/rust/COPYRIGHT-library.html")) {
    throw 'Use the matching Rust toolchain with rust-docs installed.'
}
$null = New-Item -ItemType Directory -Path "$notices/texts"
$index = @{}
$utf8 = [Text.UTF8Encoding]::new($false,$true)
function Add-LicenseText([byte[]]$Bytes) {
    $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($Bytes)).ToLowerInvariant()
    $name = 'texts/' + $hash.Substring(0,20) + '.txt'
    if ($index[$name] -and $index[$name] -ne $hash) { throw 'License filename collision.' }
    $index[$name] = $hash
    if (!$utf8.GetString($Bytes).Trim()) { throw 'Empty license.' }
    [IO.File]::WriteAllBytes("$notices/$name",$Bytes)
    return $name
}

# These packages include unrelated contributor material. Keep the full
# notice inventory and point directly to the exact locked sources.
$registryOnly = @('brotli-decompressor','dom_query','flate2','icu_collections','memchr')
# The release's shared dependency ZIP was prepared for x64.
if ($arch -eq 'x86') { $registryOnly += 'windows_i686_msvc' }
# Read the texts from the verified packages themselves, including nested notices.
$rows = foreach ($id in ($packages.Keys | Sort-Object)) {
    $p = $packages[$id]
    $refs = @()
    $stream = [IO.File]::OpenRead($p.file)
    $gz = [IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionMode]::Decompress)
    $tar = [System.Formats.Tar.TarReader]::new($gz)
    try {
        while ($entry = $tar.GetNextEntry()) {
            if (!$entry.DataStream) { continue }
            $base = [IO.Path]::GetFileName($entry.Name)
            if ($base -match '^(LICENSE|LICENCE|COPYRIGHT|UNLICENSE|NOTICE|THIRD[-_ .]?PARTY|COPYING|AUTHORS|PATENTS|CREDITS|ATTRIBUTION)([-_. ]|$)') {
                $buffer = [IO.MemoryStream]::new()
                $entry.DataStream.CopyTo($buffer)
                $refs += Add-LicenseText $buffer.ToArray()
                $buffer.Dispose()
            } elseif ($entry.Name -eq "webview2-com-sys-0.39.1/$arch/WebView2LoaderStatic.lib") {
                $loader = (Get-FileHash -InputStream $entry.DataStream).Hash
            }
        }
    } finally { $tar.Dispose(); $gz.Dispose(); $stream.Dispose() }

    # Five packages omit a top-level license. The Dropbox BSD text is also
    # shipped in alloc-no-stdlib. selectors references the standard MPL 2.0.
    switch ($id) {
        'alloc-stdlib-0.3.0' { $refs += $dropbox }
        'alloc-no-stdlib-3.0.0' { $dropbox = $refs[0] }
        'cssparser-0.38.0' { $mpl = $refs[0] }
        'selectors-0.41.0' { $refs += $mpl }
        { $_ -in 'webview2-com-0.39.1','webview2-com-sys-0.39.1','webview2-com-macros-0.8.1' } {
            $refs += 'webview2-rs-MIT.txt'
        }
        'webview2-com-sys-0.39.1' { $refs += 'WebView2-SDK-LICENSE.txt','WebView2-SDK-NOTICE.txt' }
    }
    if (!$refs.Count -or $refs -contains $null) { throw "Missing license for $id" }
    $source = if ($p.name -in $registryOnly) {
        "https://static.crates.io/crates/$($p.name)/$id.crate"
    } else { "crates/$id.crate" }
    [pscustomobject]@{name=$p.name;version=$p.version;license=$p.license;sha256=$p.sha256;notices=$refs -join ' ';source=$source}
}
$sdk = '1.0.3800.47'
$expected = @{
    x64 = '89C6B872783B8F6C3CEDBFF618ADB42082D455C615453AE10CFC753F1E8F25D8'
    x86 = '0513F7E61304321F2D91E1851475BE07E091042AA3640597E660608F72521E6C'
}
$noticeDir = "$root/docs/notices"
if ($legacy) {
    $sdk = '1.0.1518.46'
    $expected = @{
        x64 = 'CDD25193BB80A1128F9CD9867E901F9A9D746D8E49A82A326BABD0ABCE07DA05'
        x86 = 'F8A29A46BD38CF41C361374EBF3D47BEAD974CAA57F1325337DD39523D313FE9'
    }
    $loader = (Get-FileHash -LiteralPath "$dest/portable/WebView2Loader.dll").Hash
    $noticeDir = "$dest/portable/docs/notices"
}
if ($loader -ne $expected[$arch]) {
    throw 'Verify the static loader against its Microsoft.Web.WebView2 NuGet package.'
}
foreach ($name in 'webview2-rs-MIT.txt','WebView2-SDK-LICENSE.txt','WebView2-SDK-NOTICE.txt') {
    Copy-Item -LiteralPath "$noticeDir/$name" -Destination $notices
}
Copy-Item -LiteralPath "$sysroot/share/doc/rust/COPYRIGHT-library.html" -Destination $notices
Copy-Item -LiteralPath "$sysroot/share/doc/rust/licenses" -Recurse -Destination $notices
$rows | Export-Csv -LiteralPath "$notices/Rust-packages.csv" -Encoding utf8
$version = rustc --version
@"
Rust dependency notices for $target
$version

Rust-packages.csv lists Cargo packages, including build tools, with their
declared license expressions, SHA-256 checksums and space-separated paths
to the license texts in this directory. Identical texts are shared.
COPYRIGHT-library.html and licenses/ accompany the Rust standard library.

The source column gives the path in Rust-dependencies.zip or a direct
registry URL for the exact source package. The ZIP includes the MPL-covered
sources. Each .crate file is an unmodified gzip-compressed tar archive.
Verify the file against the sha256 column before extracting it.

Additional notices for the versions in this distribution

* alloc-stdlib 0.3.0 uses the Dropbox license from the repository root.
  https://github.com/dropbox/rust-alloc-no-stdlib/blob/0a81fd6928ea3b33c8cd484aa4575d50ffb98012/LICENSE
* selectors 0.41.0 includes an MPL 2.0 header in lib.rs. Its full license
  text is shared with cssparser.
* The Rust WebView2 bindings use the same MIT license at both revisions.
  https://github.com/wravery/webview2-rs/blob/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE
  https://github.com/wravery/webview2-rs/blob/dffa41a8a46d3f5565eefbff2de57d38d399f158/LICENSE
* The $arch loader matches Microsoft.Web.WebView2 SDK $sdk.
  WebView2-SDK-LICENSE.txt and WebView2-SDK-NOTICE.txt come from that SDK.
  https://www.nuget.org/packages/Microsoft.Web.WebView2/$sdk
"@ | Set-Content -LiteralPath "$notices/README.txt" -Encoding utf8

$archive = [IO.Compression.ZipFile]::Open($zip,[IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($row in $rows) {
        if ($row.source.StartsWith('https://')) { continue }
        $id = "$($row.name)-$($row.version)"
        $null = [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive,$packages[$id].file,$row.source,[IO.Compression.CompressionLevel]::NoCompression)
    }
    foreach ($file in Get-ChildItem $notices -File -Recurse) {
        $name = [IO.Path]::GetRelativePath($dest,$file.FullName).Replace('\','/')
        $null = [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive,$file.FullName,$name)
    }
} finally { $archive.Dispose() }
"Verified $($rows.Count) Cargo packages and collected $($index.Count) distinct license files."
