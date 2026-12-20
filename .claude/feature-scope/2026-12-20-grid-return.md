# grid-return — 影響範圍表
需求：橫排也能展開候選，跨頁往左回到上一頁第三欄。
驗收：兩種排列選字超過九項時按 → 展開，第三欄 → 再 ← 保持展開並回到原字，末欄不足九項也能返回。
分支：wt/dedupe
可寫路徑：native/、README.md、.claude/feature-scope/、package.json、installer/JuLing.iss、installer/notes/v0.7.7.md

## 口徑
- 只有第一頁第一欄按 ← 才收合。收合回原排列。沿用既有 GRID 格式，不變更組字、話術和預測的操作。
## 派工
- 主執行緒負責同一組按鍵與驗證，沿用現有視窗繪製。
## 資料層
- [-] 不做：無設定變更或資料搬移。
## 後端
- [x] native/engine/src/ 和 native/engine/tests/keys.rs 驗證跨頁與短欄返回、重新讀取橫排偏好。
## 前端
- [x] native/src/bridge/client/tests.rs 驗證兩種排列的實際候選窗展開與收合。
## 配置與文件
- [x] README.md、package.json、native 各 Cargo 版本、installer/JuLing.iss 及 installer/notes/v0.7.7.md 同步說明及版本。
## 舊旗標盤點
- horizontal 保留單列排列偏好，expanded 僅限本次選字。
