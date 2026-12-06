; OpenBoard Online for Windows: an installer for one person. No administrator: it installs into
; %LOCALAPPDATA%\Programs\OpenBoard Online, adds a Start menu entry, puts `ob` on the person's PATH,
; and uninstalls from Settings > Apps. Built by package.ps1, which gives AppVersion, Dist (the
; folder with openboard-online.exe and ob.exe) and OutputDir:
;   iscc /DAppVersion=0.1.0 /DFileVersion=0.1.0 /DDist=...\dist /DOutputDir=... openboard-online.iss

#ifndef AppVersion
  #error Give the version: iscc /DAppVersion=...
#endif
#ifndef Dist
  #error Give the folder with the programs: iscc /DDist=...
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif
; The file version takes numbers only: 0.2.0 for 0.2.0-beta.1.
#ifndef FileVersion
  #define FileVersion AppVersion
#endif

[Setup]
AppId={{AF236E6D-8E51-49A3-89B1-FDAA47A606D3}
AppName=OpenBoard Online
AppVersion={#AppVersion}
AppVerName=OpenBoard Online {#AppVersion}
AppPublisher=OpenBoard
VersionInfoVersion={#FileVersion}
DefaultDirName={autopf}\OpenBoard Online
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
ChangesEnvironment=yes
SetupIconFile=..\icons\app.ico
UninstallDisplayIcon={app}\openboard-online.exe
UninstallDisplayName=OpenBoard Online
OutputDir={#OutputDir}
OutputBaseFilename=OpenBoard-Online-{#AppVersion}-Windows-Setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Dist}\openboard-online.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Dist}\ob.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\OpenBoard Online"; Filename: "{app}\openboard-online.exe"
Name: "{autodesktop}\OpenBoard Online"; Filename: "{app}\openboard-online.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\openboard-online.exe"; Description: "{cm:LaunchProgram,OpenBoard Online}"; Flags: nowait postinstall skipifsilent

[Code]
// `ob` on the person's PATH (HKCU\Environment), so a new terminal or agent finds it; taken off
// again when OpenBoard Online is uninstalled. Other entries are left as they are.
const
  EnvKey = 'Environment';

function PathHas(Paths, Dir: string): Boolean;
begin
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Paths) + ';') > 0;
end;

procedure AddToPath(Dir: string);
var
  Paths: string;
begin
  if not RegQueryStringValue(HKCU, EnvKey, 'Path', Paths) then
    Paths := '';
  if PathHas(Paths, Dir) then
    exit;
  if (Paths <> '') and (Copy(Paths, Length(Paths), 1) <> ';') then
    Paths := Paths + ';';
  RegWriteExpandStringValue(HKCU, EnvKey, 'Path', Paths + Dir);
end;

procedure RemoveFromPath(Dir: string);
var
  Paths, Rest, Item, Kept: string;
  P: Integer;
  Found: Boolean;
begin
  if not RegQueryStringValue(HKCU, EnvKey, 'Path', Paths) then
    exit;
  Kept := '';
  Found := False;
  Rest := Paths + ';';
  while Rest <> '' do
  begin
    P := Pos(';', Rest);
    Item := Copy(Rest, 1, P - 1);
    Rest := Copy(Rest, P + 1, Length(Rest));
    if CompareText(Item, Dir) = 0 then
      Found := True
    else if Item <> '' then
    begin
      if Kept <> '' then
        Kept := Kept + ';';
      Kept := Kept + Item;
    end;
  end;
  if Found then
    RegWriteExpandStringValue(HKCU, EnvKey, 'Path', Kept);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    AddToPath(ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemoveFromPath(ExpandConstant('{app}'));
end;
