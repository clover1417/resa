[Setup]
AppId=Resa
AppName=Resa
AppVersion={#Version}
ArchitecturesAllowed={#Arch}
ArchitecturesInstallIn64BitMode={#Arch}
DefaultDirName={localappdata}\Programs\Resa
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ChangesEnvironment=yes
UninstallDisplayIcon={app}\resa-desktop.exe

SetupIconFile=..\assets\resa\app.ico
CloseApplications=yes
RestartApplications=no

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{userprograms}\Resa"; Filename: "{app}\resa-desktop.exe"

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  LoginFlags = ' --start --hidden';
  StateKey = 'Software\Resa\Installer';

procedure CurStepChanged(Step: TSetupStep);
var
  Path, Dir, Login: String;
begin
  if Step <> ssPostInstall then Exit;
  Dir := ExpandConstant('{app}');
  { Correct an upgrade before the next sign-in, even if Resa is never opened. }
  if RegQueryStringValue(HKCU, RunKey, 'Resa', Login) and
     ((CompareText(Login, Dir + '\resa.exe' + LoginFlags) = 0) or
      (CompareText(Login, '"' + Dir + '\resa.exe"' + LoginFlags) = 0)) then
    if not RegWriteStringValue(HKCU, RunKey, 'Resa', '"' + Dir + '\resa-desktop.exe"' + LoginFlags) then
      RaiseException('Could not update the Resa sign-in entry.');
  Path := '';
  if RegValueExists(HKCU, 'Environment', 'Path') and
     not RegQueryStringValue(HKCU, 'Environment', 'Path', Path) then
    RaiseException('Could not read the user PATH.');
  if Pos(';' + Lowercase(Dir) + ';', ';' + Lowercase(Path) + ';') <> 0 then Exit;
  if (Path <> '') and (Copy(Path, Length(Path), 1) <> ';') then Path := Path + ';';
  if not RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Path + Dir) then
    RaiseException('Could not add Resa to the user PATH.');
  RegWriteStringValue(HKCU, StateKey, 'Added', Dir);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Path, Dir: String;
  P, Code: Integer;
begin
  if Step <> usUninstall then Exit;
  if not Exec(ExpandConstant('{app}\resa.exe'), 'cleanup', '', SW_HIDE, ewWaitUntilTerminated, Code)
      or (Code <> 0) then begin
    MsgBox('Cleanup failed. The Resa Personal CA, automatic proxy script or sign-in entry may remain. Quit Resa and run resa cleanup from the portable folder.', mbError, MB_OK);
  end;
  if not RegQueryStringValue(HKCU, StateKey, 'Added', Dir) then Exit;
  if RegQueryStringValue(HKCU, 'Environment', 'Path', Path) then begin
    Path := ';' + Path + ';';
    P := Pos(';' + Lowercase(Dir) + ';', Lowercase(Path));
    if P > 0 then begin
      Delete(Path, P, Length(Dir) + 1);
      Path := Copy(Path, 2, Length(Path) - 2);
      if Path = '' then RegDeleteValue(HKCU, 'Environment', 'Path')
      else RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Path);
    end;
  end;
  RegDeleteValue(HKCU, StateKey, 'Added');
  RegDeleteKeyIfEmpty(HKCU, StateKey);
end;
