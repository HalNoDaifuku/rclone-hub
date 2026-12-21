// 言語ファイルの訳し漏れを調べる: node tools/i18n_check.mjs <言語コード>   例: node tools/i18n_check.mjs en
// src/index.html と src/main.js にある日本語の文言を取り出し、言語ファイルで訳せるかを確かめる。
// 「${...}」を含む文は、数字に置き換えて規則に当たるかを見る(目安。実際の画面でも確認すること)。
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const code = process.argv[2];
if (!code) {
  console.error("使い方: node tools/i18n_check.mjs <言語コード>");
  process.exit(2);
}
const root = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "src");

// i18n.js をブラウザ無しで動かすための最小の疑似環境
const win = { __LANGS: {} };
const ctx = vm.createContext({
  window: win,
  navigator: { language: code },
  localStorage: { getItem: () => code, setItem() {} },
  document: { readyState: "complete", documentElement: {}, body: {}, getElementById: () => null },
  MutationObserver: class { observe() {} takeRecords() {} },
  console,
  location: {},
});
win.window = win;
Object.assign(ctx, { window: Object.assign(ctx.window, ctx) });
const run = (f) => vm.runInContext(fs.readFileSync(path.join(root, f), "utf8"), ctx, { filename: f });
run(`lang/${code}.js`);
run("i18n.js");
const t = ctx.window.__i18n.t ?? ctx.t;
if (ctx.window.__i18n.lang() !== code) {
  console.error(`言語 ${code} を読み込めませんでした`);
  process.exit(2);
}

const JA = /[ぁ-んァ-ン一-龥]/;
const found = new Map(); // 文言 -> 出どころ

// HTML: タグの間の文字と、title/placeholder などの属性
const html = fs.readFileSync(path.join(root, "index.html"), "utf8").replace(/<script>[\s\S]*?<\/script>/g, "").replace(/<!--[\s\S]*?-->/g, "");
const unesc = (s) => s.replace(/&amp;/g, "&").replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"');
for (const m of html.matchAll(/>([^<>]*)</g)) if (JA.test(m[1])) found.set(unesc(m[1]).replace(/\s+/g, " ").trim(), "index.html");
for (const m of html.matchAll(/(?:title|placeholder|aria-label|alt)="([^"]*)"/g)) if (JA.test(m[1])) found.set(unesc(m[1]), "index.html");

// JS: 文字列リテラル(コメントは除く)
const js = fs.readFileSync(path.join(root, "main.js"), "utf8").split("\n").filter((l) => !/^\s*\/\//.test(l)).join("\n");
for (const m of js.matchAll(/"((?:[^"\\\n]|\\.)*)"|`((?:[^`\\]|\\.)*)`/g)) {
  const raw = m[1] ?? m[2];
  if (!JA.test(raw) || /console\.(error|log)/.test(raw)) continue;
  found.set(raw.replace(/\$\{[^}]*\}/g, "0").replace(/\\n/g, "\n").replace(/\\"/g, '"'), "main.js");
}

let missing = 0;
for (const [s, where] of found) {
  if (t(s) === s) {
    missing++;
    console.log(`[${where}] ${JSON.stringify(s)}`);
  }
}
console.log(`\n${found.size} 件中 ${missing} 件が未訳(目安)`);
