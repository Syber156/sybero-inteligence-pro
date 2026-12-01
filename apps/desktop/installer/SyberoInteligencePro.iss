; Sybero Inteligence Pro — Desktop Edition · Instalador (Inno Setup 6)
; Desenvolvido por Marcelo de Oliveira Lima
#define AppName "Sybero Inteligence Pro"
#define AppVersion GetEnv("SYBERO_VERSION")
#if AppVersion == ""
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{6B0E3C1A-5D2F-4B8E-9A71-53C0E2D9F4A8}
AppName={#AppName}
AppVerName={#AppName} — Desktop Edition {#AppVersion}
AppVersion={#AppVersion}
AppPublisher=Marcelo de Oliveira Lima
DefaultDirName={autopf}\SyberoInteligencePro
DefaultGroupName={#AppName}
OutputBaseFilename=SyberoInteligencePro-Setup
OutputDir=..\..\..\dist
SetupIconFile=..\windows\runner\resources\app_icon.ico
UninstallDisplayIcon={app}\SyberoInteligencePro.exe
Compression=lzma2/ultra64
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
PrivilegesRequiredOverridesAllowed=dialog
VersionInfoProductName={#AppName}
VersionInfoDescription={#AppName} — Desktop Edition
VersionInfoCopyright=Copyright (C) 2026 Marcelo de Oliveira Lima

[Languages]
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\build\windows\x64\runner\Release\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\SyberoInteligencePro.exe"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\SyberoInteligencePro.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\SyberoInteligencePro.exe"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

; Dados do usuário (%APPDATA%\SyberoInteligencePro) são preservados na desinstalação por segurança.
