#Requires -Version 7.3
# Package the same Windows application that was built by Build-Portable.ps1.
[CmdletBinding()]
param([string]$CompilerPath = 'ISCC.exe')

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$out = Join-Path $root 'release'
$app = Join-Path $out 'portable'
$config = Get-Content -Raw "$root/desktop/src-tauri/tauri.conf.json" | ConvertFrom-Json
$version = $config.version
if ($config.identifier -ne 'com.bimmerstein.tuningsuite.rust' -or
    $version -notmatch '^(\d+\.\d+\.\d+)-beta\.(\d+)$') {
    throw 'Expected a Rust preview build.'
}
$numericVersion = "$($Matches[1]).$($Matches[2])"
$name = "BimmerStein-Tuning-Suite-$version-windows-x64"
$setup = "$out/$name-Setup.exe"
if (Test-Path -LiteralPath $setup) { throw "Installer already exists at $setup." }
if ((Get-Item -LiteralPath "$app/BimmerStein-Tuning-Suite.exe").VersionInfo.ProductVersion -ne $version) {
    throw 'Build the matching portable release first.'
}

# An unpacked copy may have been used for testing. Never ship extra or changed files.
$zip = [IO.Compression.ZipFile]::OpenRead("$out/$name.zip")
try {
    $files = @(Get-ChildItem -LiteralPath $app -Recurse -File -Force)
    if ($files.Count -ne $zip.Entries.Count) { throw 'Portable file count differs from the ZIP.' }
    foreach ($file in $files) {
        $path = [IO.Path]::GetRelativePath($app, $file.FullName).Replace('\','/')
        $entry = $zip.GetEntry($path)
        if (!$entry) { throw "Unexpected portable file $path." }
        $stream = $entry.Open()
        try { $expected = (Get-FileHash -InputStream $stream).Hash }
        finally { $stream.Dispose() }
        if ((Get-FileHash -LiteralPath $file.FullName).Hash -ne $expected) {
            throw "Portable file differs from the ZIP: $path"
        }
    }
} finally { $zip.Dispose() }

& $CompilerPath /Q "/DAppVersion=$version" "/DNumericVersion=$numericVersion" "/F$name-Setup" "$root/packaging/preview.iss"
if ($LASTEXITCODE -or !(Test-Path -LiteralPath $setup)) { throw 'Inno Setup compilation failed.' }
(Get-FileHash -LiteralPath $setup).Hash.ToLowerInvariant() + "  $name-Setup.exe" |
    Set-Content -LiteralPath "$setup.sha256" -Encoding ascii
Write-Output $setup
