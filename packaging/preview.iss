; Build with tools/Build-Installer.ps1 after the portable release.
#define PreviewName "BimmerStein Tuning Suite (Rust Preview)"
#define Launcher "BimmerStein-Tuning-Suite.exe"
#define Payload "..\release\portable"

[Setup]
AppId={{0187D88B-F6D0-4C34-AE08-C8B691459996}
AppName={#PreviewName}
AppVersion={#AppVersion}
AppPublisher=CAATZ
VersionInfoVersion={#NumericVersion}
VersionInfoProductTextVersion={#AppVersion}
VersionInfoDescription={#PreviewName} Installer
DefaultDirName={localappdata}\Programs\{#PreviewName}
DefaultGroupName={#PreviewName}
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
DisableWelcomePage=no
OutputDir=..\release
SetupIconFile=..\desktop\src-tauri\icons\app.ico
UninstallDisplayIcon={app}\{#Launcher}
LicenseFile={#Payload}\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
RestartApplications=no

[Messages]
WelcomeLabel2=This will install [name/ver] for your Windows account. The preview has its own shortcuts and settings, separate from the Python edition.%n%nThe desktop requires Microsoft Edge WebView2 Runtime. Setup does not download it.

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#Payload}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{group}\{#PreviewName}"; Filename: "{app}\{#Launcher}"; WorkingDir: "{app}"
Name: "{autodesktop}\{#PreviewName}"; Filename: "{app}\{#Launcher}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#Launcher}"; Description: "Launch {#PreviewName}"; Flags: nowait postinstall skipifsilent

[Code]
// The Python edition and portable copies use the same launcher filename.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if (FileExists(ExpandConstant('{app}\{#Launcher}')) or FileExists(ExpandConstant('{app}\suite.exe'))) and
     not PathSame(ExpandConstant('{app}'), GetPreviousData('PreviewDir', '')) then
    Result := 'This folder already contains another copy of the suite. Choose a separate folder for the Rust Preview.';
end;

procedure RegisterPreviousData(PreviousDataKey: Integer);
begin
  SetPreviousData(PreviousDataKey, 'PreviewDir', ExpandConstant('{app}'));
end;
