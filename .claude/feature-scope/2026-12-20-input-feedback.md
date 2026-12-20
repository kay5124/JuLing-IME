# input-feedback — 影響範圍表
需求：Windows 密碼欄直接輸入，游標旁顯示大小寫和全半形狀態，候選窗不在左上角閃現。
驗收：密碼欄放行英文、數字、符號、Shift 和快捷鍵，無中文組字、預測、話術、記憶。普通欄恢復先前模式。組字時無候選也可看到半形或全形，大寫鎖定時加大寫，切換時短暫提示。
分支：wt/dedupe
可寫路徑：native/、README.md、.claude/feature-scope/、package.json、installer/JuLing.iss、installer/notes/v0.7.8.md

## 口徑
- TSF 敏感範圍及原生密碼編輯框不進入輸入引擎。只辨識控制項狀態，絕不讀取密碼，不變更語言或寫入偏好，不攔 OS 快捷鍵。應用程式不標示的自繪欄位不能保證辨識。
- 游標位置從 TSF 或系統插入點取得，不使用左上角佔位座標或滑鼠指標，無有效位置不閃現。保留多螢幕負座標。組字、預測、一般候選都顯示狀態，話術不變。
- 沿用 Popup::show_input(text, at, hint) 介面，hint 為完整狀態文字。空文字搭配非空 hint 可顯示小型狀態提示。只送狀態，無任何額外輸入內容或記錄。保持新舊引擎通訊相容。
## 派工
- 介面：popup::fallback() 回傳 Option<POINT>，僅取可靠系統插入點。show_input 空 hint 不顯示狀態，非空 hint 即使空文字也顯示，無座標不跑左上角。背景通訊只用 SHOW 請求 flags，不改回應。沿用 IS_PRIVATE。
- 預審：逐鍵同步檢查範圍，涵蓋 Shift、快捷鍵和 keyup。Caps Lock 保留組字，逾時不能關掉下一個候選，定位失效要能重試。
- 主執行緒處理輸入法、定位及發版，畫面由 Opus 處理。敏感欄位攔截依 L4 預審及交件審查。
## 資料層
- [-] 不做：無新增設定或個人資料。
## 後端
- [x] native/src/edit.rs、service.rs 密碼欄與快捷鍵直通、游標位置、切換狀態。
- [x] native/src/bridge.rs、bridge/client.rs 本地與背景引擎傳遞狀態及顯示時機。
## 前端
- [x] native/src/popup.rs、popup/ 狀態與視窗顯示、縮放測試。
## 配置與文件
- [x] README.md、installer/notes/v0.7.8.md、installer/JuLing.iss、package.json、native 各 Cargo 版本。
## 舊旗標盤點
- service.rs 的 secure、edit.rs 的 blocked 和 protected 皆保留。密碼欄優先於組字、Shift、大小寫提示和快捷鍵。
