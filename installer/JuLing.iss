#define Ver "0.4.0"
#define ClassId "{{8BF77CCA-4F46-4B48-A3AF-28A42A7DF711}"
#define ComPath "Software\Classes\CLSID\" + ClassId
[Setup]
AppId={{27D60287-4E75-4B2E-BF22-CF804C5BD477}
AppName=句翎注音
AppVersion={#Ver}
AppPublisher=kay5124
AppPublisherURL=https://github.com/kay5124/JuLing-IME
DefaultDirName={autopf}\JuLingIME
DisableDirPage=yes
DisableProgramGroupPage=yes
UsePreviousAppDir=yes
UninstallDisplayIcon={app}\JuLing.ico
OutputDir=..\dist
OutputBaseFilename=JuLing-IME-Setup
SetupIconFile=..\vendor\McBopomofoWeb\output\pime\icon.ico
VersionInfoVersion={#Ver}.0
VersionInfoProductName=句翎注音
WizardStyle=modern
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0
PrivilegesRequired=admin
Compression=lzma2/max
SolidCompression=yes
CloseApplications=no
RestartApplications=no
ChangesAssociations=yes
SetupLogging=no

[Files]
Source: "..\native\target\x86_64-pc-windows-msvc\release\juling-editor.exe"; DestDir: "{app}"; DestName: "JuLingEditor-{#Ver}.exe"; Flags: ignoreversion uninsrestartdelete
Source: "..\native\target\x86_64-pc-windows-msvc\release\juling-update.exe"; DestDir: "{app}"; DestName: "JuLingUpdate-{#Ver}.exe"; Flags: ignoreversion uninsrestartdelete
Source: "..\vendor\McBopomofoWeb\output\pime\icons\traC.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\McBopomofoWeb\output\pime\icons\simC.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\McBopomofoWeb\output\pime\icons\eng.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\McBopomofoWeb\output\pime\icon.ico"; DestDir: "{app}"; DestName: "JuLing.ico"; Flags: ignoreversion
Source: "..\vendor\McBopomofoWeb\LICENSE.txt"; DestDir: "{app}"; DestName: "McBopomofo-LICENSE.txt"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; DestName: "README.txt"; Flags: ignoreversion
Source: "..\native\target\i686-pc-windows-msvc\release\juling_tip.dll"; DestDir: "{app}"; DestName: "JuLing32-{#Ver}.dll"; Flags: ignoreversion uninsrestartdelete
Source: "..\native\target\x86_64-pc-windows-msvc\release\juling_tip.dll"; DestDir: "{app}"; DestName: "JuLing64-{#Ver}.dll"; Flags: ignoreversion regserver 64bit uninsrestartdelete

[Icons]
Name: "{commonprograms}\句翎話術庫"; Filename: "{app}\JuLingEditor-{#Ver}.exe"; IconFilename: "{app}\JuLing.ico"; WorkingDir: "{app}"

[Registry]
Root: HKLM64; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "JuLingIME"; ValueData: """{app}\JuLingUpdate-{#Ver}.exe"""; Flags: uninsdeletevalue
Root: HKLM64; Subkey: "{#ComPath}"; ValueType: string; ValueData: "JuLing IME"; Flags: uninsdeletekey
Root: HKLM64; Subkey: "{#ComPath}\InprocServer32"; ValueType: string; ValueData: "{app}\JuLing64-{#Ver}.dll"
Root: HKLM64; Subkey: "{#ComPath}\InprocServer32"; ValueType: string; ValueName: "ThreadingModel"; ValueData: "Apartment"
Root: HKLM32; Subkey: "{#ComPath}"; ValueType: string; ValueData: "JuLing IME"; Flags: uninsdeletekey
Root: HKLM32; Subkey: "{#ComPath}\InprocServer32"; ValueType: string; ValueData: "{app}\JuLing32-{#Ver}.dll"
Root: HKLM32; Subkey: "{#ComPath}\InprocServer32"; ValueType: string; ValueName: "ThreadingModel"; ValueData: "Apartment"

[Messages]
SetupAppTitle=安裝程式
SetupWindowTitle=安裝 %1
ButtonBack=上一步(&B)
ButtonNext=下一步(&N)
ButtonInstall=安裝(&I)
ButtonFinish=完成(&F)
ButtonCancel=取消
ButtonYes=是(&Y)
ButtonNo=否(&N)
WizardReady=準備安裝
ReadyLabel1=將安裝 [name]，包括 64 位元及 32 位元程式使用的輸入法。%n%n請先確認 Windows 已加入「中文（繁體，台灣）」。%n升級時建議先關閉正在使用輸入法的程式。
ReadyLabel2b=登入 Windows 時會自動檢查並下載新版，確認後才安裝。個人話術和簡繁偏好會保留。
WizardPreparing=正在準備安裝
WizardInstalling=安裝中
InstallingLabel=正在安裝 [name]，請稍候。
StatusExtractFiles=正在解壓縮…
StatusCreateDirs=正在建立資料夾…
StatusCreateRegistryEntries=正在寫入輸入法設定…
StatusRegisterFiles=正在註冊輸入法…
StatusSavingUninstall=正在儲存解除安裝資訊…
FinishedHeadingLabel=[name] 已安裝
FinishedLabel=按 Win + 空白鍵選擇「句翎注音」。%n若清單中沒有顯示，請在繁體中文的語言選項新增鍵盤，或登出再登入。%n%n在開始功能表搜尋「句翎話術庫」，可新增或匯入回覆。%n連按兩次分號選回覆，按 Ctrl + Shift + G 切換繁簡。
FinishedLabelNoIcons=按 Win + 空白鍵選擇「句翎注音」。%n%n按 Ctrl + Shift + 分號編輯話術，連按兩次分號選回覆。%n按 Ctrl + Shift + G 切換繁簡。
ConfirmUninstall=確定解除安裝 %1？個人話術和簡繁偏好會保留。
UninstallAppFullTitle=解除安裝 %1
WizardUninstalling=正在解除安裝
UninstallStatusLabel=正在移除 %1，請稍候。
UninstalledAll=已解除安裝 %1。
