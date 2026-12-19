const path = require("path");
const { tw2cn } = require("chinese_convert");
const { InputController } = require("../vendor/McBopomofoWeb/src/McBopomofo/InputController");
const { KeyFromKeyboardEvent } = require("../vendor/McBopomofoWeb/src/pime_keys");
const PhrasePicker = require("./phrases");
const storage = require("./storage");

const commands = {language: 1, convert: 2, edit: 3, width: 4};
let preferredMode = false;
let preferredWidth = false;
const icon = name => path.join(__dirname, "icons", name + ".ico");
const empty = () => ({compositionString: "", compositionCursor: 0, commitString: "",
  showCandidates: false, candidateList: [], candidateCursor: 0, hideMessage: true});
const message = text => ({showMessage: {message: text, duration: 3}, hideMessage: false});

class Session {
  constructor(env) {
    this.windows8 = env.isWindows8Above;
    this.open = true;
    this.english = false;
    this.ui = empty();
    this.engine = new InputController({
      reset: () => { this.ui = empty(); },
      commitString: text => { this.ui.commitString += this.simplified ? tw2cn(text) : text; },
      update: json => {
        const state = JSON.parse(json);
        const compositionString = state.composingBuffer.map(part => part.text).join("");
        const candidates = state.candidates;
        Object.assign(this.ui, {
          compositionString,
          compositionCursor: Array.from(compositionString.slice(0, state.cursorIndex)).length,
          candidateList: candidates.map(c => c.candidate.displayedText),
          candidateCursor: Math.max(0, candidates.findIndex(c => c.selected)),
          showCandidates: candidates.length > 0,
          hideMessage: !state.tooltip
        }, state.tooltip ? message(state.tooltip) : {});
      }
    });
    this.engine.setKeyboardLayout("standard");
    this.engine.setUserVerticalCandidates(true);
    this.engine.setMoveCursorAfterSelection(true);
    this.engine.setEscClearEntireBuffer(true);
    this.engine.setSelectPhrase("before_cursor");
  }

  clear() {
    this.engine.reset();
    this.ui = empty();
    this.picker = null;
    this.pending = null;
    this.shift = false;
  }

  syncWidth() {
    this.fullWidth = preferredWidth;
    this.engine.setHalfWidthPunctuationEnabled(!this.fullWidth);
  }

  buttons(add = false) {
    const image = icon(!this.open ? "close" : this.english ? "eng" : this.simplified ? "simC" : "traC");
    const items = [{id: "switch-lang", icon: image, commandId: commands.language, tooltip: "中英文切換"}];
    if (this.windows8) items.push({...items[0], id: "windows-mode-icon"});
    if (!add) return {changeButton: items};
    items.push({id: "settings", type: "menu", icon: icon("config"), tooltip: "句翎注音設定"});
    return {addButton: items};
  }

  command(id, fromKey = false) {
    if (id === commands.width) {
      storage.setFullWidth(!preferredWidth);
      preferredWidth = !preferredWidth;
      this.syncWidth();
      return fromKey ? message(this.fullWidth ? "全形標點" : "半形標點") : {};
    }
    if (id === commands.edit) {
      storage.edit();
      return {};
    }
    if (this.ui.compositionString || this.picker) {
      return fromKey ? message("請先完成組字或按 Esc 取消") : {};
    }
    if (id === commands.language) this.english = !this.english;
    if (id === commands.convert) {
      storage.setSimplified(!preferredMode);
      preferredMode = !preferredMode;
      this.simplified = preferredMode;
    }
    const status = fromKey ? message(this.simplified ? "簡體" : "繁體") : {};
    return {...this.buttons(), ...status};
  }

  keyDown({keyCode: vk, charCode, keyStates: keys}) {
    const ctrl = !!(keys[17] & 128), shift = !!(keys[16] & 128);
    const char = String.fromCharCode(charCode);
    const idle = !this.ui.compositionString && !this.ui.showCandidates;
    this.shift = [16, 160, 161].includes(vk) && !ctrl && idle && !this.picker;
    if (!this.open || (keys[18] & 128) || (keys[91] & 128) || (keys[92] & 128)) return null;
    if ([16, 160, 161, 17, 18, 91, 92].includes(vk)) return null;
    if (shift && !ctrl && vk === 32) return this.command(commands.width, true);
    if (ctrl && shift && vk === 71) return this.command(commands.convert, true);
    if (ctrl && shift && vk === 186) return {editLibrary: true};
    if (this.english || (keys[20] & 1)) return null;
    if (this.picker) {
      if (ctrl) return null;
      const result = this.picker.press(vk, char.toLowerCase());
      if (!result.done) return {...empty(), ...result};
      this.picker = null;
      return {...empty(), commitString: result.commitString || ""};
    }
    const shortcut = ctrl && !shift && vk === 186;
    const twice = !ctrl && !shift && char === ";" && this.ui.compositionString === "ㄤ";
    if (shortcut && !idle) return null;
    if (shortcut || twice) {
      this.clear();
      this.picker = new PhrasePicker(this.simplified, this.engine.readableLayoutKeys);
      return {...empty(), ...this.picker.view()};
    }
    const key = KeyFromKeyboardEvent(vk, keys, char, charCode);
    this.ui.commitString = "";
    if (!this.engine.mcbopomofoKeyEvent(key)) return null;
    return {...this.ui};
  }

  handle(req) {
    switch (req.method) {
      case "onActivate":
        this.clear();
        this.open = true;
        preferredMode = storage.simplified();
        preferredWidth = storage.fullWidth();
        this.syncWidth();
        this.simplified = preferredMode;
        return {...this.buttons(true), setSelKeys: "123456789", openKeyboard: this.open,
          customizeUI: {candPerRow: 1, candFontSize: 16, candFontName: "Microsoft JhengHei", candUseCursor: true}};
      case "onMenu":
        return {return: [
          {id: commands.convert, text: "簡繁模式：" + (this.simplified ? "簡體" : "繁體") + "    Ctrl+Shift+G"},
          {id: commands.width, text: (this.fullWidth ? "全形" : "半形") + "標點    Shift + 空白鍵"},
          {id: commands.edit, text: "編輯話術庫…    Ctrl+Shift+;"},
          {text: "叫出話術庫    ;; 或 Ctrl+;"}
        ]};
      case "onCommand":
        return {return: true, ...this.command(req.id)};
      case "filterKeyDown":
        if (!this.pending || this.pending.vk !== req.keyCode) {
          const reply = this.keyDown(req);
          this.pending = reply ? {vk: req.keyCode, reply} : null;
        }
        return {return: !!this.pending};
      case "onKeyDown": {
        const pending = this.pending;
        this.pending = null;
        if (pending && pending.vk === req.keyCode && pending.reply.editLibrary) {
          return {return: true, ...this.command(commands.edit)};
        }
        return pending && pending.vk === req.keyCode ? {...pending.reply, return: true} : {};
      }
      case "filterKeyUp":
        this.pending = null;
        if ([16, 160, 161].includes(req.keyCode) && this.shift) {
          this.shift = false;
          return this.command(commands.language);
        }
        return {};
      case "onKeyboardStatusChanged":
        this.clear();
        this.open = req.opened;
        return {...empty(), ...this.buttons()};
      case "onCompositionTerminated":
        this.clear();
        return empty();
      case "onDeactivate":
      case "close":
        this.clear();
        return {...empty(), removeButton: ["windows-mode-icon", "switch-lang", "settings"]};
      default:
        return {};
    }
  }
}

module.exports = {
  textReducer(req, state) {
    if (req.method === "init") state.session = new Session(state.env);
    return state;
  },
  response(req, state) {
    const base = {success: true, seqNum: req.seqNum, return: false};
    try {
      const session = state.session;
      if (session.fullWidth !== preferredWidth) session.syncWidth();
      const sync = session.simplified !== preferredMode && !session.picker &&
        !session.ui.compositionString && ["filterKeyDown", "onMenu", "onCommand"].includes(req.method);
      if (sync) session.simplified = preferredMode;
      return {...base, ...(sync ? session.buttons() : {}), ...session.handle(req)};
    } catch (err) {
      const warning = message(err.code ? "無法讀寫句翎設定或話術庫" : err.message);
      if (req.method === "filterKeyDown") {
        state.session.pending = {vk: req.keyCode, reply: {...empty(), ...warning}};
        return {...base, return: true};
      }
      console.error("句翎輸入法無法處理事件", req.method, err.code || err.name);
      return {...base, success: false};
    }
  }
};
