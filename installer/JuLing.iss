#define Ver "0.7.10"
#define ClassId "{{19FDAA14-4076-4630-B428-FFE91A041AC3}"
#define PreviousPath "Software\Classes\CLSID\{{42ECA834-94C9-4FFE-801B-1A8CB4046C6C}\InprocServer32"
#define LegacyPath "Software\Classes\CLSID\{{8BF77CCA-4F46-4B48-A3AF-28A42A7DF711}\InprocServer32"
#define ComPath "Software\Classes\CLSID\" + ClassId
[Setup]
#ifdef FileTest
AppId=JuLing-FileTest
PrivilegesRequired=lowest
Uninstallable=yes
CreateUninstallRegKey=no
UsePreviousAppDir=no
DefaultDirName={tmp}\JuLing-FileTest
OutputDir=..\native\target
OutputBaseFilename=JuLing-FileTest
#else
AppId={{27D60287-4E75-4B2E-BF22-CF804C5BD477}
SetupMutex=Global\JuLing-IME-Setup
PrivilegesRequired=admin
DefaultDirName={autopf}\JuLingIME
UsePreviousAppDir=yes
UninstallDisplayIcon={code:BinaryDir}\JuLing.ico
UninstallDisplayName=句翎注音 (JuLing IME)
OutputDir=..\dist
OutputBaseFilename=JuLing-IME-Setup
#endif
AppName=句翎注音
AppVersion={#Ver}
AppVerName=句翎注音 v{#Ver}
AppPublisher=kay5124
AppPublisherURL=https://github.com/kay5124/JuLing-IME
AppSupportURL=https://github.com/kay5124/JuLing-IME/issues
AppUpdatesURL=https://github.com/kay5124/JuLing-IME/releases/latest
DisableWelcomePage=yes
DisableDirPage=yes
DisableProgramGroupPage=yes
SetupIconFile=..\native\target\JuLing.ico
WizardSmallImageFile=..\native\target\header.png
WizardImageFile=..\native\target\welcome.png
VersionInfoVersion={#Ver}.0
VersionInfoProductName=句翎注音
WizardStyle=modern dynamic
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0
Compression=lzma2/max
SolidCompression=yes
CloseApplications=no
RestartApplications=no
#ifndef FileTest
ChangesAssociations=yes
#endif
SetupLogging=no

[Files]
Source: "..\native\target\x86_64-pc-windows-msvc\release\juling-engine.exe"; DestDir: "{code:BinaryDir}"; DestName: "JuLingEngine-{#Ver}.exe"; Flags: ignoreversion uninsrestartdelete
Source: "..\native\target\x86_64-pc-windows-msvc\release\juling-enable.exe"; DestDir: "{code:BinaryDir}"; Flags: ignoreversion uninsrestartdelete
Source: "..\native\target\x86_64-pc-windows-msvc\release\juling-tray.exe"; DestDir: "{code:BinaryDir}"; DestName: "JuLingTray-{#Ver}.exe"; Flags: ignoreversion uninsrestartdelete
Source: "..\native\target\x86_64-pc-windows-msvc\release\juling-editor.exe"; DestDir: "{code:BinaryDir}"; DestName: "JuLingEditor-{#Ver}.exe"; Flags: ignoreversion uninsrestartdelete
Source: "..\native\target\x86_64-pc-windows-msvc\release\juling-update.exe"; DestDir: "{code:BinaryDir}"; DestName: "JuLingUpdate-{#Ver}.exe"; Flags: ignoreversion uninsrestartdelete
Source: "..\vendor\McBopomofoWeb\output\pime\icons\traC.ico"; DestDir: "{code:BinaryDir}"; Flags: ignoreversion
Source: "..\vendor\McBopomofoWeb\output\pime\icons\simC.ico"; DestDir: "{code:BinaryDir}"; Flags: ignoreversion
Source: "..\vendor\McBopomofoWeb\output\pime\icons\eng.ico"; DestDir: "{code:BinaryDir}"; Flags: ignoreversion
Source: "..\native\target\JuLing.ico"; DestDir: "{code:BinaryDir}"; Flags: ignoreversion
Source: "..\native\target\JuLingProfile.ico"; DestDir: "{code:BinaryDir}"; Flags: ignoreversion
Source: "..\native\target\JuLingHalf.ico"; DestDir: "{code:BinaryDir}"; Flags: ignoreversion
Source: "..\native\target\JuLingFull.ico"; DestDir: "{code:BinaryDir}"; Flags: ignoreversion
Source: "..\vendor\McBopomofoWeb\LICENSE.txt"; DestDir: "{code:BinaryDir}"; DestName: "McBopomofo-LICENSE.txt"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{code:BinaryDir}"; DestName: "README.txt"; Flags: ignoreversion
Source: "..\native\target\i686-pc-windows-msvc\release\juling_tip.dll"; DestDir: "{code:BinaryDir}"; DestName: "JuLing32-{#Ver}.dll"; Flags: ignoreversion uninsrestartdelete
#ifdef FileTest
#define RegFlags ""
#else
#define RegFlags "regserver 64bit"
#endif
Source: "..\native\target\x86_64-pc-windows-msvc\release\juling_tip.dll"; DestDir: "{code:BinaryDir}"; DestName: "JuLing64-{#Ver}.dll"; Flags: ignoreversion {#RegFlags} uninsrestartdelete

#ifdef FileTest
#define MenuDir "{app}\menu"
#else
#define MenuDir "{commonprograms}"
#endif
[Icons]
Name: "{#MenuDir}\句翎設定"; Filename: "{code:BinaryDir}\JuLingEditor-{#Ver}.exe"; Parameters: "--settings"; IconFilename: "{code:BinaryDir}\JuLing.ico"; WorkingDir: "{code:BinaryDir}"; AppUserModelID: "JuLing.IME.Settings"; Comment: "句翎注音設定、診斷與檢查更新"
Name: "{#MenuDir}\句翎話術庫"; Filename: "{code:BinaryDir}\JuLingEditor-{#Ver}.exe"; IconFilename: "{code:BinaryDir}\JuLing.ico"; WorkingDir: "{code:BinaryDir}"; AppUserModelID: "JuLing.IME.Library"; Comment: "新增、匯入及管理常用回覆"
Name: "{#MenuDir}\切換新版句翎"; Filename: "{code:BinaryDir}\juling-enable.exe"; Parameters: "--repair"; IconFilename: "{code:BinaryDir}\JuLing.ico"; WorkingDir: "{code:BinaryDir}"; AppUserModelID: "JuLing.IME.Repair"; Comment: "重新啟用句翎並設為預設鍵盤"

#ifndef FileTest
[Registry]
Root: HKLM64; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "JuLingIME"; ValueData: """{code:BinaryDir}\JuLingUpdate-{#Ver}.exe"""; Flags: uninsdeletevalue
Root: HKLM64; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "JuLingTray"; ValueData: """{code:BinaryDir}\JuLingTray-{#Ver}.exe"""; Flags: uninsdeletevalue
Root: HKLM64; Subkey: "{#ComPath}"; ValueType: string; ValueData: "JuLing IME"; Flags: uninsdeletekey
Root: HKLM64; Subkey: "{#ComPath}\InprocServer32"; ValueType: string; ValueData: "{code:BinaryDir}\JuLing64-{#Ver}.dll"
Root: HKLM64; Subkey: "{#ComPath}\InprocServer32"; ValueType: string; ValueName: "ThreadingModel"; ValueData: "Apartment"
Root: HKLM32; Subkey: "{#ComPath}"; ValueType: string; ValueData: "JuLing IME"; Flags: uninsdeletekey
Root: HKLM32; Subkey: "{#ComPath}\InprocServer32"; ValueType: string; ValueData: "{code:BinaryDir}\JuLing32-{#Ver}.dll"
Root: HKLM32; Subkey: "{#ComPath}\InprocServer32"; ValueType: string; ValueName: "ThreadingModel"; ValueData: "Apartment"
Root: HKLM64; Subkey: "{#PreviousPath}"; ValueType: string; ValueData: "{code:BinaryDir}\JuLing64-{#Ver}.dll"; Check: HasPrevious64
Root: HKLM32; Subkey: "{#PreviousPath}"; ValueType: string; ValueData: "{code:BinaryDir}\JuLing32-{#Ver}.dll"; Check: HasPrevious32
Root: HKLM64; Subkey: "{#LegacyPath}"; ValueType: string; ValueData: "{code:BinaryDir}\JuLing64-{#Ver}.dll"; Check: HasLegacy64
Root: HKLM32; Subkey: "{#LegacyPath}"; ValueType: string; ValueData: "{code:BinaryDir}\JuLing32-{#Ver}.dll"; Check: HasLegacy32

[UninstallRun]
Filename: "{code:BinaryDir}\JuLingTray-{#Ver}.exe"; Parameters: "--exit"; RunOnceId: "JuLingExitTray"; Flags: runhidden waituntilterminated
Filename: "{code:BinaryDir}\juling-enable.exe"; Parameters: "--remove"; RunOnceId: "JuLingRemoveKeyboard"; Flags: runhidden waituntilterminated
#endif

[UninstallDelete]
Type: dirifempty; Name: "{app}\versions"

[Code]
var
  InstallDir: String;

function BinaryDir(Param: String): String;
var
  Slot: Integer;
begin
  if InstallDir = '' then
  begin
    Slot := 0;
    repeat
      Slot := Slot + 1;
      InstallDir := ExpandConstant('{app}\versions\{#Ver}-') + IntToStr(Slot);
    until not (DirExists(InstallDir) or FileExists(InstallDir));
  end;
  Result := InstallDir;
end;

#ifndef FileTest
function HasPrevious64: Boolean;
begin
  Result := RegValueExists(HKLM64, ExpandConstant('{#PreviousPath}'), '');
end;

function HasPrevious32: Boolean;
begin
  Result := RegValueExists(HKLM32, ExpandConstant('{#PreviousPath}'), '');
end;

function HasLegacy64: Boolean;
begin
  Result := RegValueExists(HKLM64, ExpandConstant('{#LegacyPath}'), '');
end;

function HasLegacy32: Boolean;
begin
  Result := RegValueExists(HKLM32, ExpandConstant('{#LegacyPath}'), '');
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  ResultCode: Integer;
begin
  if (CurStep <> ssPostInstall) or WizardSilent then Exit;
  if not ExecAsOriginalUser(BinaryDir('') + '\JuLingTray-{#Ver}.exe', '--replace',
       BinaryDir(''), SW_HIDE, ewNoWait, ResultCode) then
    MsgBox('無法啟動句翎專用圖示。下次登入 Windows 時會再試一次。',
      mbInformation, MB_OK);
  if not ExecAsOriginalUser(BinaryDir('') + '\juling-enable.exe', '--enable',
       BinaryDir(''), SW_HIDE, ewWaitUntilTerminated, ResultCode) or (ResultCode <> 0) then
    MsgBox('句翎已安裝，但 Windows 尚未確認切換或舊鍵盤清理。請用你平常的帳號，在開始功能表開啟「切換新版句翎」。',
      mbInformation, MB_OK);
end;
#endif

[Messages]
SetupAppTitle=安裝程式
SetupWindowTitle=安裝 %1
ButtonOK=確定
AbortRetryIgnoreSelectAction=請選擇處理方式
AbortRetryIgnoreRetry=重試(&R)
AbortRetryIgnoreIgnore=忽略錯誤並繼續(&I)
AbortRetryIgnoreCancel=取消安裝
RetryCancelSelectAction=請選擇處理方式
RetryCancelRetry=重試(&R)
RetryCancelCancel=取消
FileAbortRetryIgnoreSkipNotRecommended=略過此檔案（不建議）
FileAbortRetryIgnoreIgnoreNotRecommended=忽略錯誤並繼續（不建議）
ErrorReplacingExistingFile=無法替換下列檔案，請先關閉正在使用它的程式再重試。
ButtonBack=上一步(&B)
ButtonNext=下一步(&N)
ButtonInstall=安裝(&I)
ButtonFinish=完成(&F)
ButtonCancel=取消
ButtonYes=是(&Y)
ButtonNo=否(&N)
WizardReady=安裝句翎注音 v{#Ver}
ReadyLabel1=按「安裝」後，句翎注音會成為目前帳號的預設鍵盤。%n啟用後會整理重複的句翎鍵盤，保留其他輸入法。
ReadyLabel2b=登入 Windows 時會自動檢查並下載新版，確認後才安裝。個人話術和簡繁偏好會保留。
WizardPreparing=正在準備安裝
WizardInstalling=安裝中
InstallingLabel=正在安裝 [name]，請稍候。
StatusExtractFiles=正在解壓縮…
StatusCreateDirs=正在建立資料夾…
StatusCreateIcons=正在建立「句翎設定」與「句翎話術庫」捷徑…
StatusCreateRegistryEntries=正在寫入輸入法設定…
StatusRegisterFiles=正在註冊輸入法…
StatusSavingUninstall=正在儲存解除安裝資訊…
FinishedHeadingLabel=[name] 已安裝
FinishedLabel=在工作列右下角的通知區，右鍵點橘色「句」開啟句翎選單。沒看到時，請展開隱藏圖示。灰色「注」用來切換 Windows 輸入法。%n%n點回輸入框後仍看到舊版？請從開始功能表開啟「切換新版句翎」。%n%n要管理話術或檢查更新，請開啟「句翎設定」。
FinishedLabelNoIcons=點回輸入框，按 Win + 空白鍵選擇灰色「注」的「句翎注音」。%n%n在工作列右下角的通知區，右鍵點橘色「句」開啟句翎選單。沒看到時，請展開隱藏圖示。
ConfirmUninstall=確定移除 %1 和句翎鍵盤？個人話術和設定會保留。%n使用中的檔案會在下次重新啟動時刪除。
UninstallAppFullTitle=解除安裝 %1
UninstallAppTitle=解除安裝句翎注音
UninstalledMost=已移除 %1。使用中的元件將在下次重新啟動後清除。
UninstalledAndNeedsRestart=已移除 %1。需要重新啟動才能清除使用中的元件。%n%n要現在重新啟動嗎？
WizardUninstalling=正在解除安裝
UninstallStatusLabel=正在移除 %1，請稍候。
UninstalledAll=已解除安裝 %1。
