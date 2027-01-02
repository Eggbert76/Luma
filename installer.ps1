# Build the machine-wide Inno Setup installer without installing the compiler on this PC.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$exe = Get-Item 'target\release\Fynvi.exe'
if ($exe.VersionInfo.FileVersion -ne '4.5.0-alpha.2') { throw 'Build Fynvi 4.5.0-alpha.2 first.' }
.\audit-release.ps1
$tool = (New-Item -ItemType Directory -Force 'target\inno-tool').FullName
$compiler = Join-Path $tool 'compiler\ISCC.exe'
if (!(Test-Path -LiteralPath $compiler)) {
    $download = Join-Path $tool 'innosetup-6.7.4.exe'
    Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/jrsoftware/issrc/releases/download/is-6_7_4/innosetup-6.7.4.exe' -OutFile $download -TimeoutSec 180
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $download).Hash -ne 'A549929319F9120716677C685535CA4671E4B937B5FDC87E2585F32D8EB30E8C') { throw 'Inno Setup compiler checksum mismatch.' }
    $sig = Get-AuthenticodeSignature -LiteralPath $download
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'CN=Pyrsys B\.V\.') { throw 'Invalid Inno Setup publisher signature.' }
    $dest = Join-Path $tool 'compiler'
    $p = Start-Process -FilePath $download -ArgumentList @('/PORTABLE=1','/CURRENTUSER','/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/NOICONS',"/DIR=`"$dest`"") -WindowStyle Hidden -Wait -PassThru
    if ($p.ExitCode -ne 0 -or !(Test-Path -LiteralPath $compiler)) { throw "Compiler setup failed: $($p.ExitCode)" }
}
$stage = (New-Item -ItemType Directory -Force 'target\installer').FullName
# Reuse the app's generated Fynvi mark for the Setup executable.
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $pwd 'target' }
$icon = Get-ChildItem (Join-Path $target 'release\build') -Recurse -File -Filter 'fynvi.ico' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (!$icon) { throw 'Build Fynvi first to generate fynvi.ico.' }
Copy-Item -LiteralPath $icon.FullName -Destination (Join-Path $stage 'fynvi.ico') -Force
& $compiler 'installer.iss'
if ($LASTEXITCODE -ne 0) { throw "Installer compiler failed: $LASTEXITCODE" }
Get-Item 'outputs\Fynvi-4.5.0-alpha.2-Setup.exe'
