; Sprout per-user 安装包（Inno Setup 6）。由 scripts/installer.ps1 调用，版本和源目录从命令行传入：
;   ISCC /DAppVersion=0.1.0 /DSourceDir=<dist\Sprout-版本> /DOutDir=<dist> installer.iss
; 只写当前用户（HKCU、%LOCALAPPDATA%），不要管理员；卸载只删安装目录，
; 不碰知识库文件夹和 %APPDATA%\knowledge-engine（模型、设置）。
#define AppName "Sprout"

[Setup]
; AppId 固定，升级覆盖安装靠它认出同一个程序
AppId={{6B0E2C5A-7C1D-4E5B-9F3A-4B1D8E2A9C70}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppName}
DefaultDirName={localappdata}\Programs\Sprout
DefaultGroupName={#AppName}
PrivilegesRequired=lowest
DisableWelcomePage=yes
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
ChangesEnvironment=yes
OutputDir={#OutDir}
OutputBaseFilename=Sprout-{#AppVersion}-setup
Compression=lzma2
SolidCompression=yes
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\kb-app.exe
WizardStyle=modern
; 安装程序自己的图标（程序图标在 kb-app.exe 里，build.rs 写入）
SetupIconFile={#SourceDir}\..\..\assets\icon\sprout.ico

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Tasks]
Name: desktopicon; Description: "桌面快捷方式"
Name: addpath; Description: "把 kb 加入命令行 PATH"; Flags: unchecked

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\kb-app.exe"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\kb-app.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Tasks: addpath; Check: NeedsPath

[Run]
Filename: "{app}\kb-app.exe"; Description: "打开{#AppName}"; Flags: nowait postinstall skipifsilent

[Messages]
SetupAppTitle=安装
SetupWindowTitle=安装 - %1
UninstallAppTitle=卸载
UninstallAppFullTitle=卸载 %1
ButtonNext=下一步(&N)
ButtonInstall=安装(&I)
ButtonFinish=完成(&F)
ButtonCancel=取消
ButtonBack=上一步(&B)
ButtonYes=是(&Y)
ButtonNo=否(&N)
ButtonOK=确定
WizardSelectTasks=选项
SelectTasksDesc=
SelectTasksLabel2=
WizardInstalling=安装中
InstallingLabel=
FinishedHeadingLabel=已安装
FinishedLabelNoIcons=
FinishedLabel=
ClickFinish=
StatusExtractFiles=复制文件…
StatusCreateIcons=创建快捷方式…
StatusRegisterFiles=写入注册表…
ConfirmUninstall=卸载 %1？知识库和设置会保留。
UninstalledAll=已卸载 %1。
UninstalledMost=已卸载 %1。
ExitSetupTitle=退出
ExitSetupMessage=安装未完成，退出？
SetupAppRunningError=%1 正在运行，请先关闭。
UninstallAppRunningError=%1 正在运行，请先关闭。

[Code]
// PATH 里已有安装目录就不再加（重复安装、升级时）
function NeedsPath(): Boolean;
var P: string;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', P) then P := '';
  Result := Pos(';' + Lowercase(ExpandConstant('{app}')) + ';', ';' + Lowercase(P) + ';') = 0;
end;

// 卸载时把安装目录从用户 PATH 摘掉
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var P, D: string; I: Integer;
begin
  if CurUninstallStep <> usPostUninstall then Exit;
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', P) then Exit;
  D := ';' + ExpandConstant('{app}');
  P := ';' + P;
  I := Pos(Lowercase(D) + ';', Lowercase(P + ';'));
  if I = 0 then Exit;
  Delete(P, I, Length(D));
  if (Length(P) > 0) and (P[1] = ';') then Delete(P, 1, 1);
  RegWriteExpandStringValue(HKCU, 'Environment', 'Path', P);
end;
