<p align="center"><img src="assets/icon.svg" width="72" height="72" alt=""></p>

# 句翎注音 · JuLing IME

用熟悉的台灣注音打繁體或簡體，在同一個輸入框搜尋並填入常用回覆。

[下載 Windows 安裝程式](https://github.com/kay5124/JuLing-IME/releases/latest/download/JuLing-IME-Setup.exe) · [版本與檔案校驗](https://github.com/kay5124/JuLing-IME/releases) · [回報問題](https://github.com/kay5124/JuLing-IME/issues)

這是以 [McBopomofoWeb](https://github.com/openvanilla/McBopomofoWeb) 詞庫為基礎的非官方 Windows 專案。原生版以 Rust 實作注音引擎和 Windows 文字服務，不需要另外安裝 PIME、Node.js 或 Rust。打字、轉換和話術搜尋都能離線使用，登入時的更新檢查會連線至 GitHub。

## 開始使用

1. 使用 Windows 10 或 11 的 x64 電腦，確認「設定 → 時間與語言」已加入「中文（繁體，台灣）」。
2. 從 [Releases](https://github.com/kay5124/JuLing-IME/releases) 下載 **JuLing-IME-Setup.exe**。執行安裝程式，在 Windows 提示時授予系統管理員權限。安裝程式會一併註冊供 64 位元與 32 位元程式載入的元件。
3. 一般安裝會為目前的 Windows 帳號加入「句翎注音」並設為預設鍵盤，其他鍵盤仍可用。已開啟的程式可按 **Win + 空白鍵** 切換。若清單中沒有句翎，請在「中文（繁體，台灣）」的語言選項中按「新增鍵盤」，選「句翎注音」。
4. 先在記事本試打。依序按 `5` `J` `/` `空白` `E` `J` `I` `6` `Enter`，應得到「中國」。按 **Ctrl + Shift + G**，再打一次可得到「中国」。

首次使用預設繁體。簡繁偏好會保存在目前 Windows 使用者的資料夾。曾使用本專案 PIME 版的人會沿用先前的偏好和話術，安裝原生版不會移除 PIME。

> 此版本未使用程式碼簽章，Windows 可能顯示未知發行者。請核對下載來源和版本頁的 SHA-256。若雜湊不符，請勿執行。
>
> ```powershell
> Get-FileHash .\JuLing-IME-Setup.exe -Algorithm SHA256
> ```

## 鍵盤操作

| 操作 | 按鍵 |
| --- | --- |
| 在繁體和簡體間切換 | `Ctrl + Shift + G` |
| 切換中文和英文 | 單按左或右 `Shift`，放開時切換 |
| 開啟或關閉自動選字 | 輸入法選單 →「關閉自動選字」或「開啟自動選字」 |
| 叫出話術庫 | `Ctrl + ;` 或連按兩次半形分號 `;;` |
| 編輯話術庫 | `Ctrl + Shift + ;` 或輸入法選單的「編輯話術庫」 |
| 在代碼與注音搜尋之間切換 | 話術清單開啟時按 `Tab` |
| 移動、翻頁 | `↑` `↓`、`Page Up` `Page Down` |
| 確認、取消 | `Enter`、`Esc` |

一般注音仍可用單次分號輸入「ㄤ」。請先完成或取消組字再叫出話術庫。若應用程式占用 `Ctrl + ;`，可改用 `;;`。

## 離線自動選字

預設開啟。句翎先按注音和詞頻組句，再根據詞庫中相鄰字的出現次數、常用詞搭配與句子裡的前後文，重排讀音相同的候選。例如「明天再修」與「現在在家」會分別使用「再」和「在」。

只處理正在組的句子，不讀取聊天紀錄，不改寫已送出的文字或話術，也不記錄打字內容。手動選過的詞優先。這套輕量規則無法判斷所有語意，也不會把錯按的注音換成其他讀音。若偏好單純按詞頻組句，可在選單關閉。

## 候選窗

**注音組字和選字一律顯示繁體。** 切到簡體模式後，組字時仍看到「中國」，候選清單仍顯示「國」。選好字並確認輸入後，文字才會以「中国」填入目前的輸入框。切換模式不會改寫已經輸入的文字。

單按 **Shift** 切到英文時，如果組字列已有完整中文字，會先填入輸入框，不會送出訊息。若注音還沒打完、正在選字或挑話術，請先完成輸入或按 **Esc** 取消。搭配其他鍵按下 Shift 不會切換模式。

組字顯示在上方。按 ↓ 展開直排候選，用方向鍵移動反白列，按 Enter 確認或用數字選字。話術列表會分開顯示代碼、標題和內容預覽。候選窗會跟隨 Windows 的淺色、深色及高對比設定，依螢幕縮放調整大小，靠近底部時改到游標上方。

## 客服常用回覆

### 第一次新增

1. 開啟 Windows 開始功能表，搜尋「句翎話術庫」。也可以從輸入法選單選「編輯話術庫」或按 `Ctrl + Shift + ;`。
2. 按「新增話術」，在標題填「服務時間」，在回覆內容填「您好，我們的服務時間為週一至週五。」。要換行直接按 Enter。
3. 按「儲存」。快捷代碼會自動填好，想換成好記的英文也可以。下一次叫出清單就能使用。

### 在對話中使用

1. 在輸入框連按兩次半形分號 `;;`，或按 `Ctrl + ;`。
2. 按清單上的數字直接填入，或用 ↑ ↓ 選擇回覆，按 Enter 填入。記得代碼時，可以直接打 `;;wait` 叫出預設的「稍候」。忘了代碼時按 Tab，輸入標題的注音，例如按 `G` `L` 搜尋「稍」，不用打聲調。
3. **確認對象與內容後再自行送出。** 句翎只負責填字，不會替你傳訊息。

### 一次匯入多則話術

按「匯入」，選擇句翎的話術文字檔。先看將新增和略過的筆數，按「全部加入」才會寫入。快捷代碼相同或回覆內容完全相同時，保留原本那則。選錯檔案可取消。文字檔需使用 UTF-8，檔案與匯入後的話術庫均不可超過 1 MB。

### 修改或複製

在話術庫搜尋標題、內容或代碼，點一則就能修改。想保留原本的回覆，請先複製成新話術，再修改並儲存。刪除前會請你確認。若另一個視窗已改過相同的話術庫，請先保留正在編輯的文字，再重新開啟。

舊話術會直接讀入，不必轉檔。用繁體撰寫的話術可隨簡繁模式轉換，原文不會被改寫。已用簡體撰寫的話術會保留簡體。

### 本機資料與備份

| 檔案 | 用途 |
| --- | --- |
| `%APPDATA%\PIME\Wheat\phrases.txt` | 個人話術 |
| `%APPDATA%\PIME\Wheat\mode.txt` | 上次保存的簡繁偏好 |
| `%APPDATA%\PIME\Wheat\autoselect.txt` | 選單儲存的自動選字開關，啟用輸入法或取得焦點時讀取 |

資料夾名稱沿用早期版本。輸入法不會自行上傳內容或同步話術。這些檔案是明文，請勿存放密碼、驗證碼或身分資料。換電腦時可先備份整個 `Wheat` 資料夾。

## 通訊軟體相容性

原生版由 [Windows TSF](https://learn.microsoft.com/windows/win32/tsf/about-text-services-framework) 接收按鍵，候選窗不取得輸入焦點。話術代碼由輸入法處理，不先打進聊天室。確認時直接寫入當前文字範圍，不讀寫剪貼簿、不模擬退格或傳送鍵。

設計參考 [ReplyNest 的焦點與目標驗證](https://github.com/mike504110403/reply-nest/blob/4e586c8f46ff70cf07a5e052c900f7042efabe84/src/input.rs#L210-L255)。輸入法會檢查前景視窗、焦點、TSF 文字內容物件和選取範圍。若發現切換或逾時，會取消本次操作。同一個應用程式若在切換對話時重用所有這些物件，系統未必能識別聊天對象已變更。

| 環境 | 驗證範圍 |
| --- | --- |
| Windows x64、x86 的 TSF 元件 | 自動檢查 DLL 載入、COM 介面、隔離 TSF 文件的按鍵判斷與釋放。尚未實測系統註冊、切換與桌面輸入 |
| ANT Messenger、Telegram Desktop | 尚待逐版實機驗證。建議先在私人草稿中測試兩種觸發方式及切換對話後取消 |
| 其他自繪輸入框 | 需要應用程式提供可寫的 TSF 文字介面 |
| Windows ARM64 | 目前沒有原生安裝包 |

若無法觸發，先確認工作列選的是原生版且處於中文模式，再到記事本比對。若只有特定應用程式失敗，請在 [Issues](https://github.com/kay5124/JuLing-IME/issues) 附上 Windows 版本、應用程式版本、使用的快捷鍵、預期和實際結果。請用無敏感資訊的範例取代真實對話。

## 升級與解除安裝

從 v0.3.0 起，每位使用者登入 Windows 時，獨立更新程式會向 GitHub 查詢本倉庫的最新正式版。收到新版後會自動下載至記憶體，比對 SHA-256，並以內建公鑰驗證版本、檔名與檔案雜湊的 ECDSA 簽章。更新程式不讀取話術或打字內容。

- **選「是」** 才會請求系統管理員權限，重新驗證下載內容並開啟安裝精靈。更新會套用到這台電腦的所有使用者。
- **選「否」** 會釋放本次下載，下次登入再檢查。網路未就緒時最多重試兩次，驗證失敗不會執行下載檔。
- 可在「設定 → 應用程式 → 啟動」停用 JuLingIME，或直接從版本頁下載 EXE。解除安裝也會移除啟動項。
- 發布頁的 `.sig` 是自動更新使用的獨立簽章，手動安裝只需要 EXE。此簽章無法取代 Windows 的 Authenticode 發行者簽章。

### 從舊版升級或修復

1. 如果舊安裝程式顯示 `DeleteFile failed; code 5`，請選 **Cancel installation（取消安裝）**，不要跳過檔案。
2. 直接執行 **v0.4.1 或更新版**。無須先刪除鍵盤、解除安裝或搬移話術。
3. 重新開啟打字的程式，再按 **Win + 空白鍵**。若仍顯示「小麥」或無法輸入，請先儲存工作，登出 Windows 再登入一次。

舊版升級後安裝路徑可能仍叫 `WheatIME`。從 v0.4.1 起，每次安裝都使用新的子資料夾，讓已開啟的程式繼續使用舊檔。舊檔會保留到解除安裝，請勿手動刪除。使用其他帳號提供管理員權限時，若無法確認目前桌面的使用者，請依安裝提示自行新增鍵盤。靜默安裝僅進行系統安裝，不執行個人啟用程式。

### 解除安裝

在「設定 → 應用程式 → 已安裝的應用程式」移除「句翎注音」。解除安裝程式會移除目前帳號的句翎鍵盤、程式、捷徑和登入更新項目，保留原處的個人話術和偏好。若有程式正在使用輸入法，Windows 會在下次重新啟動時刪除占用中的檔案。

## 從原始碼建置

開發環境需要 Git、穩定版 Rust MSVC、Visual Studio 2022 的 C++ 桌面開發工具、CMake、Windows SDK 和 [Inno Setup 6](https://jrsoftware.org/isinfo.php)。原生版建置會使用固定版本的上游子模組。

```powershell
git clone --recurse-submodules https://github.com/kay5124/JuLing-IME.git
Set-Location JuLing-IME
rustup target add x86_64-pc-windows-msvc i686-pc-windows-msvc
.\installer\build.ps1
```

產物位於 `dist\JuLing-IME-Setup.exe`。建置會執行工作區測試、編譯兩個架構、在獨立程序驗證 COM 與 TSF 介面，再打包並列出 SHA-256。建置本身不會安裝或註冊輸入法。

| 目錄 | 內容 |
| --- | --- |
| [native/engine](native/engine) | 注音、詞頻選字、簡繁轉換與話術搜尋 |
| [native/editor](native/editor) | Windows 圖形話術庫，與輸入法共用同一套讀寫與驗證規則 |
| [native/src](native/src) | TSF 文字服務、候選窗、語言列選單與註冊 |
| [native/updater](native/updater) | 登入時檢查更新、下載與驗證，獨立於輸入法行程 |
| [installer](installer) | 安裝精靈與建置腳本 |
| [src](src) | 保留供行為比對的 PIME 版本，原生安裝包不使用 |

單獨跑測試可執行 `cargo test --locked --manifest-path native/Cargo.toml --workspace`。已下載但缺少詞庫時請執行 `git submodule update --init --recursive`。

### 維護者發版

公開版本由維護者在建置完成後執行 `.\installer\sign-update.ps1`。腳本使用 Windows CNG 的本機私鑰，並用剛建置的更新程式驗證簽章。版本標籤為 `v主版.次版.修訂版`，正式版需同時附上 `JuLing-IME-Setup.exe` 和 `JuLing-IME-Setup.exe.sig`。缺少簽章時，自動更新會拒絕安裝。

自行分支發行時，需修改更新來源，使用 `-Initialize` 建立自己的金鑰並將輸出的公鑰寫入 `native/updater/public-key.hex`，再重新建置。既有使用者只信任原先安裝版本內的公鑰。請妥善保管金鑰，遺失時需另外提供手動安裝版本。

## 上游與致謝

- [OpenVanilla McBopomofo](https://github.com/openvanilla/McBopomofo) 和 [McBopomofoWeb](https://github.com/openvanilla/McBopomofoWeb) 提供輸入法設計、詞庫與圖示。上游採用 [MIT 授權](https://github.com/openvanilla/McBopomofoWeb/blob/92d9277de730935c51f26c96038179e3fa16cb75/LICENSE.txt)，安裝包包含授權聲明。
- [windows-rs](https://github.com/microsoft/windows-rs) 提供 Win32 與 COM 介面。
- 候選窗的直排和深淺色設計參考[善解輸入法的使用說明](https://bopomola.dev/guide)，以 Windows GDI 自行繪製。
- [ReplyNest](https://github.com/mike504110403/reply-nest) 提供通訊軟體相容性案例。
