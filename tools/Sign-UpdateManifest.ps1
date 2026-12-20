#Requires -Version 7.3
# Offline only. Use the Windows updates certificate already provisioned
# in the release operator's certificate store. Never export the private key.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$NotesFile,
    [Parameter(Mandatory)][string[]]$Packages,
    [Parameter(Mandatory)][string]$UpdateCertificate,
    [Parameter(Mandatory)][string]$OutputFile
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/UpdateManifest.ps1"
$pin = Get-SuiteUpdatePin $UpdateCertificate
$public = [Security.Cryptography.X509Certificates.X509Certificate2]::new((Resolve-Path -LiteralPath $UpdateCertificate).Path)
try { $cert = Get-Item -LiteralPath "Cert:\CurrentUser\My\$($public.Thumbprint)" }
finally { $public.Dispose() }
$key = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPrivateKey($cert)
try {
    if (!$key -or (Get-SuiteUpdateKey $key) -cne $pin) { throw 'The editor signing certificate does not match.' }
    $notes = Get-Content -LiteralPath $NotesFile -Raw -Encoding utf8
    $manifest = New-SuiteUpdateManifest -Version $Version -Notes $notes -Packages $Packages -Signer $key
    $path = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputFile)
    $stream = [IO.File]::Open($path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
    try { $stream.Write([Text.Encoding]::UTF8.GetBytes($manifest)) }
    finally { $stream.Dispose() }
} finally { if ($key) { $key.Dispose() }; $cert.Dispose() }
