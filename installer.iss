; Fynvi 4.5.0 preview. Its own AppId and folder keep the stable installation untouched.
; Runtime files are downloaded from their publishers during setup and never
; bundled/rehosted by Fynvi. Their digests match runtime.ps1.
#define AppVersion "4.5.0-alpha.2"

[Setup]
AppId={{460DE382-5B7D-43F8-B372-390BBF9512A9}
AppName=Fynvi Alpha
AppVersion={#AppVersion}
AppPublisher=Fynvi
AppPublisherURL=https://github.com/Eggbert76/Fynvi-Jellyfin
AppSupportURL=https://github.com/Eggbert76/Fynvi-Jellyfin/issues
AppUpdatesURL=https://github.com/Eggbert76/Fynvi-Jellyfin/releases/latest
DefaultDirName={autopf}\Fynvi Alpha
DefaultGroupName=Fynvi Alpha
UsePreviousGroup=no
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
WizardStyle=modern dynamic slate
DisableWelcomePage=no
DisableDirPage=no
DisableProgramGroupPage=yes
LicenseFile=LICENSE
SetupIconFile=target\installer\fynvi.ico
UninstallDisplayIcon={app}\Fynvi.exe
UninstallDisplayName=Fynvi Alpha
OutputDir=outputs
OutputBaseFilename=Fynvi-{#AppVersion}-Setup
Compression=lzma2/max
SolidCompression=yes
ArchiveExtraction=full
SetupLogging=yes
CloseApplications=yes
RestartApplications=no
; Windows accepts numbers only here, so a preview drops its -beta.N or -rc.N.
VersionInfoVersion={#Copy(AppVersion, 1, Pos("-", AppVersion + "-") - 1)}.0
VersionInfoProductName=Fynvi
VersionInfoDescription=Fynvi Windows Setup

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "target\release\Fynvi.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{tmp}\mpv\libmpv-2.dll"; DestDir: "{app}"; Flags: external ignoreversion; ExternalSize: 123267584
Source: "{tmp}\webview\runtimes\win-x64\native\WebView2Loader.dll"; DestDir: "{app}"; Flags: external ignoreversion; ExternalSize: 165968

[InstallDelete]
; The previous installation is recognised by the unchanged Inno AppId and exact installation path.
Type: files; Name: "{app}\Luma.exe"; Check: IsLegacyUpgrade
Type: files; Name: "{commonprograms}\Luma\Luma.lnk"; Check: IsLegacyUpgrade
Type: files; Name: "{commondesktop}\Luma.lnk"; Check: IsLegacyUpgrade

[Icons]
Name: "{group}\Fynvi Alpha"; Filename: "{app}\Fynvi.exe"; WorkingDir: "{app}"
Name: "{commondesktop}\Fynvi Alpha"; Filename: "{app}\Fynvi.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\Fynvi.exe"; Description: "Launch Fynvi Alpha"; Flags: nowait postinstall skipifsilent runasoriginaluser

[Code]
const
  MPVArchiveHash = '9f7cb0c52e4e1297aa5ab2e33fe59273b81646a8d93b9361042d8d4c875d3af5';
  MPVFileHash = '0cdea144d82472c0fa7b74e6184d30cbea123d2bcad9f4f8dec9bded4fccb62a';
  WebArchiveHash = 'ef128016dd1e51c59178c827ed5b8aa3322c57afa8675d930f8109505542ad74';
  WebFileHash = '462b36fd1be6ca9f7563466a89e57c41ef4a4def3e0a84fa885d203aea4a3aaf';
  WebRuntimeKey = 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

var
  DownloadPage: TDownloadWizardPage;
  InstallPage: TOutputMarqueeProgressWizardPage;

function IsMachineWebViewInstalled: Boolean;
var V: String;
begin
  Result := (RegQueryStringValue(HKLM32, WebRuntimeKey, 'pv', V) or
    RegQueryStringValue(HKLM64, WebRuntimeKey, 'pv', V)) and
    (V <> '') and (V <> '0.0.0.0');
end;

function Verified(const Filename, Digest: String): Boolean;
begin
  Result := FileExists(Filename) and (CompareText(GetSHA256OfFile(Filename), Digest) = 0);
end;

procedure DownloadWithEnvironmentProxy(const URL, BaseName, Digest: String);
var Params, TmpDir: String; ResultCode: Integer;
begin
  TmpDir := ExpandConstant('{tmp}');
  if (Digest <> '') and Verified(TmpDir + '\' + BaseName, Digest) then Exit;
  { WinHTTP uses Windows proxy settings. Some enterprise environments instead
    supply HTTPS_PROXY. Honor that explicit proxy via Windows PowerShell. }
  Params := '-NoProfile -NonInteractive -Command "$ErrorActionPreference=''Stop''; $ProgressPreference=''SilentlyContinue''; ' +
    '$env:PSModulePath=(Join-Path $PSHOME ''Modules''); [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; ' +
    '$proxy=[Uri]$env:HTTPS_PROXY; if ($proxy.Scheme -notin @(''http'',''https'')) { exit 1 }; ' +
    'Invoke-WebRequest -UseBasicParsing -Proxy $proxy -Uri ''' + URL + ''' -OutFile ''' + BaseName + ''' -TimeoutSec 180"';
  if not Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'), Params, TmpDir, SW_HIDE, ewWaitUntilTerminated, ResultCode) then
    RaiseException('Proxy download could not start.');
  if (ResultCode <> 0) or (not FileExists(TmpDir + '\' + BaseName)) then
    RaiseException('Proxy download failed: ' + BaseName);
  if (Digest <> '') and (not Verified(TmpDir + '\' + BaseName, Digest)) then
    RaiseException('Downloaded archive checksum mismatch: ' + BaseName);
end;

function IsLegacyUpgrade: Boolean;
var PreviousName, PreviousPath: String;
begin
  Result := RegQueryStringValue(HKLM64, 'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{460DE382-5B7D-43F8-B372-390BBF9512A9}_is1', 'DisplayName', PreviousName) and
    (CompareText(PreviousName, 'Luma') = 0) and
    RegQueryStringValue(HKLM64, 'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{460DE382-5B7D-43F8-B372-390BBF9512A9}_is1', 'Inno Setup: App Path', PreviousPath) and
    (CompareText(RemoveBackslashUnlessRoot(PreviousPath), RemoveBackslashUnlessRoot(ExpandConstant('{app}'))) = 0);
end;

{ Order versions as the app does: beta, then rc, then the full release. }
function VersionRank(const Value: String): Int64;
var Dash, Stage: Integer; Pre: String;
begin
  Dash := Pos('-', Value);
  Stage := 65535;
  if Dash > 0 then begin
    Pre := Copy(Value, Dash + 1, Length(Value));
    Stage := StrToIntDef(Copy(Pre, Pos('.', Pre) + 1, Length(Pre)), 0);
    if Pos('rc', Pre) = 1 then Stage := Stage + 40000
    else if Pos('beta', Pre) = 1 then Stage := Stage + 20000;
  end else
    Dash := Length(Value) + 1;
  if not StrToVersion(Copy(Value, 1, Dash - 1) + '.' + IntToStr(Stage), Result) then
    Result := 0;
end;

{ Reinstalling the same version stays allowed, as it is how Fynvi is repaired.
  Silent setup answers No. }
function DowngradeAccepted: Boolean;
var Installed: String;
begin
  Result := True;
  if RegQueryStringValue(HKLM64, 'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{460DE382-5B7D-43F8-B372-390BBF9512A9}_is1', 'DisplayVersion', Installed) and
    (ComparePackedVersion(VersionRank(Installed), VersionRank('{#AppVersion}')) > 0) then begin
    Log('Newer version installed: ' + Installed);
    Result := SuppressibleMsgBox('Fynvi ' + Installed + ' is installed, which is newer than this setup ({#AppVersion}).' + #13#10 + #13#10 + 'Replace it with the older version?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES;
  end;
end;

function InitializeSetup: Boolean;
begin
  Result := DowngradeAccepted;
  if not Result then Exit;
  { A machine-wide installer cannot safely remove an old per-user MSI in every
    elevation context. Avoid silently leaving two registered installations. }
  if FileExists(ExpandConstant('{localappdata}\Programs\Luma\Luma.exe')) then begin
    Log('Previous per-user Luma installation detected.');
    SuppressibleMsgBox('An earlier AppData edition of Luma is installed. Uninstall it in Windows Settings > Apps first, then run this installer again. Your Jellyfin session and preferences are kept.', mbInformation, MB_OK, IDOK);
    Result := False;
  end;
end;

procedure InitializeWizard;
begin
  DownloadPage := CreateDownloadPage('Downloading playback components',
    'Fynvi is retrieving and checking its required runtimes. Internet access is required.', nil);
  DownloadPage.ShowBaseNameInsteadOfUrl := True;
  InstallPage := CreateOutputMarqueeProgressPage('Preparing Fynvi', 'Verifying and preparing the playback engine.');
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo,
  MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
begin
  Result := MemoDirInfo + NewLine + NewLine + MemoTasksInfo + NewLine + NewLine +
    'Setup will download the verified playback engine and WebView2 components if required.' + NewLine +
    'Your personal Fynvi settings will be preserved.';
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  TmpDir, MPVFile, WebFile, PowerShell, Params: String;
  NeedWebRuntime, UseProxyFallback: Boolean;
  ResultCode: Integer;
begin
  Result := '';
  TmpDir := ExpandConstant('{tmp}');
  MPVFile := TmpDir + '\mpv\libmpv-2.dll';
  WebFile := TmpDir + '\webview\runtimes\win-x64\native\WebView2Loader.dll';
  NeedWebRuntime := not IsMachineWebViewInstalled;
  UseProxyFallback := False;
  try
    DownloadPage.Clear;
    DownloadPage.Add('https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-dev-x86_64-20261210-git-afd386480c.7z', 'Fynvi-playback.7z', MPVArchiveHash);
    DownloadPage.Add('https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.2903.40/microsoft.web.webview2.1.0.2903.40.nupkg', 'Fynvi-webview.zip', WebArchiveHash);
    if NeedWebRuntime then
      DownloadPage.Add('https://go.microsoft.com/fwlink/p/?LinkId=2124703', 'WebView2Setup.exe', '');
    DownloadPage.Show;
    try
      try
        DownloadPage.Download;
      except
        if DownloadPage.AbortedByUser or (GetEnv('HTTPS_PROXY') = '') then RaiseException(GetExceptionMessage);
        Log('System proxy download failed; trying the configured HTTPS_PROXY.');
        UseProxyFallback := True;
      end;
    finally
      DownloadPage.Hide;
    end;
    InstallPage.Show;
    try
      if UseProxyFallback then begin
        InstallPage.SetText('Downloading libmpv', 'Using the configured HTTPS proxy.');
        DownloadWithEnvironmentProxy('https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-dev-x86_64-20261210-git-afd386480c.7z', 'Fynvi-playback.7z', MPVArchiveHash);
        InstallPage.SetText('Downloading WebView2 loader', 'Using the configured HTTPS proxy.');
        DownloadWithEnvironmentProxy('https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.2903.40/microsoft.web.webview2.1.0.2903.40.nupkg', 'Fynvi-webview.zip', WebArchiveHash);
        if NeedWebRuntime then DownloadWithEnvironmentProxy('https://go.microsoft.com/fwlink/p/?LinkId=2124703', 'WebView2Setup.exe', '');
      end;
      if not Verified(TmpDir + '\Fynvi-playback.7z', MPVArchiveHash) then RaiseException('Playback archive checksum mismatch.');
      if not Verified(TmpDir + '\Fynvi-webview.zip', WebArchiveHash) then RaiseException('WebView2 archive checksum mismatch.');
      InstallPage.SetText('Extracting and checking libmpv', 'Preparing native video playback.');
      ForceDirectories(TmpDir + '\mpv');
      ExtractArchive(TmpDir + '\Fynvi-playback.7z', TmpDir + '\mpv', '', True, nil);
      if not Verified(MPVFile, MPVFileHash) then RaiseException('Playback component checksum mismatch.');
      InstallPage.SetText('Extracting and checking WebView2', 'Preparing embedded web views.');
      ForceDirectories(TmpDir + '\webview');
      ExtractArchive(TmpDir + '\Fynvi-webview.zip', TmpDir + '\webview', '', True, nil);
      if not Verified(WebFile, WebFileHash) then RaiseException('WebView2 loader checksum mismatch.');
      if NeedWebRuntime then begin
        InstallPage.SetText('Installing Microsoft WebView2 Runtime', 'This may take a few minutes.');
        { The bootstrapper URL is Evergreen. Verify the publisher before execution.
          The working directory is Setup's private temporary directory. }
        PowerShell := ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe');
        Params := '-NoProfile -NonInteractive -Command "$s=Get-AuthenticodeSignature -LiteralPath (Join-Path (Get-Location) ''WebView2Setup.exe''); if ($s.Status -ne ''Valid'' -or $s.SignerCertificate.Subject -notmatch ''CN=Microsoft Corporation(?:,|$)'') { exit 1 }; exit 0"';
        if not Exec(PowerShell, Params, TmpDir, SW_HIDE, ewWaitUntilTerminated, ResultCode) then
          RaiseException('Microsoft signature verification could not start.');
        if ResultCode <> 0 then RaiseException('Invalid Microsoft WebView2 installer signature.');
        if not Exec(TmpDir + '\WebView2Setup.exe', '/silent /install', TmpDir, SW_HIDE, ewWaitUntilTerminated, ResultCode) then
          RaiseException('Microsoft WebView2 setup could not start.');
        if ResultCode = 3010 then begin
          NeedsRestart := True;
          RaiseException('Restart Windows before continuing with Fynvi setup.');
        end;
        if (ResultCode <> 0) or (not IsMachineWebViewInstalled) then
          RaiseException('Microsoft WebView2 setup did not complete. Code: ' + IntToStr(ResultCode));
      end;
    finally
      InstallPage.Hide;
    end;
  except
    Result := 'Fynvi could not prepare the playback dependencies. Check your internet connection and retry setup.' + #13#10 + GetExceptionMessage;
    Log(Result);
  end;
end;
