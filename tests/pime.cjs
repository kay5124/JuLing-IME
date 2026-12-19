const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const runtime = path.resolve(process.argv[2]);
const handler = require(path.join(runtime, "node_modules/nime/src/requestHandler"));
const folder = path.resolve(__dirname, "../dist/JuLing");
const manifest = require(path.join(folder, "ime.json"));
process.env.APPDATA = fs.mkdtempSync(path.join(os.tmpdir(), "JuLing-PIME-"));
const service = require(path.join(folder, manifest.moduleName));
let seqNum = 1;
const connection = handler.initService({
  method: "init", id: manifest.guid, isWindows8Above: true, seqNum
}, [Object.assign({textService: service}, manifest)]);
assert(connection.response.success);

function send(method, more) {
  const req = Object.assign({seqNum: ++seqNum, method}, more);
  const result = handler.handleRequest(req, connection);
  connection.state = result.state;
  assert(result.response.success);
  return result.response;
}

function key(ascii, ctrl, shift) {
  const keyStates = Array(256).fill(0);
  if (ctrl) keyStates[17] = 128;
  if (shift) keyStates[16] = 128;
  const keyCode = ascii === ";" ? 186 : ascii.toUpperCase().charCodeAt(0);
  const event = {keyCode, charCode: ascii.charCodeAt(0), keyStates};
  assert(send("filterKeyDown", event).return, "unhandled " + ascii);
  const result = send("onKeyDown", event);
  send("filterKeyUp", event);
  return result;
}

const activation = send("onActivate", {isKeyboardOpen: true});
activation.addButton.forEach(b => assert(fs.existsSync(b.icon)));
function input() {
  "5j/ eji6".split("").forEach(c => key(c));
  return key("\r").commitString;
}
assert.strictEqual(input(), "中國");
key("g", true, true);
assert.strictEqual(input(), "中国");
fs.writeFileSync(path.join(process.env.APPDATA, "PIME", "Wheat", "phrases.txt"), "wait|稍候|請稍候，我幫您確認。");
assert(key(";", true).showCandidates);
"wait".split("").forEach(c => key(c));
assert.strictEqual(key("\r").commitString, "请稍候，我帮您确认。");
key(";");
assert(key(";").showCandidates);
key("\t");
if (global.gc) global.gc();
const heapBefore = process.memoryUsage().heapUsed;
const started = process.hrtime();
key("g");
assert.strictEqual(key("l").candidateList.length, 1);
const elapsed = process.hrtime(started);
if (global.gc) global.gc();
console.log("注音查詢毫秒", elapsed[0] * 1000 + elapsed[1] / 1e6,
  "保留堆積記憶體 KiB", Math.round((process.memoryUsage().heapUsed - heapBefore) / 1024));
assert.strictEqual(key("\r").commitString, "请稍候，我帮您确认。");
console.log(process.version, process.arch, "PIME NIME 通過，繁簡、話術雙入口和注音搜尋");
