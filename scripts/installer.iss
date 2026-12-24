; Gracil's installer, for one user and without an administrator: it puts Gracil in
; %LOCALAPPDATA%\Programs\Gracil, with a shortcut in the Start menu. Gracil keeps its data beside
; gracil.exe (ADR 0054), in the data folder, which updating or uninstalling never touches.
; Built by scripts/installer.ps1, which hands it the folder to install and its version. With
; /DDev it installs Gracil Dev instead, a separate app with its own name, folder and icon that
; never touches the daily Gracil (ADR 0082).

#ifndef Source
  #error Build it with scripts/installer.ps1
#endif

#ifdef Dev
  #define Name "Gracil Dev"
  #define Id "{{E8F0D6C8-6F2A-42BC-AAB1-692575314DE9}"
  #define Icon "gracil-dev-dark.ico"
#else
  #define Name "Gracil"
  #define Id "{{C6E02D7F-511C-4C28-84E2-8B260225EE79}"
  #define Icon "gracil-app-dark.ico"
#endif

[Setup]
AppId={#Id}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher=Alex Palacios
AppPublisherURL=https://github.com/alexpaltrc/gracil
DefaultDirName={localappdata}\Programs\{#Name}
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
DisableWelcomePage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0.22000
WizardStyle=modern
SetupIconFile=..\crates\gracil-ui\icons\{#Icon}
UninstallDisplayIcon={app}\gracil.exe
UninstallDisplayName={#Name}
OutputDir={#Output}
OutputBaseFilename={#Name}-{#Version}-setup
Compression=lzma2/max
SolidCompression=yes
CloseApplications=force
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[InstallDelete]
; A newer Gracil may ship fewer files: what came with the last one goes, the data stays.
Type: filesandordirs; Name: "{app}\ffmpeg"
Type: filesandordirs; Name: "{app}\licenses"

[Icons]
Name: "{userprograms}\{#Name}"; Filename: "{app}\gracil.exe"

[Run]
Filename: "{app}\gracil.exe"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Send to and the RunOnce value below belong to this edition of Gracil.
Type: files; Name: "{usersendto}\{#Name}.lnk"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\RunOnce"; ValueType: none; ValueName: "{#Name}"; Flags: uninsdeletevalue dontcreatekey

[CustomMessages]
en.ExplorerCleanupFailed=Windows did not remove Gracil's File Explorer commands. To remove them, reinstall this edition and turn off its File Explorer menu from the tray before uninstalling again.
es.ExplorerCleanupFailed=Windows no quitó los comandos de Gracil del Explorador. Para quitarlos, reinstala esta edición y desactiva su menú del Explorador desde la bandeja antes de desinstalarla.

[Code]
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  ProgramPath, MenuOwner: String;
  ResultCode: Integer;
begin
  if Step <> usUninstall then
    Exit;

  ProgramPath := ExpandConstant('{app}\gracil.exe');
  { Match the owner recorded by gracil-windows before asking for administrator rights. }
  if not RegQueryStringValue(HKLM64, 'Software\Classes\Directory\shell\{#Name}',
    'GracilProgram', MenuOwner) then
    Exit;
  if CompareText(ProgramPath, MenuOwner) <> 0 then
    Exit;

  if not ShellExec('runas', ProgramPath, '--remove-main-menu', '', SW_HIDE,
    ewWaitUntilTerminated, ResultCode) or (ResultCode <> 0) then
  begin
    Log('File Explorer menu cleanup failed: ' + IntToStr(ResultCode));
    SuppressibleMsgBox(CustomMessage('ExplorerCleanupFailed'), mbInformation, MB_OK, IDOK);
  end;
end;
