; Build with tools/Build-Installer.ps1 after the portable release.
#ifdef LegacyBuild
  #ifdef Win32Build
    #define PreviewName "BimmerStein Win7 x86"
    #define PreviousName "BimmerStein Tuning Suite (Win7 x86 Experimental)"
    #define PreviewId "E9CAF4C4-C17C-4F14-8809-51BF002E17B0"
  #else
    #define PreviewName "BimmerStein Win7 x64"
    #define PreviousName "BimmerStein Tuning Suite (Win7 x64 Experimental)"
    #define PreviewId "7C1628A4-63C1-498F-97D9-DA35E1921E94"
  #endif
#else
  #ifdef Win32Build
    #define PreviewName "BimmerStein Tuning Suite (Rust Preview x86)"
    #define PreviewId "29EE89B4-7570-4303-B7C2-7BEC14E20646"
  #else
    #define PreviewName "BimmerStein Tuning Suite (Rust Preview)"
    #define PreviewId "0187D88B-F6D0-4C34-AE08-C8B691459996"
  #endif
#endif
#define Launcher "BimmerStein-Tuning-Suite.exe"

[Setup]
AppId={{{#PreviewId}}
AppName={#PreviewName}
AppVersion={#AppVersion}
AppPublisher=CAATZ
VersionInfoVersion={#NumericVersion}
VersionInfoProductTextVersion={#AppVersion}
VersionInfoDescription={#PreviewName} Installer
DefaultDirName={localappdata}\Programs\{#PreviewName}
DefaultGroupName={#PreviewName}
PrivilegesRequired=lowest
#ifdef LegacyBuild
MinVersion=6.1sp1
UsePreviousAppDir=yes
DisableDirPage=auto
AlwaysShowDirOnReadyPage=yes
LicenseFile={#RuntimeTerms}
#else
MinVersion=10.0
LicenseFile={#Payload}\LICENSE
#endif
#ifdef Win32Build
ArchitecturesAllowed=x86compatible
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
DisableProgramGroupPage=yes
DisableWelcomePage=no
OutputDir=..\release
SetupIconFile=..\desktop\src-tauri\icons\app.ico
UninstallDisplayIcon={app}\{#Launcher}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
RestartApplications=no
CloseApplications=no
AppMutex=Local\BimmerSteinSuiteRunning-{#PreviewId}
SetupMutex=Local\BimmerSteinSuiteSetup-{#PreviewId}

[Messages]
#ifdef LegacyBuild
WelcomeLabel2=This experimental build is for Windows 7 SP1 with the Universal C Runtime.%n%nSetup includes WebView2 109 for this application only. You can install offline. WebView2 109 no longer receives security updates.
#else
WelcomeLabel2=This will install [name/ver] for your Windows account. The preview has its own shortcuts and settings, separate from the Python edition.%n%nThe desktop requires Microsoft Edge WebView2 Runtime. Setup does not download it.
#endif

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#Payload}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

#ifdef LegacyBuild
[InstallDelete]
Type: files; Name: "{group}\{#PreviousName}.lnk"; Check: SameInstallation
Type: files; Name: "{autodesktop}\{#PreviousName}.lnk"; Check: SameInstallation; Tasks: desktopicon
#endif

[Icons]
Name: "{group}\{#PreviewName}"; Filename: "{app}\{#Launcher}"; WorkingDir: "{app}"
Name: "{autodesktop}\{#PreviewName}"; Filename: "{app}\{#Launcher}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#Launcher}"; Description: "Launch {#PreviewName}"; Flags: nowait postinstall skipifsilent

[Code]
var
  InstallGuard: THandle;

function CreateMutexW(Attributes: Integer; InitialOwner: Boolean; Name: string): THandle;
  external 'CreateMutexW@kernel32.dll stdcall';
function CloseHandle(Handle: THandle): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';

#ifdef LegacyBuild
function SameInstallation: Boolean;
begin
  Result := PathSame(ExpandConstant('{app}'), GetPreviousData('PreviewDir', ''));
end;
#endif

// The Python edition and portable copies use the same launcher filename.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if InstallGuard = 0 then
    InstallGuard := CreateMutexW(0, False, 'Local\BimmerSteinSuiteInstalling-{#PreviewId}');
  if (InstallGuard = 0) or CheckForMutexes('Local\BimmerSteinSuiteRunning-{#PreviewId}') then
  begin
    Result := 'Close this edition of BimmerStein Tuning Suite before installing.';
    Exit;
  end;
  if (FileExists(ExpandConstant('{app}\{#Launcher}')) or FileExists(ExpandConstant('{app}\suite.exe'))) and
     not PathSame(ExpandConstant('{app}'), GetPreviousData('PreviewDir', '')) then
    Result := 'This folder already contains another copy of the suite. Choose a separate folder for the Rust Preview.';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and (InstallGuard <> 0) then
  begin
    CloseHandle(InstallGuard);
    InstallGuard := 0;
  end;
end;

procedure RegisterPreviousData(PreviousDataKey: Integer);
begin
  SetPreviousData(PreviousDataKey, 'PreviewDir', ExpandConstant('{app}'));
end;
