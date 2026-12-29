#Requires -Version 7.3
# Synthetic offline rehearsal. Only the public key survives. The named
# packages contain text, never a runnable installer or a real update.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Destination,
    [string]$Version
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/UpdateManifest.ps1"
if (!$PSBoundParameters.ContainsKey('Version')) {
    $current = (Get-Content -Raw -LiteralPath "$PSScriptRoot/../desktop/src-tauri/tauri.conf.json" | ConvertFrom-Json).version
    # Advance the beta number for previews or the patch number for stable builds.
    if ($current -cnotmatch '^(\d+\.\d+\.(?:\d+-beta\.)?)(\d+)$') { throw 'Unsupported desktop version.' }
    $Version = $Matches[1] + ([long]$Matches[2] + 1)
}
if ($Version -cnotmatch '^\d+\.\d+\.\d+(-beta\.\d+)?$') { throw 'Use a release version.' }
$dir = (New-Item -ItemType Directory -Path $Destination).FullName
$key = [System.Security.Cryptography.RSA]::Create(3072)
try {
    [IO.File]::WriteAllText("$dir/public.txt", (Get-SuiteUpdateKey $key))
    $files = foreach ($suffix in 'windows-x64.zip','windows-x64-Setup.exe','windows-x86-Setup.exe',
        'win7-x64-experimental-Setup.exe','win7-x86-experimental-Setup.exe') {
        $path = Join-Path $dir "BimmerStein-Tuning-Suite-$Version-$suffix"
        [IO.File]::WriteAllText($path, ("Offline update rehearsal for $suffix. " * 4000))
        $path
    }
    $manifest = New-SuiteUpdateManifest -Version $Version -Signer $key -Packages $files -Notes 'Offline update rehearsal. These sample files cannot be installed.'
    [IO.File]::WriteAllText("$dir/windows.json", $manifest)
} finally { $key.Dispose() }
