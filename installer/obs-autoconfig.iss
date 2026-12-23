#ifndef AppVersion
  #define AppVersion "1.0.3"
#endif
#ifndef StageRoot
  #define StageRoot "..\dist\stage"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif

#define MyAppName "OBS Auto-Config Pro (Plexus Forge)"
#define MyAppId "{{8C41F9A2-3B7E-4D12-A650-9E1B4C7D8202}"

[Setup]
AppId={#MyAppId}
AppName={#MyAppName}
AppVersion={#AppVersion}
AppPublisher=Plexus Forge (MarekCodex)
AppPublisherURL=https://marekcodex.tv
AppSupportURL=https://github.com/Marek-Codex
LicenseFile=..\LICENSE
DefaultDirName={autopf}\OBS Auto-Config Pro
DisableDirPage=yes
DisableProgramGroupPage=yes
UninstallFilesDir={autopf}\OBS Auto-Config Pro
UninstallDisplayName={#MyAppName}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
WizardStyle=modern
Compression=lzma2/ultra64
SolidCompression=yes
OutputDir={#OutputDir}
OutputBaseFilename=obs-autoconfig-{#AppVersion}-windows-x64-installer

[Files]
Source: "{#StageRoot}\obs-autoconfig\obs-autoconfig.dll"; DestDir: "{commonappdata}\obs-studio\plugins\obs-autoconfig"; Flags: ignoreversion
Source: "{#StageRoot}\obs-autoconfig\data\locale\en-US.ini"; DestDir: "{commonappdata}\obs-studio\plugins\obs-autoconfig\data\locale"; Flags: ignoreversion
Source: "{#StageRoot}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[UninstallDelete]
Type: filesandordirs; Name: "{commonappdata}\obs-studio\plugins\obs-autoconfig"
Type: filesandordirs; Name: "{app}"

[Code]
function IsObsRunning(): Boolean;
var
  ResultCode: Integer;
begin
  Result := Exec(
    ExpandConstant('{cmd}'),
    '/C tasklist /FI "IMAGENAME eq obs64.exe" 2>nul | find /I "obs64.exe" >nul',
    '',
    SW_HIDE,
    ewWaitUntilTerminated,
    ResultCode
  ) and (ResultCode = 0);
end;

function WaitForObsClosed(ActionText: String; IsSilent: Boolean): Boolean;
begin
  while IsObsRunning() do
  begin
    if IsSilent then
    begin
      Result := False;
      Exit;
    end;
    if MsgBox(
      'OBS Studio is currently running.' + #13#10 + #13#10 +
      'Please close OBS Studio and click Retry to continue ' + ActionText + ', or Cancel to exit.',
      mbError,
      MB_RETRYCANCEL
    ) = IDCANCEL then
    begin
      Result := False;
      Exit;
    end;
  end;
  Result := True;
end;

procedure CleanupLegacyPlugin(PluginDir, DllName: String);
var
  LegacyBin: String;
  BinDir: String;
begin
  if not FileExists(PluginDir + '\' + DllName) then
    Exit;

  LegacyBin := PluginDir + '\bin\64bit';
  if FileExists(LegacyBin + '\' + DllName) then
    DeleteFile(LegacyBin + '\' + DllName);
  if DirExists(LegacyBin) then
    RemoveDir(LegacyBin);
  BinDir := PluginDir + '\bin';
  if DirExists(BinDir) then
    RemoveDir(BinDir);
  if FileExists(PluginDir + '\LICENSE') then
    DeleteFile(PluginDir + '\LICENSE');
end;

function InitializeSetup(): Boolean;
var
  ExistingVer: String;
  UninstallKey: String;
  NewDll: String;
  LegacyDll: String;
begin
  Result := WaitForObsClosed('installing', WizardSilent());
  if not Result then Exit;

  UninstallKey := 'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{8C41F9A2-3B7E-4D12-A650-9E1B4C7D8202}_is1';
  NewDll := ExpandConstant('{commonappdata}\obs-studio\plugins\obs-autoconfig\obs-autoconfig.dll');
  LegacyDll := ExpandConstant('{commonappdata}\obs-studio\plugins\obs-autoconfig\bin\64bit\obs-autoconfig.dll');

  if RegQueryStringValue(HKLM, UninstallKey, 'DisplayVersion', ExistingVer) then
  begin
    if not WizardSilent() then
    begin
      if MsgBox(
        '{#MyAppName} v' + ExistingVer + ' is already installed.' + #13#10 + #13#10 +
        'Do you want to repair/update it to v{#AppVersion}?',
        mbConfirmation,
        MB_YESNO
      ) = IDNO then
      begin
        Result := False;
        Exit;
      end;
    end;
  end
  else if (FileExists(NewDll) or FileExists(LegacyDll)) and (not WizardSilent()) then
  begin
    if MsgBox(
      'An existing manual installation of OBS Auto-Config Pro was detected.' + #13#10 + #13#10 +
      'Continue to replace it with v{#AppVersion}?',
      mbConfirmation,
      MB_YESNO
    ) = IDNO then
    begin
      Result := False;
      Exit;
    end;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    CleanupLegacyPlugin(ExpandConstant('{commonappdata}\obs-studio\plugins\obs-autoconfig'), 'obs-autoconfig.dll');
end;

function InitializeUninstall(): Boolean;
begin
  Result := WaitForObsClosed('uninstalling', UninstallSilent());
end;
