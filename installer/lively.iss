; Inno Setup
; https://jrsoftware.org/isinfo.php

; Choose the product identity; there is no default, so neither happens by accident.
;   /DRelease     upstream's identity: AppId, folders, Run value and data. Setup REPLACES an
;                 installed upstream Lively and keeps its library. The package must be built
;                 with `scripts/package.ps1 -Identity Upstream`: it carries Lively.identity,
;                 which makes the app itself use upstream's data folder and Run value.
;   /DSideBySide  a development build installed next to upstream under its own names. The
;                 app has its own default identity ("Lively Wallpaper Rust": its own data
;                 folder, temp cache and Run value LivelyRust), so it gets no arguments and
;                 behaves as a normal install: tray icon, first run, startup registration.
;                 Its package must NOT carry Lively.identity.
#if Defined(Release) == Defined(SideBySide)
  #error Define exactly one of Release or SideBySide
#endif
#ifndef PackageDir
  #error Define PackageDir as an absolute staged package path
#endif
#ifdef Release
  #if !FileExists(PackageDir + "\Lively.identity")
    #error A Release package needs Lively.identity: build it with package.ps1 -Identity Upstream
  #endif
#else
  #if FileExists(PackageDir + "\Lively.identity")
    #error A SideBySide package must not carry Lively.identity
  #endif
#endif
#ifndef AppVersion
  #define AppVersion "3.0.0-alpha.1"
#endif
#ifdef Release
  #define MyAppName "Lively Wallpaper"
  #define InstallerAppId "{{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}}"
  #define RunValue "Lively"
#else
  #define MyAppName "Lively Wallpaper Rust"
  #define InstallerAppId "{{A68C1F48-B5AB-4A8E-82B9-4BF076D186F9}}"
  #define RunValue "LivelyRust"
#endif
#define MyAppVersion AppVersion
#define MyAppPublisher "rocksdanister"
#define MyAppURL "https://github.com/rocksdanister/lively"
#define MyAppExeName "Lively.exe"

[CustomMessages]
english.DeleteEverythigMsgBox=Do you want to delete data folder?
russian.DeleteEverythigMsgBox=Вы хотите удалить папку данных?
spanish.DeleteEverythigMsgBox=¿Desea eliminar la carpeta de datos?
chinese.DeleteEverythigMsgBox=您要删除数据文件夹吗？
korean.DeleteEverythigMsgBox=데이터 폴더를 삭제하시겠습니까?

[Setup]
; NOTE: The value of AppId uniquely identifies this application. Do not use the same AppId value in installers for other applications.
; (To generate a new GUID, click Tools | Generate GUID inside the IDE.)
AppId={#InstallerAppId}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
;AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
DefaultDirName={autopf}\{#MyAppName}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
; Remove the following line to run in administrative install mode (install for all users.)
; lowest - AppData folder, admin - Program Files (x86) 
PrivilegesRequired=lowest
; Ask user which PrivilegesRequired on startup.
PrivilegesRequiredOverridesAllowed=dialog
OutputBaseFilename=lively_installer
SetupIconFile=..\src\installer\Icons\appicon_96.ico
Compression=lzma2/ultra64
LZMADictionarySize=65536
LZMANumFastBytes=273
LZMAUseSeparateProcess=yes
; One solid stream preserves matches across the native libraries.
LZMANumBlockThreads=1
SolidCompression=yes
WizardStyle=modern
;Upstream holds this mutex; a release upgrades it, so it must be closed. The Rust app has
;no mutex and is detected by AppIsRunning below.
#ifdef Release
AppMutex=LIVELY:DESKTOPWALLPAPERSYSTEM
#endif
;https://jrsoftware.org/ishelp/index.php?topic=winvernotes
;Win10 1903 or above
MinVersion=10.0.18362
WizardSmallImageFile=..\src\installer\Theme\wizard_small.bmp
WizardImageFile=..\src\installer\Theme\wizard_large.bmp
;Default is hide the welcome page, ms guidelines
DisableWelcomePage=no
UninstallDisplayIcon={app}\{#MyAppExeName}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"; LicenseFile: "..\src\installer\License\License.txt";
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl";
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl";
Name: "japanese"; MessagesFile: "compiler:Languages\Japanese.isl";
Name: "bulgarian"; MessagesFile: "compiler:Languages\Bulgarian.isl";
Name: "catalan"; MessagesFile: "compiler:Languages\Catalan.isl";
Name: "czech"; MessagesFile: "compiler:Languages\Czech.isl";
Name: "dutch"; MessagesFile: "compiler:Languages\Dutch.isl";
Name: "finnish"; MessagesFile: "compiler:Languages\Finnish.isl";
Name: "french"; MessagesFile: "compiler:Languages\French.isl";
Name: "german"; MessagesFile: "compiler:Languages\German.isl";
Name: "hebrew"; MessagesFile: "compiler:Languages\Hebrew.isl";
Name: "hungarian"; MessagesFile: "compiler:Languages\Hungarian.isl";
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl";
Name: "norwegian"; MessagesFile: "compiler:Languages\Norwegian.isl";
Name: "polish"; MessagesFile: "compiler:Languages\Polish.isl";
Name: "ukrainian"; MessagesFile: "compiler:Languages\Ukrainian.isl";
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl";
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl";
Name: "portuguese"; MessagesFile: "compiler:Languages\Portuguese.isl";
Name: "chinese"; MessagesFile: "..\src\installer\Languages\ChineseSimplified.isl";
Name: "traditionalchinese"; MessagesFile: "..\src\installer\Languages\ChineseTraditional.isl";
Name: "arabic"; MessagesFile: "..\src\installer\Languages\Arabic.isl";
Name: "vietnamese"; MessagesFile: "..\src\installer\Languages\Vietnamese.isl";
Name: "greek"; MessagesFile: "..\src\installer\Languages\Greek.isl";
Name: "indonesian"; MessagesFile: "..\src\installer\Languages\Indonesian.isl";
Name: "korean"; MessagesFile: "..\src\installer\Languages\Korean.isl";
Name: "swedish"; MessagesFile: "..\src\installer\Languages\Swedish.isl";
Name: "serbiancyrillic"; MessagesFile: "..\src\installer\Languages\SerbianCyrillic.isl";
Name: "serbianlatin"; MessagesFile: "..\src\installer\Languages\SerbianLatin.isl";

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}";

[Registry]
;current user only
;The value name is the one the app writes itself (Identity::run_value), so a startup toggle
;in the app replaces this entry instead of adding a second one.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#RunValue}"; ValueData: """{app}\Lively.exe"""; Flags: uninsdeletevalue;

;[UninstallDelete]

[InstallDelete]
; The languages were files here before they became part of Lively.UI.exe.
Type: filesandordirs; Name: "{app}\resources"

[Files]
Source: "{#PackageDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall; Check: AutoLaunch

[Code]
// Microsoft's Evergreen detection: pv must be a nonzero version, per user or machine.
// https://learn.microsoft.com/microsoft-edge/webview2/concepts/distribution
function WebView2VersionPresent(Root: Integer): Boolean;
var
  Version: String;
begin
  Result := RegQueryStringValue(Root,
    'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
    'pv', Version) and (Trim(Version) <> '') and (Trim(Version) <> '0.0.0.0');
end;

function WebView2NeedsInstall(): Boolean;
begin
  Result := not (WebView2VersionPresent(HKLM32) or WebView2VersionPresent(HKCU32) or
    WebView2VersionPresent(HKLM64) or WebView2VersionPresent(HKCU64));
end;

// Microsoft's small Evergreen bootstrapper is fetched only where WebView2 is missing. It needs
// the internet itself, so carrying it along would not help a PC without a connection.
// Run before uninstalling an older app so a failed prerequisite leaves it usable.
function EnsureWebView2(): String;
var
  ResultCode: Integer;
begin
  Result := '';
  if not WebView2NeedsInstall() then
    Exit;
  try
    WizardForm.StatusLabel.Caption := 'Downloading and installing WebView2 Runtime...';
    DownloadTemporaryFile('https://go.microsoft.com/fwlink/p/?LinkId=2124703',
      'MicrosoftEdgeWebview2Setup.exe', '', nil);
    if not Exec(ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe'), '/silent /install',
      '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
      Result := 'Could not start the WebView2 installer.'
    else if WebView2NeedsInstall() then
      Result := 'WebView2 installation did not complete (exit code ' + IntToStr(ResultCode) +
        '). Connect to the internet or install the Evergreen WebView2 Runtime, then retry.';
  except
    Result := 'Could not install WebView2: ' + GetExceptionMessage +
      ' Connect to the internet or install the Evergreen WebView2 Runtime, then retry.';
  end;
end;

// event fired when the uninstall step is changed: https://stackoverflow.com/revisions/12645836/1
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  // if we reached the post uninstall step (uninstall succeeded), then...
  if CurUninstallStep = usPostUninstall then
  begin
    // query user to confirm deletion; if user chose "Yes", then...
    // Enter must not delete the user's wallpapers, so No is the default button.
    if SuppressibleMsgBox(ExpandConstant('{cm:DeleteEverythigMsgBox}')+ ' ' + ExpandConstant('{localappdata}\{#MyAppName}') + ' ?',
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES
    then
      // deletion confirmed by user.
      begin
        // Delete the data directory and everything inside it
        DelTree(ExpandConstant('{localappdata}\{#MyAppName}'), True, True, True);
      end;
  end;
end;

// Running-app detection. The Rust app has no mutex: it owns a window of this class and
// serves a named pipe with this prefix, ending in the logon session number.
const
  CoreWindowClass = 'LivelyRust.Core.MessageWindow';
  CorePipePrefix = 'Grpc_LIVELY-RS:';

function GetCurrentProcessId(): DWORD;
  external 'GetCurrentProcessId@kernel32.dll stdcall';
function ProcessIdToSessionId(ProcessId: DWORD; var SessionId: DWORD): Integer;
  external 'ProcessIdToSessionId@kernel32.dll stdcall';

function CorePipeExists(): Boolean;
var
  Pattern: String;
  Session: DWORD;
  Found: TFindRec;
begin
  Pattern := '\\.\pipe\' + CorePipePrefix + '*';
  // A per-user install is only in use by this session; an all-users install by any.
  if (not IsAdminInstallMode) and (ProcessIdToSessionId(GetCurrentProcessId(), Session) <> 0) then
    Pattern := Pattern + ':' + IntToStr(Session);
  Result := FindFirst(Pattern, Found);
  if Result then
    FindClose(Found);
end;

function AppIsRunning(): Boolean;
begin
  Result := (FindWindowByClassName(CoreWindowClass) <> 0) or CorePipeExists();
#ifdef Release
  Result := Result or CheckForMutexes('LIVELY:DESKTOPWALLPAPERSYSTEM');
#endif
end;

// A silent update is started by the app as it quits, so wait up to 30 seconds for that.
function WaitUntilClosed(Tries: Integer): Boolean;
begin
  while AppIsRunning() and (Tries > 0) do
  begin
    Sleep(500);
    Tries := Tries - 1;
  end;
  Result := not AppIsRunning();
end;

function InitializeSetup(): Boolean;
begin
  if WizardSilent() then
    Result := WaitUntilClosed(60)
  else
  begin
    while AppIsRunning() do
      if SuppressibleMsgBox(ExpandConstant('Please close {#MyAppName} before installing.'),
        mbError, MB_RETRYCANCEL, IDCANCEL) <> IDRETRY then
        Break;
    Result := not AppIsRunning();
  end;
end;

// Ends the installed core only; a Lively.exe from another folder is left alone.
procedure CloseInstalledApp();
var
  Locator, Service, Processes: Variant;
  Path: String;
  I: Integer;
begin
  Path := ExpandConstant('{app}\{#MyAppExeName}');
  StringChangeEx(Path, '\', '\\', True);
  StringChangeEx(Path, '''', '\''', True);
  Locator := CreateOleObject('WbemScripting.SWbemLocator');
  Service := Locator.ConnectServer('.', 'root\cimv2');
  Processes := Service.ExecQuery('SELECT * FROM Win32_Process WHERE ExecutablePath = ''' + Path + '''');
  for I := 0 to Processes.Count - 1 do
    Processes.ItemIndex(I).Terminate();
end;

// The players end by themselves, up to a few seconds after the app. Until then Windows does not
// delete their files. EndThem also ends what does not stop.
function InstalledProgramsRun(EndThem: Boolean): Boolean;
var
  Locator, Service, Processes, Found: Variant;
  Folder, Path: String;
  I: Integer;
begin
  Result := False;
  Folder := AddBackslash(ExpandConstant('{app}'));
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\cimv2');
    // This uninstaller has another name.
    Processes := Service.ExecQuery('SELECT * FROM Win32_Process WHERE Name LIKE ''Lively%''');
    for I := 0 to Processes.Count - 1 do
    begin
      Found := Processes.ItemIndex(I).ExecutablePath;
      // Empty for the programs of other users.
      if VarIsNull(Found) then
        Continue;
      Path := Found;
      if CompareText(Copy(Path, 1, Length(Folder)), Folder) = 0 then
      begin
        Result := True;
        if EndThem then
          Processes.ItemIndex(I).Terminate();
      end;
    end;
  except
    Log('Could not list the running programs: ' + GetExceptionMessage);
  end;
end;

procedure WaitForInstalledPrograms();
var
  Tries: Integer;
begin
  Tries := 20;
  while InstalledProgramsRun(Tries = 1) and (Tries > 0) do
  begin
    Sleep(500);
    Tries := Tries - 1;
  end;
end;

// Upstream offers to close a running app and then ends its process.
function InitializeUninstall(): Boolean;
begin
  if AppIsRunning() then
    if SuppressibleMsgBox('Application is running, do you want to close it?',
      mbConfirmation, MB_OKCANCEL, IDOK) = IDOK then
    begin
      try
        CloseInstalledApp();
      except
        Log('Could not end the running application: ' + GetExceptionMessage);
      end;
    end;
  Result := WaitUntilClosed(20);
  if Result then
    WaitForInstalledPrograms()
  else
    SuppressibleMsgBox(ExpandConstant('Please close {#MyAppName} before uninstalling.'),
      mbError, MB_OK, IDOK);
end;

// Uninstall a previous install first, so that files a new layout dropped do not pile up.
// Its uninstaller keeps the data folder when message boxes are suppressed.
function GetUninstallString(): String;
var
  Key: String;
begin
  Result := '';
  Key := ExpandConstant('Software\Microsoft\Windows\CurrentVersion\Uninstall\{#emit SetupSetting("AppId")}_is1');
  if RegQueryStringValue(HKLM64, Key, 'UninstallString', Result) and (Result <> '') then
    Exit;
  if RegQueryStringValue(HKCU64, Key, 'UninstallString', Result) and (Result <> '') then
    Exit;
  if RegQueryStringValue(HKLM32, Key, 'UninstallString', Result) and (Result <> '') then
    Exit;
  RegQueryStringValue(HKCU32, Key, 'UninstallString', Result);
end;

// A non-empty result aborts setup before any file is written.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Command: String;
  ResultCode: Integer;
begin
  Result := EnsureWebView2();
  if Result <> '' then
    Exit;
  Command := RemoveQuotes(GetUninstallString());
  if Command <> '' then
    if not (Exec(Command, '/VERYSILENT /NORESTART /SUPPRESSMSGBOXES', '', SW_HIDE,
      ewWaitUntilTerminated, ResultCode) and (ResultCode = 0)) then
      Result := 'The previous version could not be uninstalled.';
end;

function CmdLineParamNotExists(const Value: string): Boolean;
var
  I: Integer;  
begin
  Result := True;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), Value) = 0 then
    begin
      Result := False;
      Exit;
    end;
end;

function AutoLaunch(): Boolean;
begin
 Result := CmdLineParamNotExists('/NOAUTOLAUNCH');
end;
