#Requires -Version 7.3
# Package the same Windows application that was built by Build-Portable.ps1.
[CmdletBinding()]
param(
    [string]$CompilerPath = 'ISCC.exe',
    [ValidateSet('windows-x64','windows-x86','win7-x64-experimental','win7-x86-experimental')]
    [string]$Platform = 'windows-x64',
    [string]$OutputRoot
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$out = if ($OutputRoot) {
    $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputRoot)
} else { Join-Path $root 'release' }
if ($Platform -ne 'windows-x64') { $out = Join-Path $out $Platform }
$app = Join-Path $out 'portable'
$config = Get-Content -Raw "$root/desktop/src-tauri/tauri.conf.json" | ConvertFrom-Json
$version = $config.version
if ($config.identifier -ne 'com.bimmerstein.tuningsuite.rust' -or
    $version -notmatch '^(\d+\.\d+\.\d+)-beta\.(\d+)$') {
    throw 'Expected a Rust preview build.'
}
$numericVersion = "$($Matches[1]).$($Matches[2])"
$name = "BimmerStein-Tuning-Suite-$version-$Platform"
$bundled = Test-Path -LiteralPath "$app/WebView2/msedgewebview2.exe"
if ($bundled -ne $Platform.StartsWith('win7-')) {
    throw 'Only Windows 7 installers require and include WebView2.'
}
if ($bundled -and (Get-Item -LiteralPath "$app/WebView2/msedgewebview2.exe").VersionInfo.ProductVersion -ne '109.0.1518.78') {
    throw 'Unexpected bundled WebView2 version.'
}
$setup = "$out/$name-Setup.exe"
if ((Test-Path -LiteralPath $setup) -or (Test-Path -LiteralPath "$setup.sha256")) {
    throw "Installer or checksum already exists at $setup."
}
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

$defines = @()
if ($Platform.Contains('-x86')) { $defines += '/DWin32Build' }
if ($bundled) {
    $terms = Join-Path $out 'SetupTerms.txt'
    Get-Content -Raw -LiteralPath "$app/docs/notices/WebView2-Runtime-LICENSE.txt","$app/LICENSE" |
        Set-Content -LiteralPath $terms -Encoding utf8BOM
    $defines += '/DLegacyBuild', "/DRuntimeTerms=$terms"
}
& $CompilerPath /Q @defines "/DAppVersion=$version" "/DNumericVersion=$numericVersion" "/DPayload=$app" "/O$out" "/F$name-Setup" "$root/packaging/preview.iss"
if ($LASTEXITCODE -or !(Test-Path -LiteralPath $setup)) { throw 'Inno Setup compilation failed.' }
(Get-FileHash -LiteralPath $setup).Hash.ToLowerInvariant() + "  $name-Setup.exe" |
    Set-Content -LiteralPath "$setup.sha256" -Encoding ascii
Write-Output $setup
