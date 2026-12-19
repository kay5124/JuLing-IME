const fs = require("fs");
const path = require("path");
const { tw2cn, cn2tw } = require("chinese_convert");
const { readPhrases } = require("./storage");

const pageSize = 9;
let index;

function readings(entry) {
  if (entry.sounds !== undefined) return entry.sounds;
  if (!index) {
    const file = path.join(__dirname, "readings.json");
    index = JSON.parse(fs.readFileSync(file, "utf8"));
  }
  const chars = Array.from(cn2tw(entry.title));
  let sounds = "";
  for (let i = 0; i < chars.length;) {
    let length = Math.min(6, chars.length - i);
    while (length > 0) {
      const word = chars.slice(i, i + length).join("");
      if (Object.prototype.hasOwnProperty.call(index, word)) {
        sounds += index[word];
        break;
      }
      length--;
    }
    i += length || 1;
  }
  entry.sounds = sounds;
  return entry.sounds;
}

class PhrasePicker {
  constructor(simplified, keys) {
    this.keys = keys;
    this.entries = readPhrases().map(({code, title, text}) => ({
      code, title, output: simplified ? tw2cn(text) : text,
      label: simplified ? tw2cn(title) : title
    }));
    this.zhuyin = false;
    this.search("");
  }

  search(query) {
    this.query = query;
    this.cursor = 0;
    if (!query) this.matches = this.entries;
    else if (this.zhuyin) this.matches = this.entries.filter(e => readings(e).includes(query));
    else {
      const exact = this.entries.filter(e => e.code === query);
      const other = this.entries.filter(e => e.code !== query &&
        (e.code.includes(query) || e.title.toLowerCase().includes(query) || e.output.toLowerCase().includes(query)));
      this.matches = exact.concat(other);
    }
  }

  view() {
    const start = Math.floor(this.cursor / pageSize) * pageSize;
    const page = this.matches.slice(start, start + pageSize);
    const candidateList = page.map(e => {
      const preview = Array.from(e.output.replace(/\n/g, " ↵ "));
      return e.code + " · " + e.label + "  " + preview.slice(0, 26).join("") + (preview.length > 26 ? "…" : "");
    });
    const pages = Math.ceil(this.matches.length / pageSize);
    const suffix = !page.length ? "  找不到話術" : pages > 1 ? "  " + (start / pageSize + 1) + "/" + pages : "";
    const prompt = this.zhuyin ? "輸入標題注音　Enter 填入" : "常用回覆　↑↓ 選擇　Enter 填入　Tab 注音";
    const compositionString = (this.query || prompt) + suffix;
    return {compositionString, compositionCursor: compositionString.length,
      candidateList, candidateCursor: this.cursor - start, showCandidates: !!page.length};
  }

  press(keyCode, char) {
    if (keyCode === 27 || (keyCode === 8 && !this.query)) return {done: true};
    if (keyCode === 13 || keyCode === 32 || (!this.zhuyin && /^[1-9]$/.test(char))) {
      const index = keyCode === 13 || keyCode === 32 ? this.cursor :
        this.cursor - this.cursor % pageSize + Number(char) - 1;
      const entry = this.matches[index];
      return entry ? {done: true, commitString: entry.output} : this.view();
    }
    if (keyCode === 9) {
      this.zhuyin = !this.zhuyin;
      this.search("");
    } else if (keyCode === 8) {
      this.search(this.query.slice(0, -1));
    } else if ([33, 34, 38, 40].includes(keyCode)) {
      const delta = {33: -pageSize, 34: pageSize, 38: -1, 40: 1}[keyCode];
      this.cursor = Math.max(0, Math.min(this.matches.length - 1, this.cursor + delta));
    } else if (this.zhuyin) {
      const sound = this.keys.get(char);
      if (sound && !/[ˊˇˋ˙]/.test(sound)) this.search(this.query + sound);
    } else if (/^[a-z_-]$/.test(char)) {
      this.search(this.query + char);
    }
    return this.view();
  }
}

module.exports = PhrasePicker;
