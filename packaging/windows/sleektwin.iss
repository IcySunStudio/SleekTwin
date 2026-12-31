; The Windows installer, made with Inno Setup by build.ps1.
; It installs for one user, so Windows does not ask for the password of an administrator.

#define Project "https://github.com/IcySunStudio/SleekTwin"

[Setup]
; Never change it: this is how a new version finds the old one.
AppId={{1F995FE0-F791-4987-9DEA-C1ECA2DBC708}
AppName=SleekTwin
AppVersion={#Version}
AppPublisher=IcySun Studio
AppCopyright=Copyright © 2026 IcySun Studio
AppPublisherURL={#Project}
AppSupportURL={#Project}/issues
AppUpdatesURL={#Project}/releases
VersionInfoVersion={#Version}
OutputBaseFilename=SleekTwin-{#Version}-windows-setup
SetupIconFile={#Icon}
UninstallDisplayIcon={app}\sleektwin.exe
WizardStyle=modern dynamic
Compression=lzma2/max
SolidCompression=yes

PrivilegesRequired=lowest
DefaultDirName={autopf}\SleekTwin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
; A single page of questions.
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
; If the app is open, it is asked to close. During a deletion or a copy, it finishes first.
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[CustomMessages]
en.CloseFirst=SleekTwin is still open. Close it first.
fr.CloseFirst=SleekTwin est encore ouvert. Fermez-le d'abord.
en.AlsoForget=Also delete the settings and the cache of SleekTwin?%n%nYour files are not touched, nor what is in the "SleekTwin Trash" folders.
fr.AlsoForget=Supprimer aussi les réglages et le cache de SleekTwin ?%n%nVos fichiers ne sont pas touchés, ni ce qui se trouve dans les dossiers « SleekTwin Trash ».

[Tasks]
Name: "desktop"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\..\target\release\sleektwin.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\SleekTwin"; Filename: "{app}\sleektwin.exe"
Name: "{autodesktop}\SleekTwin"; Filename: "{app}\sleektwin.exe"; Tasks: desktop

[Run]
Filename: "{app}\sleektwin.exe"; Description: "{cm:LaunchProgram,SleekTwin}"; Flags: nowait postinstall skipifsilent

[Code]
{ Windows lets nobody write in the file of an app that is open. }
function IsOpen: Boolean;
var
  App: String;
begin
  Result := False;
  App := ExpandConstant('{app}\sleektwin.exe');
  if FileExists(App) then
    try
      TFileStream.Create(App, fmOpenReadWrite or fmShareDenyNone).Free;
    except
      Result := True;
    end;
end;

function InitializeUninstall: Boolean;
begin
  Result := True;
  while Result and IsOpen do
    Result := not UninstallSilent and (MsgBox(CustomMessage('CloseFirst'), mbError, MB_RETRYCANCEL) = IDRETRY);
end;

{ These two folders only have what the app has written: see "Where data is stored" in docs/decisions.md. }
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Settings, Cache: String;
begin
  if (Step <> usPostUninstall) or UninstallSilent then
    exit;
  Settings := ExpandConstant('{userappdata}\SleekTwin');
  Cache := ExpandConstant('{localappdata}\SleekTwin');
  if not DirExists(Settings) and not DirExists(Cache) then
    exit;
  if MsgBox(CustomMessage('AlsoForget'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
  begin
    DelTree(Settings, True, True, True);
    DelTree(Cache, True, True, True);
  end;
end;
