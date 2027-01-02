param([string]$Exe,[string]$Version,[switch]$Initialise,[switch]$Installer,[string]$KeyFile)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Security
if (!$KeyFile) { $KeyFile=Join-Path $PSScriptRoot 'work\publisher.dpapi' }
$public=Join-Path $PSScriptRoot 'src\publisher.bin'
$rsa=[Security.Cryptography.RSACng]::new(3072)
try {
 if($Initialise){
    if((Test-Path $keyFile) -or (Test-Path $public)){ throw 'Publisher already exists' }
    [void][IO.Directory]::CreateDirectory((Split-Path $keyFile))
    $private=$rsa.Key.Export([Security.Cryptography.CngKeyBlobFormat]::GenericPrivateBlob)
    [IO.File]::WriteAllBytes($keyFile,[Security.Cryptography.ProtectedData]::Protect($private,$null,'CurrentUser'))
    [IO.File]::WriteAllBytes($public,$rsa.Key.Export([Security.Cryptography.CngKeyBlobFormat]::GenericPublicBlob))
    return
 }
 $blob=[Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($keyFile),$null,'CurrentUser')
 $rsa.Dispose()
 $rsa=[Security.Cryptography.RSACng]::new([Security.Cryptography.CngKey]::Import($blob,[Security.Cryptography.CngKeyBlobFormat]::GenericPrivateBlob))
 if($Version -notmatch '^\d+\.\d+\.\d+(-(beta|rc)\.\d+)?$'){ throw 'Expected X.Y.Z, X.Y.Z-beta.N or X.Y.Z-rc.N' }
 $path=(Resolve-Path -LiteralPath $Exe).Path
 $actual=(Get-Item -LiteralPath $path).VersionInfo.FileVersion.Trim()
 if($Installer){
   $number=$Version -replace '-.*'
   if($actual -ne $number -and $actual -ne "$number.0"){throw 'Installer version mismatch'}
   if([IO.Path]::GetFileName($path) -ne "Fynvi-$Version-Setup.exe"){throw 'Unexpected installer filename'}
   $domain="Fynvi/installer/$Version/"
 } else {
   if($actual -ne $Version){throw 'Version mismatch'}
   $domain="Luma/$Version/"
 }
 $payload=[byte[]]([Text.Encoding]::ASCII.GetBytes($domain)+[IO.File]::ReadAllBytes($path))
 [IO.File]::WriteAllBytes("$path.sig",$rsa.SignData($payload,[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.RSASignaturePadding]::Pkcs1))
} finally {$rsa.Dispose()}
