#Requires -Version 7.3
# Shared by local package preparation and the offline signing step.
function Get-SuiteUpdateKey([System.Security.Cryptography.RSA]$Key) {
    $public = $Key.ExportParameters($false)
    if ($Key.KeySize -notin 3072,4096 -or [Convert]::ToBase64String($public.Exponent) -cne 'AQAB') {
        throw 'Expected an RSA public key with 3072 or 4096 bits and exponent 65537.'
    }
    [Convert]::ToBase64String($public.Modulus)
}

function Get-SuiteUpdatePin([string]$Certificate) {
    if ([IO.Path]::GetExtension($Certificate) -ne '.cer') { throw 'Supply a public .cer file only.' }
    $certificatePath = (Resolve-Path -LiteralPath $Certificate -ErrorAction Stop).Path
    if ([Security.Cryptography.X509Certificates.X509Certificate2]::GetCertContentType($certificatePath) -ne 'Cert') {
        throw 'Expected a public X.509 certificate.'
    }
    $cert = [Security.Cryptography.X509Certificates.X509Certificate2]::new($certificatePath)
    $rsa = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPublicKey($cert)
    try { Get-SuiteUpdateKey $rsa }
    finally { if ($rsa) { $rsa.Dispose() }; $cert.Dispose() }
}

function New-SuiteUpdateManifest {
    param([string]$Version, [string]$Notes, [string[]]$Packages, [System.Security.Cryptography.RSA]$Signer)
    if ($Version -cnotmatch '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-beta\.[1-9][0-9]*)?$' -or
        $Version.Length -gt 64 -or !$Packages.Count -or !$Notes.Trim() -or [Text.Encoding]::UTF8.GetByteCount($Notes) -gt 65536) {
        throw 'Supply the editor version, release notes up to 64 KiB and final Windows packages.'
    }
    $null = Get-SuiteUpdateKey $Signer
    $pattern = '^BimmerStein-Tuning-Suite-' + [regex]::Escape($Version) +
        '-(windows-x(64|86)|win7-x(64|86)-experimental)(-Setup\.exe|\.zip)$'
    $files = [ordered]@{}
    foreach ($file in $Packages) {
        $item = Get-Item -LiteralPath $file -ErrorAction Stop
        if ($item.Name -cnotmatch $pattern -or $files.Contains($item.Name) -or $item.PSIsContainer -or
            $item.Length -le 0 -or $item.Length -gt 256MB) { throw "Invalid or repeated package $file." }
        $files[$item.Name] = @{
            size = $item.Length
            sha256 = (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant()
        }
    }
    $payload = [ordered]@{
        schema = 1; product = 'CAATZ/bimmerstein-tuning-suite'; channel = 'rust-preview'
        version = $Version; tag = "v$Version"; notes = $Notes; files = $files
    }
    $bytes = [Text.Encoding]::UTF8.GetBytes(($payload | ConvertTo-Json -Depth 5 -Compress))
    $signature = $Signer.SignData($bytes, [Security.Cryptography.HashAlgorithmName]::SHA256,
        [Security.Cryptography.RSASignaturePadding]::Pkcs1)
    $result = @{payload=[Convert]::ToBase64String($bytes); signature=[Convert]::ToBase64String($signature)} |
        ConvertTo-Json -Compress
    if ($result.Length -gt 262144) { throw 'Shorten the release notes.' }
    $result
}
