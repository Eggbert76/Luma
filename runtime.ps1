# Development/test runtime provisioning. The production installer handles these downloads.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# Do not inherit PowerShell 7 module directories into Windows PowerShell 5.1.
$env:PSModulePath = (Join-Path $PSHOME 'Modules') + ';' + (Join-Path $env:ProgramFiles 'WindowsPowerShell\Modules')
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$profile = Join-Path $env:LOCALAPPDATA 'Fynvi Alpha'
$legacy = Join-Path $env:LOCALAPPDATA 'Luma'
if (!(Test-Path -LiteralPath $profile) -and (Test-Path -LiteralPath $legacy)) { $profile = $legacy }
$root = Join-Path $profile 'Runtime'
$mpv = Join-Path $root 'mpv-afd386480c'
$web = Join-Path $root 'webview2-1.0.2903.40'
$mpvHash = '0CDEA144D82472C0FA7B74E6184D30CBEA123D2BCAD9F4F8DEC9BDED4FCCB62A'
$webHash = '462B36FD1BE6CA9F7563466A89E57C41EF4A4DEF3E0A84FA885D203AEA4A3AAF'
function Test-RuntimeFile($path, $hash) {
    (Test-Path -LiteralPath $path -PathType Leaf) -and ((Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash -eq $hash)
}
function Get-RuntimeDownload($uri, $outFile, $timeout) {
    $parameters = @{ UseBasicParsing = $true; Uri = $uri; OutFile = $outFile; TimeoutSec = $timeout }
    # Windows PowerShell 5.1 does not automatically use HTTPS_PROXY.
    if ($env:HTTPS_PROXY) {
        $proxy = [Uri]$env:HTTPS_PROXY
        if ($proxy.Scheme -in @('http','https')) { $parameters.Proxy = $proxy }
    }
    Invoke-WebRequest @parameters
}
New-Item -ItemType Directory -Force -Path $root | Out-Null
$stage = Join-Path $root ([Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null
$errors = @()
try {
    if (!(Test-RuntimeFile (Join-Path $mpv 'libmpv-2.dll') $mpvHash)) {
        try {
            $archive = Join-Path $stage 'mpv.7z'
            Get-RuntimeDownload 'https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-dev-x86_64-20261210-git-afd386480c.7z' $archive 180
            if ((Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash -ne '9f7cb0c52e4e1297aa5ab2e33fe59273b81646a8d93b9361042d8d4c875d3af5') { throw 'Unexpected mpv archive checksum' }
            $extract = Join-Path $stage 'mpv'
            New-Item -ItemType Directory -Path $extract | Out-Null
            & "$env:SystemRoot\System32\tar.exe" -xf $archive -C $extract
            if ($LASTEXITCODE -ne 0) { throw 'Windows archive extraction failed' }
            $dll = @(Get-ChildItem -LiteralPath $extract -Recurse -File -Filter libmpv-2.dll)
            if ($dll.Count -ne 1) { throw 'Unexpected mpv package contents' }
            if (!(Test-RuntimeFile $dll[0].FullName $mpvHash)) { throw 'Unexpected extracted mpv checksum' }
            New-Item -ItemType Directory -Force -Path $mpv | Out-Null
            Copy-Item -LiteralPath $dll[0].FullName -Destination (Join-Path $mpv 'libmpv-2.dll.new') -Force
            Move-Item -LiteralPath (Join-Path $mpv 'libmpv-2.dll.new') -Destination (Join-Path $mpv 'libmpv-2.dll') -Force
        } catch { $errors += "Playback: $($_.Exception.Message)" }
    }
    if (!(Test-RuntimeFile (Join-Path $web 'WebView2Loader.dll') $webHash)) {
        try {
            $archive = Join-Path $stage 'webview.zip'
            Get-RuntimeDownload 'https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.2903.40/microsoft.web.webview2.1.0.2903.40.nupkg' $archive 180
            Expand-Archive -LiteralPath $archive -DestinationPath (Join-Path $stage 'webview')
            $dll = Join-Path $stage 'webview\runtimes\win-x64\native\WebView2Loader.dll'
            if (!(Test-RuntimeFile $dll $webHash)) { throw 'Unexpected Microsoft x64 loader checksum' }
            $sig = Get-AuthenticodeSignature -LiteralPath $dll
            if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'CN=Microsoft Corporation(?:,|$)') { throw 'Invalid Microsoft loader signature' }
            New-Item -ItemType Directory -Force -Path $web | Out-Null
            Copy-Item -LiteralPath $dll -Destination (Join-Path $web 'WebView2Loader.dll.new') -Force
            Move-Item -LiteralPath (Join-Path $web 'WebView2Loader.dll.new') -Destination (Join-Path $web 'WebView2Loader.dll') -Force
        } catch { $errors += "WebView2 loader: $($_.Exception.Message)" }
    }
    $runtime = @(Get-ChildItem -Path "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe","$env:LOCALAPPDATA\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe" -ErrorAction SilentlyContinue)
    if (!$runtime.Count) {
        try {
            $installer = Join-Path $stage 'WebView2Setup.exe'
            Get-RuntimeDownload 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' $installer 120
            $sig = Get-AuthenticodeSignature -LiteralPath $installer
            if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'CN=Microsoft Corporation(?:,|$)') { throw 'Invalid Microsoft installer signature' }
            $p = Start-Process -FilePath $installer -ArgumentList '/silent','/install' -Wait -PassThru -WindowStyle Hidden
            if ($p.ExitCode -ne 0) { throw "WebView2 installer returned $($p.ExitCode)" }
        } catch { $errors += "WebView2 runtime: $($_.Exception.Message)" }
    }
} finally {
    if ((Split-Path -Parent (Resolve-Path -LiteralPath $stage).Path) -eq (Resolve-Path -LiteralPath $root).Path) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
if ($errors.Count) { throw ($errors -join '; ') }
