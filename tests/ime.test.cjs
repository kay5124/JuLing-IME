const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const os = require("node:os");
process.env.APPDATA = fs.mkdtempSync(path.join(os.tmpdir(), "juling-test-"));
const ime = require("../dist/JuLing/index.js");
const file = path.join(process.env.APPDATA, "PIME", "Wheat", "phrases.txt");

test("輸入法以句翎注音顯示，保留既有設定檔識別碼", () => {
  const manifest = require("../dist/JuLing/ime.json");
  assert.equal(manifest.name, "句翎注音");
  assert.equal(manifest.guid, "{3488368D-B46A-42C6-9AA8-892270ABE8C0}");
});

function client() {
  let state = {env: {isWindows8Above: true}}, seqNum = 0;
  function call(method, args = {}) {
    const request = {method, seqNum: ++seqNum, ...args};
    state = ime.textReducer(request, state);
    const response = ime.response(request, state);
    assert.equal(response.seqNum, seqNum);
    assert.equal(response.success, true);
    return response;
  }
  function key(k, mods = [], repeatFilter = false, char = null) {
    const keyStates = Array(256).fill(0);
    for (const mod of mods) keyStates[mod] = 128;
    const keyCode = typeof k === "number" ? k : k === ";" ? 186 : k.toUpperCase().charCodeAt(0);
    const charCode = char ?? (typeof k === "number" ? 0 : k.charCodeAt(0));
    const args = {keyStates, keyCode, charCode};
    const filter = call("filterKeyDown", args);
    if (!filter.return) return filter;
    if (repeatFilter) assert.ok(call("filterKeyDown", args).return);
    const result = call("onKeyDown", args);
    if (call("filterKeyUp", args).return) call("onKeyUp", args);
    return result;
  }
  function type(text) { return [...text].map(c => key(c)).at(-1); }
  call("init");
  call("onActivate", {isKeyboardOpen: true});
  return {call, key, type};
}

test("切簡體後仍以繁體組字選字，提交才轉簡體，重開保留且可切回", () => {
  const a = client();
  a.type("5j4up ");
  assert.equal(a.key(13).commitString, "注音");
  a.type("ji3");
  assert.equal(a.key(13).commitString, "我");
  a.type("5j/ eji6");
  assert.equal(a.key(13).commitString, "中國");
  assert.ok(a.key("g", [16,17], false, 7).return);
  const b = client();
  assert.equal(b.type("5j/ eji6").compositionString, "中國");
  const candidates = b.key(40).candidateList;
  assert.ok(candidates.some(s => s.includes("國")));
  assert.ok(candidates.every(s => !s.includes("国")));
  b.key(27);
  b.call("onCompositionTerminated");
  b.type("5j/ eji6");
  assert.equal(b.key(13).commitString, "中国");
  const toggle = b.call("onMenu").return.find(x => x.text.includes("簡體"));
  b.call("onCommand", {id: toggle.id});
  const c = client();
  c.type("5j/ eji6");
  assert.equal(c.key(13).commitString, "中國");
});

test("半形標點預設、Shift 空白切換與跨視窗選單同步", () => {
  const a = client();
  const b = client();
  const width = app => app.call("onMenu").return.find(item => item.text.includes("標點"));
  assert.match(width(a).text, /半形.*Shift/);
  assert.match(a.key(32, [16], true, 32).showMessage.message, /全形/);
  assert.match(width(b).text, /全形/);
  assert.match(width(client()).text, /全形/);
  b.call("onCommand", {id: width(b).id});
  assert.match(width(a).text, /半形/);
  assert.equal(fs.readFileSync(path.join(path.dirname(file), "width.txt"), "utf8"), "half");
});

test("選單與編輯快捷鍵共用圖形話術庫，過濾按鍵不重複啟動", (t) => {
  const opened = t.mock.method(require("node:child_process"), "execFile", () => {});
  const a = client();
  const edit = a.call("onMenu").return.find(item => item.text.includes("編輯話術庫"));
  a.call("onCommand", {id: edit.id});
  assert.ok(a.key(";", [16, 17], true).return);
  assert.equal(opened.mock.calls.length, 2);
  for (const call of opened.mock.calls) {
    const [exe, args] = call.arguments;
    assert.equal(exe, path.resolve(__dirname, "../dist/JuLing/JuLingEditor.exe"));
    assert.deepEqual(args, []);
  }
});

test("單個分號保留ㄤ，組字中不搶快捷鍵，兩次分號開庫且不重複輸入", () => {
  const a = client();
  assert.equal(a.key(";", [], true).compositionString, "ㄤ");
  assert.equal(a.key(";", [17]).return, false);
  a.call("onCompositionTerminated");
  a.type(";;");
  assert.equal(fs.readFileSync(file, "utf8").split(/\r?\n/).filter(line => line.trim() && !line.trim().startsWith("#")).length, 0);
  fs.writeFileSync(file, "wait|稍候|請稍候，我幫您確認。");
  assert.ok(a.type(";;").showCandidates);
  assert.ok(a.type("wait").candidateList[0].includes("稍候"));
  const result = a.key(13, [], true);
  assert.equal(result.commitString, "請稍候，我幫您確認。");
  assert.equal(result.showCandidates, false);
  assert.equal(a.key(13).return, false);
  assert.equal(a.type("5;").compositionString, "ㄓㄤ");
});

test("話術可切分類、星號置頂，舊庫沒有分類仍可選字", () => {
  const a = client();
  const marks = path.join(path.dirname(file), "phrase-groups.txt");
  fs.writeFileSync(file, "hi|招呼|您好\nwait|稍候|請稍候");
  fs.writeFileSync(marks, "wait\t1\t查詢\n");
  assert.match(a.type(";;").candidateList[0], /^★ wait/);
  assert.match(a.key(39).compositionString, /星號/);
  assert.match(a.key(39).compositionString, /查詢/);
  assert.match(a.key(39).compositionString, /未分類/);
  assert.equal(a.key(13).commitString, "您好");
  fs.writeFileSync(marks, "");
});

test("快捷鍵開庫，讀取編輯後話術，注音查詢、簡體預覽與多行輸出", () => {
  const a = client();
  assert.ok(a.call("onMenu").return.some(x => x.text.includes("編輯話術庫")));
  fs.writeFileSync(file, "\ufeffhi|問候|您好\nwait|稍候|請稍候\\n謝謝。\n");
  a.key("g", [16,17]);
  assert.equal(a.key(";", [17]).candidateList.length, 2);
  a.key(9);
  assert.equal(a.type("gl").candidateList.length, 1);
  assert.match(a.key(40).candidateList[0], /请稍候/);
  assert.equal(a.key(13).commitString, "请稍候\n谢谢。");
  a.key("g", [16,17]);
  a.type(";;");
  assert.equal(a.key("1").commitString, "您好");
});

test("找不到時不送出，退格、翻頁、取消和失焦清除搜尋", () => {
  const a = client();
  fs.writeFileSync(file, Array.from("abcdefghijk", x => x + "|標題|內容" + x).join("\r\n"));
  a.type(";;z");
  assert.equal(a.key(13).commitString, "");
  assert.ok(a.key(8).showCandidates);
  a.key(34);
  assert.equal(a.key(13).commitString, "內容j");
  a.type(";;a");
  assert.equal(a.key(27).compositionString, "");
  a.type(";;b");
  a.call("onCompositionTerminated");
  assert.equal(a.key(13).return, false);
  assert.ok(a.type(";;").showCandidates);
  a.call("onDeactivate");
  a.call("onActivate", {isKeyboardOpen: true});
  assert.equal(a.key(13).return, false);
});

test("跳過錯行和重複代碼，保留第一筆可用話術", () => {
  const a = client();
  const raw = "hi|招呼|第一筆\n錯行\nHI|重複|第二筆\nok|完成|已完成";
  fs.writeFileSync(file, raw);
  a.type(";;hi");
  assert.equal(a.key(13).commitString, "第一筆");
  a.type(";;ok");
  assert.equal(a.key(13).commitString, "已完成");
  assert.equal(fs.readFileSync(file, "utf8"), raw);
});

test("格式有誤顯示行號，保留原檔，不送出錯誤文字", () => {
  const a = client();
  fs.writeFileSync(file, "# 註解\n無效資料");
  assert.match(a.type(";;").showMessage.message, /第 2 行/);
  assert.equal(fs.readFileSync(file, "utf8"), "# 註解\n無效資料");
});

test("PIME 無編輯工作階段的選單、Shift 放開事件，及初次叫出清單不開訊息窗", () => {
  fs.writeFileSync(file, "hi|招呼|您好");
  const a = client();
  const b = client();
  const toggle = a.call("onMenu").return.find(x => x.text.includes("簡繁模式"));
  assert.equal(a.call("onCommand", {id: toggle.id}).showMessage, undefined);
  assert.match(b.call("onMenu").return[0].text, /簡體/);
  assert.equal(b.type("5j/ eji6").compositionString, "中國");
  assert.equal(b.key(13).commitString, "中国");
  a.call("onCommand", {id: toggle.id});
  a.key(16, [16]);
  assert.equal(a.call("filterKeyUp", {keyCode: 16}).showMessage, undefined);
  assert.equal(a.key(";").return, false);
  a.key(16, [16]);
  a.call("filterKeyUp", {keyCode: 16});
  const opened = a.key(";", [17]);
  assert.ok(opened.showCandidates);
  assert.equal(opened.showMessage, undefined);
});

test("話術和一般組字分開，另一個視窗不會接手，關閉鍵盤不攔截", () => {
  const a = client();
  const b = client();
  fs.writeFileSync(file, "hi|招呼|您好");
  a.type(";;hi");
  assert.equal(b.key(13).return, false);
  assert.equal(a.key(13).commitString, "您好");
  b.call("onKeyboardStatusChanged", {opened: false});
  assert.equal(b.key(";", [17]).return, false);
  assert.equal(b.key(";").return, false);
});
