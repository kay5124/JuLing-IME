<p align="center"><img src="assets/icon.svg" width="72" height="72" alt=""></p>

# Wheat IME · 小麥注音與話術

用熟悉的台灣注音打繁體或簡體，在同一個輸入框搜尋並填入常用回覆。

[下載 Windows 安裝程式](https://github.com/kay5124/Wheat-IME/releases/latest/download/Wheat-IME-Setup.exe) · [版本與檔案校驗](https://github.com/kay5124/Wheat-IME/releases) · [回報問題](https://github.com/kay5124/Wheat-IME/issues)

這是以 [McBopomofoWeb](https://github.com/openvanilla/McBopomofoWeb) 詞庫為基礎的非官方 Windows 專案。原生版以 Rust 實作注音引擎和 Windows 文字服務，安裝後不需要 PIME、Node.js、Rust 或網路連線。

## 開始使用

1. 使用 Windows 10 或 11 的 x64 電腦，確認「設定 → 時間與語言」已加入「中文（繁體，台灣）」。
2. 從 [Releases](https://github.com/kay5124/Wheat-IME/releases) 下載 **Wheat-IME-Setup.exe**。執行安裝程式，在 Windows 提示時授予系統管理員權限。安裝程式會一併註冊供 64 位元與 32 位元程式載入的元件。
3. 按 **Win + 空白鍵** 選擇「小麥注音・話術」。如果沒有出現，請在「中文（繁體，台灣）」的語言選項中選「新增鍵盤」，再重新開啟目標程式。
4. 先在記事本試打。依序按 `5` `J` `/` `空白` `E` `J` `I` `6` `Enter`，應得到「中國」。按 **Ctrl + Shift + G**，再打一次可得到「中国」。

首次使用預設繁體。簡繁偏好會保存在目前 Windows 使用者的資料夾。曾使用本專案 PIME 版的人會沿用先前的偏好和話術，安裝原生版不會移除 PIME。

> 首版未使用程式碼簽章，Windows 可能顯示未知發行者。請核對下載來源和版本頁的 SHA-256。若雜湊不符，請勿執行。
>
> ```powershell
> Get-FileHash .\Wheat-IME-Setup.exe -Algorithm SHA256
> ```

## 鍵盤操作

| 操作 | 按鍵 |
| --- | --- |
| 在繁體和簡體間切換 | `Ctrl + Shift + G` |
| 切換中文和英文 | 單按 `Shift` |
| 叫出話術庫 | `Ctrl + ;` 或連按兩次半形分號 `;;` |
| 編輯話術庫 | `Ctrl + Shift + ;` 或輸入法選單的「編輯話術庫」 |
| 在代碼與注音搜尋之間切換 | 話術清單開啟時按 `Tab` |
| 移動、翻頁 | `↑` `↓`、`Page Up` `Page Down` |
| 確認、取消 | `Enter`、`Esc` |

一般注音仍可用單次分號輸入「ㄤ」。請先完成或取消組字再叫出話術庫。若應用程式占用 `Ctrl + ;`，可改用 `;;`。

## 一分鐘設定個人話術

在中文模式打 `;;wait`，確認候選後按 Enter。預設話術會依簡繁模式填入「請稍候，我幫您確認。」或「请稍候，我帮您确认。」。**選取只填入文字，訊息由你自己送出。**

按 `Ctrl + Shift + ;` 開啟個人話術檔，以 UTF-8 存檔。每行一筆，以半形 `|` 分隔代碼、標題和繁體原文。

```text
hi|問候|您好，請問有什麼可以幫您的？
wait|稍候|請稍候，我幫您確認。
time|服務時間|您好！\n我們的服務時間為週一至週五。
```

- 代碼可用英文字母、底線和連字號，請勿重複。以 `#` 開頭的行可作為備註。
- 內容中以 `\n` 換行。編輯完成後關閉清單、重新叫出即可讀取。
- 忘了代碼時，叫出話術庫後按 `Tab`，輸入標題的注音。例如按 `G` `L` 搜尋「稍」的讀音「ㄕㄠ」，不用打聲調。
- 簡體轉換不會改寫原始話術。專有名詞和一字多義的內容請在送出前確認。

### 本機資料與備份

| 檔案 | 用途 |
| --- | --- |
| `%APPDATA%\PIME\Wheat\phrases.txt` | 個人話術 |
| `%APPDATA%\PIME\Wheat\mode.txt` | 上次保存的簡繁偏好 |

資料夾名稱沿用早期版本。輸入法不會自行上傳內容或同步話術。這兩個檔案是明文，請勿存放密碼、驗證碼或身分資料。換電腦時可先備份整個 `Wheat` 資料夾。

## 通訊軟體相容性

原生版由 [Windows TSF](https://learn.microsoft.com/windows/win32/tsf/about-text-services-framework) 接收按鍵，候選窗不取得輸入焦點。話術代碼由輸入法處理，不先打進聊天室。確認時直接寫入當前文字範圍，不讀寫剪貼簿、不模擬退格或傳送鍵。

設計參考 [ReplyNest 的焦點與目標驗證](https://github.com/mike504110403/reply-nest/blob/4e586c8f46ff70cf07a5e052c900f7042efabe84/src/input.rs#L210-L255)。輸入法會檢查前景視窗、焦點、TSF 文字內容物件和選取範圍。若發現切換或逾時，會取消本次操作。同一個應用程式若在切換對話時重用所有這些物件，系統未必能識別聊天對象已變更。

| 環境 | 驗證範圍 |
| --- | --- |
| Windows x64、x86 的 TSF 元件 | 自動檢查 DLL 載入、COM 介面、隔離 TSF 文件的按鍵判斷與釋放。尚未實測系統註冊、切換與桌面輸入 |
| ANT Messenger、Telegram Desktop | 尚待逐版實機驗證。建議先在私人草稿中測試兩種觸發方式及切換對話後取消 |
| 其他自繪輸入框 | 需要應用程式提供可寫的 TSF 文字介面 |
| Windows ARM64 | 目前沒有原生安裝包 |

若無法觸發，先確認工作列選的是原生版且處於中文模式，再到記事本比對。若只有特定應用程式失敗，請在 [Issues](https://github.com/kay5124/Wheat-IME/issues) 附上 Windows 版本、應用程式版本、使用的快捷鍵、預期和實際結果。請用無敏感資訊的範例取代真實對話。

## 升級與解除安裝

升級前請先儲存工作、關閉正在使用輸入法的程式，再執行新版安裝程式。解除安裝時先切換到其他鍵盤，從「設定 → 應用程式 → 已安裝的應用程式」移除「小麥注音・話術」。已載入舊版元件的應用程式可能需要重新開啟。個人話術和偏好會保留。

## 從原始碼建置

開發環境需要 Git、穩定版 Rust MSVC、Visual Studio 2022 的 C++ 桌面開發工具、Windows SDK 和 [Inno Setup 6](https://jrsoftware.org/isinfo.php)。原生版建置會使用固定版本的上游子模組。

```powershell
git clone --recurse-submodules https://github.com/kay5124/Wheat-IME.git
Set-Location Wheat-IME
rustup target add x86_64-pc-windows-msvc i686-pc-windows-msvc
.\installer\build.ps1
```

產物位於 `dist\Wheat-IME-Setup.exe`。建置會執行工作區測試、編譯兩個架構、在獨立程序驗證 COM 與 TSF 介面，再打包並列出 SHA-256。建置本身不會安裝或註冊輸入法。

| 目錄 | 內容 |
| --- | --- |
| [native/engine](native/engine) | 注音、詞頻選字、簡繁轉換與話術搜尋 |
| [native/src](native/src) | TSF 文字服務、候選窗、語言列選單與註冊 |
| [installer](installer) | 安裝精靈與建置腳本 |
| [src](src) | 保留供行為比對的 PIME 版本，原生安裝包不使用 |

單獨跑測試可執行 `cargo test --locked --manifest-path native/Cargo.toml --workspace`。已下載但缺少詞庫時請執行 `git submodule update --init --recursive`。

## 上游與致謝

- [OpenVanilla 小麥注音](https://github.com/openvanilla/McBopomofo) 和 [McBopomofoWeb](https://github.com/openvanilla/McBopomofoWeb) 提供輸入法設計、詞庫與圖示。上游採用 [MIT 授權](https://github.com/openvanilla/McBopomofoWeb/blob/92d9277de730935c51f26c96038179e3fa16cb75/LICENSE.txt)，安裝包包含授權聲明。
- [windows-rs](https://github.com/microsoft/windows-rs) 提供 Win32 與 COM 介面。
- [ReplyNest](https://github.com/mike504110403/reply-nest) 提供通訊軟體相容性案例。
