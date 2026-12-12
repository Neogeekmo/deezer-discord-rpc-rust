#define Exe "deezer-discord-rpc.exe"
#ifdef Smoke
  #define Id "DeezerDiscordRPC-Test-" + Smoke
  #define Name "Deezer Discord RPC Test " + Smoke
  #define RunExe "probe.exe"
#else
  #define Id "DeezerDiscordRPC-Rust"
  #define Name "Deezer Discord RPC"
  #define RunExe Exe
#endif

[Setup]
AppId={#Id}
AppName={#Name}
AppVersion={#Version}
AppPublisher=Neogeekmo
AppUpdatesURL=https://github.com/Neogeekmo/deezer-discord-rpc-rust/releases
AppMutex={#Id}
SetupMutex={#Id}-Setup
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DefaultDirName={localappdata}\Programs\{#Id}
DisableDirPage=yes
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\{#Exe}
WizardStyle=modern
SetupIconFile=..\rust\assets\app.ico
OutputDir=..\dist
OutputBaseFilename=Deezer-Discord-RPC-{#Version}-x64-Setup
Compression=lzma2
SolidCompression=yes

#include "..\target\installer-languages.iss"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
#ifdef Smoke
; The isolated updater test must never open the user's real Deezer profile.
Source: "..\target\probe-{#Smoke}.exe"; DestDir: "{app}"; DestName: "{#RunExe}"; Flags: ignoreversion
#endif
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#Name}"; Filename: "{app}\{#Exe}"
Name: "{userdesktop}\{#Name}"; Filename: "{app}\{#Exe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#RunExe}"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#RunExe}"; Parameters: "--updated"; Flags: nowait skipifnotsilent; Check: IsAppUpdate

[Code]
const
#ifdef Smoke
  RunKey = 'Software\{#Id}';
#else
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
#endif

function Attributes(Path: String): Cardinal;
  external 'GetFileAttributesW@kernel32.dll stdcall';

function IsAppUpdate: Boolean;
begin
  Result := ExpandConstant('{param:UPDATE|0}') = '1';
end;

function OrdinaryDirectory(Path: String): Boolean;
begin
  Result := DirExists(Path) and ((Attributes(Path) and $400) = 0);
end;

procedure CleanProfile;
var
  Root, Data: String;
  Attempt: Integer;
begin
  Root := ExpandConstant('{localappdata}\{#Id}');
  Data := Root + '\data';
  if not OrdinaryDirectory(Root) or not OrdinaryDirectory(Data) then Exit;

  { Only application-owned files. Leave unrelated user files untouched. }
  DeleteFile(Data + '\app.lock');
  DeleteFile(Data + '\update.exe');
  DeleteFile(Data + '\settings.json');
  DelTree(Data + '\settings.invalid-*', False, True, False);
  DelTree(Data + '\settings-*.tmp', False, True, False);
  { WebView2 can hold locks briefly after the application exits. }
  for Attempt := 1 to 12 do begin
    if OrdinaryDirectory(Data + '\webview') then
      DelTree(Data + '\webview', True, True, True);
    if OrdinaryDirectory(Data + '\panels') then
      DelTree(Data + '\panels', True, True, True);
    if not DirExists(Data + '\webview') and not DirExists(Data + '\panels') then Break;
    Sleep(250);
  end;
  RemoveDir(Data);
  RemoveDir(Root);
  if DirExists(Data) then
    SuppressibleMsgBox(FmtMessage(SetupMessage(msgUninstalledMost), ['{#Name}']) + #13#10 + Data, mbInformation, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Cmd: String;
  Purge: Boolean;
begin
  if Step <> usUninstall then Exit;
  if RegQueryStringValue(HKCU64, RunKey, '{#Id}', Cmd) and
     (CompareText(Cmd, ExpandConstant('"{app}\{#Exe}"')) = 0) then
    RegDeleteValue(HKCU64, RunKey, '{#Id}');
  if UninstallSilent then
    Purge := ExpandConstant('{param:PURGEDATA|0}') = '1'
  else
    Purge := MsgBox(CustomMessage('PurgeData'), mbConfirmation, MB_YESNO) = IDYES;
  if Purge then CleanProfile;
end;
