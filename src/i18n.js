// 表示言語の切り替え(日本語 / English)。
// 画面の文言は日本語で書いてあり、日本語以外のときだけ、DOMに出た日本語を言語ファイル(src/lang/*.js)の辞書で差し替える。
// - 言語ファイルは「完全一致の辞書(exact)」と「数字や名前を含む文のための規則(rules)」の二段構え
// - 後から書き換えられた文言も MutationObserver で拾って翻訳する
// - 日本語に戻すときは、保存しておいた元の文言に戻す
// 辞書にない文言は日本語のまま表示される(壊れはしない)。
(function () {
  "use strict";

  var LANG_KEY = "lang";
  // 言語ファイル(src/lang/*.js)が window.__LANGS.<コード> に登録する。日本語は元の文言なので登録不要。
  var LANGS = window.__LANGS || {};
  var pref = "auto";
  try { pref = localStorage.getItem(LANG_KEY) || "auto"; } catch (e) {}

  function resolve(p) {
    if (p === "ja" || LANGS[p]) return p;
    var n = (navigator.language || "ja").toLowerCase();
    if (n.indexOf("ja") === 0) return "ja";
    var code = n.split("-")[0];
    if (LANGS[n]) return n;
    if (LANGS[code]) return code;
    return LANGS.en ? "en" : "ja";
  }
  var lang = resolve(pref);
  var pack = LANGS[lang] || null; // 日本語のときは null(何も訳さない)

  // ---------- 辞書の準備 ----------
  function norm(s) { return s.replace(/\s+/g, " ").trim(); }
  var EXACT = {};
  var RULES = [];
  if (pack) {
    Object.keys(pack.exact || {}).forEach(function (k) { EXACT[norm(k)] = pack.exact[k]; });
    (pack.rules || []).forEach(function (r) {
      try { RULES.push([new RegExp(r[0]), r[1]]); }
      catch (e) { console.error("言語ファイルの規則が不正です:", r[0], e); }
    });
  }

  var JA = /[ぁ-んァ-ン一-龥]/;

  function translateOne(s) {
    var lead = s.match(/^\s*/)[0];
    var trail = s.match(/\s*$/)[0];
    var core = s.slice(lead.length, s.length - trail.length);
    if (!core) return s;
    var key = norm(core);
    if (Object.prototype.hasOwnProperty.call(EXACT, key)) return lead + EXACT[key] + trail;
    for (var i = 0; i < RULES.length; i++) {
      var m = core.match(RULES[i][0]);
      if (!m) continue;
      var ok = true, firstT = true;
      var out = RULES[i][1].replace(/\$(t?)(\d)/g, function (_, t, d) {
        var g = m[+d] == null ? "" : m[+d];
        if (!t) return g;
        var tg = translateOne(g);
        if (firstT) { firstT = false; if (tg === g) ok = false; }
        return tg;
      });
      if (ok) return lead + out + trail;
    }
    return s;
  }

  function translate(s) {
    if (!pack || !JA.test(s)) return s;
    var r = translateOne(s);
    if (r !== s) return r;
    // 複数行は1行ずつ
    if (s.trim().indexOf("\n") >= 0) return s.split("\n").map(translateOne).join("\n");
    return s;
  }

  // ---------- DOM への適用 ----------
  var ATTRS = ["title", "placeholder", "aria-label", "alt"];
  var textOrig = new WeakMap(); // Text -> 元の日本語
  var textSet = new WeakMap(); // Text -> 最後に自分が書いた英語
  var attrOrig = new WeakMap(); // Element -> { attr: 元の日本語 }
  var attrSet = new WeakMap(); // Element -> { attr: 最後に自分が書いた英語 }
  var busy = false;

  function skip(node) {
    var p = node.parentNode;
    return !p || p.nodeName === "SCRIPT" || p.nodeName === "STYLE" || p.nodeName === "TEXTAREA";
  }

  function applyText(node) {
    if (skip(node)) return;
    var cur = node.data;
    var set = textSet.get(node);
    if (set !== undefined && cur === set) return; // 自分が書いたまま
    if (pack) {
      var out = translate(cur);
      if (out !== cur) {
        textOrig.set(node, cur);
        textSet.set(node, out);
        node.data = out;
      } else {
        textOrig.delete(node);
        textSet.delete(node);
      }
    } else {
      textOrig.delete(node);
      textSet.delete(node);
    }
  }

  function applyAttrs(el) {
    for (var i = 0; i < ATTRS.length; i++) {
      var a = ATTRS[i];
      if (!el.hasAttribute || !el.hasAttribute(a)) continue;
      var cur = el.getAttribute(a);
      var sets = attrSet.get(el);
      if (sets && sets[a] !== undefined && sets[a] === cur) continue;
      if (pack) {
        var out = translate(cur);
        if (out !== cur) {
          var o = attrOrig.get(el) || {};
          var s = attrSet.get(el) || {};
          o[a] = cur; s[a] = out;
          attrOrig.set(el, o); attrSet.set(el, s);
          el.setAttribute(a, out);
        }
      } else if (sets) {
        delete sets[a];
      }
    }
  }

  function walk(root) {
    if (root.nodeType === 3) return applyText(root);
    if (root.nodeType !== 1) return;
    applyAttrs(root);
    for (var c = root.firstChild; c; c = c.nextSibling) walk(c);
  }

  function restore(root) {
    if (root.nodeType === 3) {
      var o = textOrig.get(root);
      if (o !== undefined && root.data === textSet.get(root)) root.data = o;
      textOrig.delete(root); textSet.delete(root);
      return;
    }
    if (root.nodeType !== 1) return;
    var ao = attrOrig.get(root), as = attrSet.get(root);
    if (ao && as) {
      Object.keys(ao).forEach(function (a) {
        if (root.getAttribute(a) === as[a]) root.setAttribute(a, ao[a]);
      });
      attrOrig.delete(root); attrSet.delete(root);
    }
    for (var c = root.firstChild; c; c = c.nextSibling) restore(c);
  }

  var observer = null;
  function onMutations(list) {
    if (!pack || busy) return;
    busy = true;
    try {
      for (var i = 0; i < list.length; i++) {
        var r = list[i];
        if (r.type === "characterData") applyText(r.target);
        else if (r.type === "attributes") applyAttrs(r.target);
        else for (var j = 0; j < r.addedNodes.length; j++) walk(r.addedNodes[j]);
      }
    } finally {
      busy = false;
      if (observer) observer.takeRecords(); // 自分の書き換えは無視する
    }
  }

  function start() {
    document.documentElement.lang = lang;
    fillSelect();
    if (!pack) return;
    if (pack.title) document.title = pack.title;
    busy = true;
    walk(document.body);
    busy = false;
    observer = new MutationObserver(onMutations);
    observer.observe(document.body, {
      subtree: true, childList: true, characterData: true,
      attributes: true, attributeFilter: ATTRS
    });
  }

  // 設定画面の言語選択を、読み込まれた言語ファイルから組み立てる
  function fillSelect() {
    var sel = document.getElementById("lang-select");
    if (!sel) return;
    sel.replaceChildren();
    window.__i18n.list().forEach(function (e) {
      var o = document.createElement("option");
      o.value = e[0];
      o.textContent = e[1] === null ? "自動" : e[1];
      sel.appendChild(o);
    });
    sel.value = pref;
  }

  // 公開API
  window.__i18n = {
    lang: function () { return lang; },
    pref: function () { return pref; },
    locale: function () { return pack ? pack.locale || lang : "ja-JP"; },
    list: function () { return [["auto", null], ["ja", "日本語"]].concat(Object.keys(LANGS).map(function (c) { return [c, LANGS[c].name || c]; })); },
    t: translate,
    set: function (p) {
      pref = p;
      try { localStorage.setItem(LANG_KEY, p); } catch (e) {}
      location.reload(); // 日付の書式なども含めて確実に切り替えるため再読み込みする
    }
  };
  window.t = translate;

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
  else start();
})();
