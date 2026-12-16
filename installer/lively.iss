; Inno Setup
; https://jrsoftware.org/isinfo.php

#define MyAppName "Lively Wallpaper Rust"
#ifndef PackageDir
  #error Define PackageDir as an absolute staged package path
#endif
#ifndef PrerequisitesDir
  #error Define PrerequisitesDir with offline x64 prerequisite installers
#endif
#ifndef AppVersion
  #define AppVersion "3.0.0-alpha.1"
#endif
#ifdef UseUpstreamAppId
  #define InstallerAppId "{{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}}"
#else
  #define InstallerAppId "{{A68C1F48-B5AB-4A8E-82B9-4BF076D186F9}}"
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
ArchitecturesInstallIn64BitMode=x64
DisableProgramGroupPage=yes
; Remove the following line to run in administrative install mode (install for all users.)
; lowest - AppData folder, admin - Program Files (x86) 
PrivilegesRequired=lowest
; Ask user which PrivilegesRequired on startup.
PrivilegesRequiredOverridesAllowed=dialog
OutputBaseFilename=lively_installer
SetupIconFile=..\src\installer\Icons\appicon_96.ico
Compression=lzma
;Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
;Installer/Uninstaller will stop if application is running by checking mutex.
AppMutex=LIVELY:DESKTOPWALLPAPERSYSTEM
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
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "LivelyRust"; ValueData: """{app}\Lively.exe"" --data-dir ""{localappdata}\Lively Wallpaper Rust"""; Flags: uninsdeletevalue;

;[UninstallDelete]

[Files]
Source: "{#PackageDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
; Prerequisites are supplied offline by the release builder, never fetched by setup.
Source: "{#PrerequisitesDir}\VC_redist.x64.exe"; DestDir: "{tmp}"; Flags: deleteafterinstall
Source: "{#PrerequisitesDir}\MicrosoftEdgeWebView2RuntimeInstallerX64.exe"; DestDir: "{tmp}"; Flags: deleteafterinstall

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--data-dir ""{localappdata}\Lively Wallpaper Rust"""
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--data-dir ""{localappdata}\Lively Wallpaper Rust"""; Tasks: desktopicon

[Run]
;skipifsilent
Filename: "{tmp}\VC_redist.x64.exe"; Parameters: /install /quiet /norestart; Flags: waituntilterminated; Check: VCRedistNeedsInstall; StatusMsg: Installing Visual C++ Redistributable...
Filename: "{tmp}\MicrosoftEdgeWebView2RuntimeInstallerX64.exe"; Parameters: /silent /install; Flags: waituntilterminated; StatusMsg: Installing WebView2 Runtime...

Filename: "{app}\{#MyAppExeName}"; Parameters: "--data-dir ""{localappdata}\Lively Wallpaper Rust"""; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall; Check: AutoLaunch 

[Code]
var
  isAlreadyInstalled: Boolean;

// Visual C++ redistributive component install.
// ref: https://bell0bytes.eu/inno-setup-vc/
type
  INSTALLSTATE = Longint;

  const
  INSTALLSTATE_INVALIDARG = -2;  { An invalid parameter was passed to the function. }
  INSTALLSTATE_UNKNOWN = -1;     { The product is neither advertised or installed. }
  INSTALLSTATE_ADVERTISED = 1;   { The product is advertised but not installed. }
  INSTALLSTATE_ABSENT = 2;       { The product is installed for a different user. }
  INSTALLSTATE_DEFAULT = 5;      { The product is installed for the current user. }

#IFDEF UNICODE
  #DEFINE AW "W"
#ELSE
  #DEFINE AW "A"
#ENDIF

function MsiQueryProductState(szProduct: string): INSTALLSTATE; 
  external 'MsiQueryProductState{#AW}@msi.dll stdcall';

//ref: https://github.com/DomGries/InnoDependencyInstaller
function VCVersionInstalled(const ProductID: string): Boolean;
begin
  Result := MsiQueryProductState(ProductID) = INSTALLSTATE_DEFAULT;
end;

function VCRedistNeedsInstall: Boolean;
begin
  Result := not IsMsiProductInstalled('{36F68A90-239C-34DF-B58C-64B30153CE35}', PackVersionComponents(14, 30, 30704, 0));
end;


// event fired when the uninstall step is changed: https://stackoverflow.com/revisions/12645836/1
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  // if we reached the post uninstall step (uninstall succeeded), then...
  if CurUninstallStep = usPostUninstall then
  begin
    // query user to confirm deletion; if user chose "Yes", then...
    if SuppressibleMsgBox(ExpandConstant('{cm:DeleteEverythigMsgBox}')+ ' ' + ExpandConstant('{localappdata}\Lively Wallpaper Rust') + ' ?',
      mbConfirmation, MB_YESNO, IDNO) = IDYES
    then
      // deletion confirmed by user.
      begin
        // Delete the directory "C:\Users\<UserName>\AppData\Local\Lively Wallpaper" and everything inside it
        DelTree(ExpandConstant('{localappdata}\Lively Wallpaper Rust'), True, True, True);
      end;
  end;
end;

//Uninstall previous install: https://stackoverflow.com/questions/2000296/inno-setup-how-to-automatically-uninstall-previous-installed-version
//note: Inno does not delete files, it just overwrites & keeps the old ones if they have different name..it can get accumulated when program structure change!
function GetUninstallString(): String;
var
  sUnInstPath: String;
  sUnInstallString: String;
begin
  // Check the 64-bit registry location first
  sUnInstPath := ExpandConstant('Software\Microsoft\Windows\CurrentVersion\Uninstall\{#emit SetupSetting("AppId")}_is1');
  if not RegQueryStringValue(HKLM, sUnInstPath, 'UninstallString', sUnInstallString) then
    RegQueryStringValue(HKCU, sUnInstPath, 'UninstallString', sUnInstallString);

  // If not found, check the 32-bit registry location
  if sUnInstallString = '' then
  begin
    sUnInstPath := ExpandConstant('Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\{#emit SetupSetting("AppId")}_is1');
    if not RegQueryStringValue(HKLM, sUnInstPath, 'UninstallString', sUnInstallString) then
      RegQueryStringValue(HKCU, sUnInstPath, 'UninstallString', sUnInstallString);
  end;

  Result := sUnInstallString;
end;


/////////////////////////////////////////////////////////////////////
function IsUpgrade(): Boolean;
begin
  Result := (GetUninstallString() <> '');
end;


/////////////////////////////////////////////////////////////////////
function UnInstallOldVersion(): Integer;
var
  sUnInstallString: String;
  iResultCode: Integer;
begin
// Return Values:
// 1 - uninstall string is empty
// 2 - error executing the UnInstallString
// 3 - successfully executed the UnInstallString

  // default return value
  Result := 0;
  // get the uninstall string of the old app
  sUnInstallString := GetUninstallString();
  if sUnInstallString <> '' then begin
    sUnInstallString := RemoveQuotes(sUnInstallString);
    if Exec(sUnInstallString, '/VERYSILENT /NORESTART /SUPPRESSMSGBOXES','', SW_HIDE, ewWaitUntilTerminated, iResultCode) then
      begin
        isAlreadyInstalled := True;
        if iResultCode = 0 then Result := 3 else Result := 2;
      end
    else
      begin
      isAlreadyInstalled := True;
      Result := 2;
      end
  end else
    isAlreadyInstalled := False;
    Result := 1;
end;

/////////////////////////////////////////////////////////////////////
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep=ssInstall) then
  begin
    if (IsUpgrade()) then
    begin
      if UnInstallOldVersion() <> 3 then RaiseException('Previous version could not be uninstalled.');
    end;
  end;
end;

function ShouldInstallWallpapers: Boolean;
begin
    Result := not isAlreadyInstalled;
end;

//////////////////////////////////////////////////////////////////////
// Uninstaller promts user whether to close lively if running before proceeding.
function InitializeUninstall(): Boolean;
begin
  Result := not CheckForMutexes('LIVELY:DESKTOPWALLPAPERSYSTEM') and
    (FindWindowByClassName('LivelyRust.Core.MessageWindow') = 0);
  if not Result then
    SuppressibleMsgBox('Application is running. Please close Lively before uninstalling.', mbInformation, MB_OK, IDOK);
end;

function InitializeSetup(): Boolean;
begin
  Result := FindWindowByClassName('LivelyRust.Core.MessageWindow') = 0;
  if not Result then
    SuppressibleMsgBox('Please close Lively Wallpaper Rust before installing.', mbInformation, MB_OK, IDOK);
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
