; Deep Field for Windows: the installer (Inno Setup 7).
;
; Built by crates\windows\scripts\package.ps1, which stages the files in crates\windows\dist\stage and passes
; the version and architecture (x64 or arm64, x64 when left out):
; iscc /DVersion=0.4.11 /DArch=x64 /DStage=...\stage /DOutput=...\dist DeepField.iss
;
; A per-user install (no administrator prompt) into %LOCALAPPDATA%\Programs\Deep Field, with
; the three programs side by side as they expect, the DXC compiler DLLs, WinSparkle and the Earth
; maps. WinSparkle runs this same setup silently to update, so an upgrade keeps the choices made
; at the first install, and only a first install turns on start at login and the PATH entry.

#ifndef Version
  #error Pass the version: /DVersion=x.y.z
#endif
; Windows file versions are numbers only, so a prerelease such as 0.5.0-rc.1 stamps the installer
; 0.5.0 (AppVersion, which people see, keeps the whole version)
#define Dash Pos("-", Version)
#if Dash > 0
  #define NumericVersion Copy(Version, 1, Dash - 1)
#else
  #define NumericVersion Version
#endif
#ifndef Stage
  #define Stage "..\dist\stage"
#endif
#ifndef Arch
  #define Arch "x64"
#endif
#if Arch != "x64" && Arch != "arm64"
  #error Arch is x64 or arm64
#endif
#ifndef Output
  #define Output "..\dist"
#endif

[Setup]
; never change: it's how an update finds the installed copy
AppId={{5B0D8C2E-6E57-4B2A-9C3D-DEE9F1E1D0A1}
AppName=Deep Field
AppVersion={#Version}
AppVerName=Deep Field {#Version}
AppPublisher=narrowstacks
AppPublisherURL=https://github.com/narrowstacks/deep-field
AppSupportURL=https://github.com/narrowstacks/deep-field/issues
AppUpdatesURL=https://github.com/narrowstacks/deep-field/releases
VersionInfoVersion={#NumericVersion}
DefaultDirName={localappdata}\Programs\Deep Field
DisableDirPage=auto
DefaultGroupName=Deep Field
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
; The x64 build also installs on Windows on Arm, which runs it emulated; the arm64 build only
; there. Both have the same AppId, so either replaces the other in place.
#if Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
MinVersion=10.0.17763
OutputDir={#Output}
OutputBaseFilename=DeepField-{#Version}-Windows-{#Arch}
SetupIconFile={#Stage}\DeepField.ico
UninstallDisplayIcon={app}\DeepField.ico
UninstallDisplayName=Deep Field
; Dark, with the Black Hole scene behind every page (rendered by package.ps1 at each DPI's size).
; The scene is dimmed into a deep navy so the white text reads over the bright disk; the
; uninstaller gets the same colors without the picture.
WizardStyle=modern dark hidebevels includetitlebar
WizardBackImageFile={#Stage}\Art\back-*.png
WizardBackImageOpacity=150
WizardBackColor=#070a16
WizardImageFile=
WizardSmallImageFile={#Stage}\Art\icon-*.png
Compression=lzma2/ultra64
SolidCompression=yes
; the wallpaper is asked to quit first (see PrepareToInstall), so it can put the desktop back;
; the Customize window is closed through the Restart Manager
CloseApplications=yes
RestartApplications=no
ChangesEnvironment=yes
; .deepfield files open in Customize (the [Registry] section)
ChangesAssociations=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "login"; Description: "Start Deep Field when I sign in"; Check: IsFirstInstall
Name: "path"; Description: "Add the deepfield command to my PATH"; Check: IsFirstInstall

[Files]
Source: "{#Stage}\deepfield.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\deepfield-wallpaper.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\deepfield-settings.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\dxcompiler.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\dxil.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\WinSparkle.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\DeepField.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\Earth\*"; DestDir: "{app}\Earth"; Flags: ignoreversion recursesubdirs

[InstallDelete]
; anything an older version had in the maps folder that this one doesn't
Type: filesandordirs; Name: "{app}\Earth"

[Icons]
; one entry, as on the Mac: opening it again while it runs opens Customize
Name: "{autoprograms}\Deep Field"; Filename: "{app}\deepfield-wallpaper.exe"; IconFilename: "{app}\DeepField.ico"; Comment: "Animated space scenes as your desktop wallpaper"

[Registry]
; Double-clicking a .deepfield preset opens it in Customize, which shows it before adding it. For
; this user only, as the install is; the uninstaller takes the keys away.
Root: HKCU; Subkey: "Software\Classes\.deepfield"; ValueType: string; ValueName: ""; ValueData: "DeepField.Preset"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.deepfield"; ValueType: string; ValueName: "Content Type"; ValueData: "application/x-deepfield-preset"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\DeepField.Preset"; ValueType: string; ValueName: ""; ValueData: "Deep Field preset"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\DeepField.Preset\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\DeepField.ico"
Root: HKCU; Subkey: "Software\Classes\DeepField.Preset\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\deepfield-settings.exe"" ""%1"""

[Run]
Filename: "{app}\deepfield.exe"; Parameters: "login on"; Flags: runhidden; Tasks: login
Filename: "{app}\deepfield.exe"; Parameters: "install"; Flags: runhidden; Tasks: path
; after an interactive install a checkbox; after a silent update (WinSparkle's) it just starts
Filename: "{app}\deepfield-wallpaper.exe"; Description: "Start Deep Field"; Flags: nowait postinstall

[UninstallRun]
; quit first: the running wallpaper owns lock-screen.json, and the restore waits for it to be gone
Filename: "{app}\deepfield.exe"; Parameters: "quit"; Flags: runhidden waituntilterminated; RunOnceId: "Quit"
; nothing would put the user's lock screen picture back once the app is gone
Filename: "{app}\deepfield.exe"; Parameters: "lock-screen restore"; Flags: runhidden waituntilterminated; RunOnceId: "LockScreen"
Filename: "{app}\deepfield.exe"; Parameters: "login off"; Flags: runhidden waituntilterminated; RunOnceId: "Login"
Filename: "{app}\deepfield.exe"; Parameters: "install --remove"; Flags: runhidden waituntilterminated; RunOnceId: "Path"

[Code]
function IsFirstInstall(): Boolean;
begin
  Result := not FileExists(ExpandConstant('{app}\deepfield-wallpaper.exe'));
end;

// The running wallpaper quits through its own command line, which puts the desktop picture back;
// replacing its files under it would leave the last frame behind the icons.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
  Cli: String;
begin
  Result := '';
  Cli := ExpandConstant('{app}\deepfield.exe');
  if FileExists(Cli) then
  begin
    Exec(Cli, 'quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
    Sleep(500);
  end;
end;

// WinSparkle keeps its settings (automatic checks, a skipped version) in the registry; the
// settings in %APPDATA%\DeepField stay, as the Mac's do.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    RegDeleteKeyIncludingSubkeys(HKEY_CURRENT_USER, 'Software\narrowstacks\Deep Field');
    RegDeleteKeyIfEmpty(HKEY_CURRENT_USER, 'Software\narrowstacks');
  end;
end;
