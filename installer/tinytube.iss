; TinyTube installer (Inno Setup 6)
; Build:  ISCC.exe /DAppVersion=0.1.0 installer\tinytube.iss
; Needs a release build in target\release and libmpv-2.dll in third_party\mpv.

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#define AppName "TinyTube"
#define AppExe "tinytube.exe"
#define Root ".."

[Setup]
AppId={{B2E7A4D1-8F3C-4E9B-9C41-7D5E2A1F8B63}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=HuynhBio
AppPublisherURL=https://github.com/HuynhBio/TinyTube
AppSupportURL=https://github.com/HuynhBio/TinyTube/issues
AppUpdatesURL=https://github.com/HuynhBio/TinyTube/releases
; per-user install: no admin prompt, and the in-app updater can replace files
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableDirPage=auto
OutputDir={#Root}\dist
OutputBaseFilename=TinyTube-{#AppVersion}-setup
SetupIconFile={#Root}\assets\tinytube.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
Uninstallable=not IsPortableUpdate
CreateUninstallRegKey=not IsPortableUpdate
LicenseFile={#Root}\LICENSE
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Root}\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\third_party\mpv\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "{#Root}\assets\licenses\libmpv-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\assets\licenses\tinyasr-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\assets\licenses\THIRD_PARTY_LICENSES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\README.md"; DestDir: "{app}"; Flags: ignoreversion; Check: IsPortableUpdate

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"; Check: not IsPortableUpdate
Name: "{group}\Uninstall {#AppName}"; Filename: "{uninstallexe}"; Check: not IsPortableUpdate
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon; Check: not IsPortableUpdate

[Registry]
; tinytube:// links (used by the browser userscript) open the app
Root: HKCU; Subkey: "Software\Classes\tinytube"; ValueType: string; ValueName: ""; ValueData: "URL:TinyTube"; Flags: uninsdeletekey; Check: not IsPortableUpdate
Root: HKCU; Subkey: "Software\Classes\tinytube"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Check: not IsPortableUpdate
Root: HKCU; Subkey: "Software\Classes\tinytube\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe},0"; Check: not IsPortableUpdate
Root: HKCU; Subkey: "Software\Classes\tinytube\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Check: not IsPortableUpdate

[Run]
; also runs after a silent in-app update, so the app comes back by itself
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall runascurrentuser

[UninstallDelete]
Type: filesandordirs; Name: "{app}"

[Code]
function IsPortableUpdate: Boolean;
begin
  Result := ExpandConstant('{param:PORTABLEUPDATE|0}') = '1';
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  AppDir: String;
begin
  Result := '';
  if not IsPortableUpdate then
    Exit;

  AppDir := AddBackslash(ExpandConstant('{app}'));
  if (ExpandConstant('{param:DIR|}') = '') or
     not FileExists(AppDir + '{#AppExe}') or
     not FileExists(AppDir + 'libmpv-2.dll') or
     (not FileExists(AppDir + 'tinytube.portable') and not FileExists(AppDir + 'streamtube.portable') and not FileExists(AppDir + 'README.md')) then
    Result := 'Select the folder containing your extracted TinyTube portable copy.';
end;
