# Check a release's installer, SHA-256 file and publisher signature, as the app does.
# Run it on the files before publishing. Actions repeats it once published.
param([Parameter(Mandatory)][string]$Installer,[Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
if ($Version -notmatch '^\d+\.\d+\.\d+(-(beta|rc)\.\d+)?$') { throw 'Expected X.Y.Z, X.Y.Z-beta.N or X.Y.Z-rc.N' }
$exe = Get-Item -LiteralPath $Installer
$name = "Fynvi-$Version-Setup.exe"
if ($exe.Name -ne $name) { throw "Expected the installer to be named $name" }
$digest = (Get-FileHash -Algorithm SHA256 -LiteralPath $exe.FullName).Hash
$sumFile = Join-Path $exe.DirectoryName "Fynvi-$Version-SHA256.txt"
if (!(Test-Path -LiteralPath $sumFile)) { throw "Missing Fynvi-$Version-SHA256.txt" }
if (([IO.File]::ReadAllText($sumFile)).Trim() -ne "$digest  $name") { throw 'The installer does not match its SHA-256 file.' }
if (!(Test-Path -LiteralPath "$($exe.FullName).sig")) { throw 'The installer is not signed: its .sig file is missing.' }
$signature = [IO.File]::ReadAllBytes("$($exe.FullName).sig")
$key = [Security.Cryptography.CngKey]::Import([IO.File]::ReadAllBytes((Join-Path $PSScriptRoot 'src\publisher.bin')), [Security.Cryptography.CngKeyBlobFormat]::GenericPublicBlob)
$rsa = [Security.Cryptography.RSACng]::new($key)
try {
    $payload = [byte[]]([Text.Encoding]::ASCII.GetBytes("Fynvi/installer/$Version/") + [IO.File]::ReadAllBytes($exe.FullName))
    if (!$rsa.VerifyData($payload, $signature, [Security.Cryptography.HashAlgorithmName]::SHA256, [Security.Cryptography.RSASignaturePadding]::Pkcs1)) {
        throw 'The publisher signature is not valid for this installer and version.'
    }
} finally { $rsa.Dispose() }
Write-Host "Verified $name`: SHA-256 and publisher signature match."
