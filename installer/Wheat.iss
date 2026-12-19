#define Ver "0.2.0"
#define ClassId "{{8BF77CCA-4F46-4B48-A3AF-28A42A7DF711}"
#define ComPath "Software\Classes\CLSID\" + ClassId
[Setup]
AppId={{27D60287-4E75-4B2E-BF22-CF804C5BD477}
AppName=小麥注音・話術
AppVersion={#Ver}
AppPublisher=kay5124
AppPublisherURL=https://github.com/kay5124/Wheat-IME
DefaultDirName={autopf}\WheatIME
DisableDirPage=yes
DisableProgramGroupPage=yes
UsePreviousAppDir=no
UninstallDisplayIcon={app}\Wheat.ico
OutputDir=..\dist
OutputBaseFilename=Wheat-IME-Setup
SetupIconFile=..\vendor\McBopomofoWeb\output\pime\icon.ico
VersionInfoVersion={#Ver}.0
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
Source: "..\vendor\McBopomofoWeb\output\pime\icons\traC.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\McBopomofoWeb\output\pime\icons\simC.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\McBopomofoWeb\output\pime\icons\eng.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\McBopomofoWeb\output\pime\icon.ico"; DestDir: "{app}"; DestName: "Wheat.ico"; Flags: ignoreversion
Source: "..\vendor\McBopomofoWeb\LICENSE.txt"; DestDir: "{app}"; DestName: "McBopomofo-LICENSE.txt"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; DestName: "README.txt"; Flags: ignoreversion
Source: "..\native\target\i686-pc-windows-msvc\release\wheat_tip.dll"; DestDir: "{app}"; DestName: "Wheat32-{#Ver}.dll"; Flags: ignoreversion uninsrestartdelete
Source: "..\native\target\x86_64-pc-windows-msvc\release\wheat_tip.dll"; DestDir: "{app}"; DestName: "Wheat64-{#Ver}.dll"; Flags: ignoreversion regserver 64bit uninsrestartdelete

[Registry]
Root: HKLM64; Subkey: "{#ComPath}"; ValueType: string; ValueData: "Wheat IME"; Flags: uninsdeletekey
Root: HKLM64; Subkey: "{#ComPath}\InprocServer32"; ValueType: string; ValueData: "{app}\Wheat64-{#Ver}.dll"
Root: HKLM64; Subkey: "{#ComPath}\InprocServer32"; ValueType: string; ValueName: "ThreadingModel"; ValueData: "Apartment"
Root: HKLM32; Subkey: "{#ComPath}"; ValueType: string; ValueData: "Wheat IME"; Flags: uninsdeletekey
Root: HKLM32; Subkey: "{#ComPath}\InprocServer32"; ValueType: string; ValueData: "{app}\Wheat32-{#Ver}.dll"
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
ReadyLabel1=將安裝 [name]，包括 64 位元及 32 位元程式使用的輸入法。%n%n請先確認 Windows 已加入「中文（繁體，台灣）」。%n升級時建議先關閉正在使用小麥注音的程式。
ReadyLabel2b=按「安裝」繼續。現有個人話術和簡繁偏好會保留。
WizardPreparing=正在準備安裝
WizardInstalling=安裝中
InstallingLabel=正在安裝 [name]，請稍候。
StatusExtractFiles=正在解壓縮…
StatusCreateDirs=正在建立資料夾…
StatusCreateRegistryEntries=正在寫入輸入法設定…
StatusRegisterFiles=正在註冊輸入法…
StatusSavingUninstall=正在儲存解除安裝資訊…
FinishedHeadingLabel=[name] 已安裝
FinishedLabelNoIcons=按 Win + 空白鍵選擇「小麥注音・話術」。%n若清單中沒有顯示，請在繁體中文的語言選項新增鍵盤，或登出再登入。%n%nCtrl + Shift + G　切換繁體與簡體%n連按兩次分號　叫出話術庫%nCtrl + Shift + 分號　編輯話術
ConfirmUninstall=確定解除安裝 %1？個人話術和簡繁偏好會保留。
UninstallAppFullTitle=解除安裝 %1
WizardUninstalling=正在解除安裝
UninstallStatusLabel=正在移除 %1，請稍候。
UninstalledAll=已解除安裝 %1。
