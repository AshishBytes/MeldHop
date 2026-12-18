; Original Inno Setup installer script for MeldHop (MIT License)
; Required defines via /D:
;   AppVersion - semantic version without leading 'v' (e.g. 0.2.0)
;   Tag        - git tag including leading 'v' (e.g. v0.2.0)
;   Arch       - target architecture ("x64" or "arm64")
;   BinDir     - directory containing meldhop.exe and meldhop-desktop.exe
;   RepoRoot   - repository root containing README.md and LICENSE
;   OutDir     - output directory for setup executable

#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif
#ifndef Tag
  #define Tag "v0.2.0"
#endif
#ifndef Arch
  #define Arch "x64"
#endif
#ifndef BinDir
  #define BinDir "..\target\release"
#endif
#ifndef RepoRoot
  #define RepoRoot ".."
#endif
#ifndef OutDir
  #define OutDir "..\dist"
#endif

#if Arch == "arm64"
  #define AllowedArch "arm64"
  #define ArchMode "arm64"
#else
  #define AllowedArch "x64compatible"
  #define ArchMode "x64compatible"
#endif

#ifndef NumericVersion
  #define NumericVersion AppVersion
#endif

[Setup]
; Intentional legacy AppId preserved so upgrades from NexRelay preserve existing install & identity.
AppId={{8D6D473A-89F1-4E53-A1C9-6F7204D4890B}
AppName=MeldHop
AppVersion={#AppVersion}
VersionInfoVersion={#NumericVersion}
VersionInfoProductVersion={#NumericVersion}
VersionInfoTextVersion={#AppVersion}
VersionInfoProductTextVersion={#AppVersion}
AppVerName=MeldHop {#AppVersion}
AppPublisher=Ashish Singh
AppPublisherURL=https://github.com/AshishBytes/MeldHop
AppSupportURL=https://github.com/AshishBytes/MeldHop/discussions
AppUpdatesURL=https://github.com/AshishBytes/MeldHop/releases
DefaultDirName={localappdata}\Programs\MeldHop
DefaultGroupName=MeldHop
DisableProgramGroupPage=yes
DirExistsWarning=no
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed={#AllowedArch}
ArchitecturesInstallIn64BitMode={#ArchMode}
OutputDir={#OutDir}
OutputBaseFilename=meldhop-windows-{#Arch}-{#Tag}-setup
LicenseFile={#RepoRoot}\LICENSE
SetupIconFile={#RepoRoot}\assets\meldhop.ico
UninstallDisplayName=MeldHop
UninstallDisplayIcon={app}\meldhop-desktop.exe
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#BinDir}\meldhop-desktop.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\meldhop.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\MeldHop"; Filename: "{app}\meldhop-desktop.exe"
Name: "{group}\Uninstall MeldHop"; Filename: "{uninstallexe}"
Name: "{autodesktop}\MeldHop"; Filename: "{app}\meldhop-desktop.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\meldhop-desktop.exe"; Description: "{cm:LaunchProgram,MeldHop}"; Flags: nowait postinstall skipifsilent
