#!/usr/bin/env python3
"""アイコンフォントを「画面で使っているものだけ」に絞って src/fonts/ に生成する。

使い方:
  mkdir /tmp/icons && cd /tmp/icons && npm i lucide-static simple-icons-font simple-icons
  ICON_SRC=/tmp/icons python3 tools/build_icons.py

src/index.html と src/main.js から `icon-名前`(Lucide) と `si-名前`(Simple Icons) を探して、
そのグリフだけを入れたフォント(woff2)とCSSを作る。アイコンを増やしたら再実行する。
必要: pip install fonttools brotli
ライセンス: Lucide = ISC / Simple Icons = CC0(ロゴ自体は各社の商標)。src/fonts/LICENSES.txt を参照。
"""
import json
import os
import re
import shutil
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "src"
OUT = SRC / "fonts"
NM = Path(os.environ.get("ICON_SRC", "")) / "node_modules"
if not NM.is_dir():
    sys.exit("ICON_SRC に npm i したフォルダを指定してください(上の使い方を参照)")

text = "".join((SRC / f).read_text(encoding="utf-8") for f in ("index.html", "main.js"))
lucide_used = sorted(set(re.findall(r"(?<![\w-])icon-([a-z0-9-]+)", text)))
si_used = sorted(set(re.findall(r"(?<![\w-])si-([a-z0-9]+)", text)))

# ---- Lucide: 名前 → コードポイント ----
lucide_css = (NM / "lucide-static/font/lucide.css").read_text()
lucide_map = {n: int(c, 16) for n, c in re.findall(r"\.icon-([a-z0-9-]+)::before \{ content: \"\\([0-9a-f]+)\"", lucide_css)}
missing = [n for n in lucide_used if n not in lucide_map]
if missing:
    sys.exit(f"Lucide に無いアイコン名: {missing}")

# ---- Simple Icons: 名前(スラッグ) → コードポイント、色 ----
si_font = TTFont(NM / "simple-icons-font/font/SimpleIcons.ttf")
si_by_name = {name: cp for cp, name in si_font.getBestCmap().items()}
hexes = {d["slug"]: d["hex"] for d in json.load(open(NM / "simple-icons/data/simple-icons.json"))}
missing = [n for n in si_used if n not in si_by_name]
if missing:
    sys.exit(f"Simple Icons に無いロゴ名: {missing}")


def make_subset(src_font: Path, codepoints, out: Path):
    opts = subset.Options()
    opts.flavor = "woff2"
    opts.layout_features = []
    # アイコンはCSSで文字コードを指定するので、置換(合字)などの表は不要。Lucideのこの表は読めないので捨てる
    opts.drop_tables = list(opts.drop_tables) + ["GSUB", "GPOS", "GDEF"]
    opts.name_IDs = [1, 2]
    opts.notdef_outline = True
    font = TTFont(src_font)
    s = subset.Subsetter(opts)
    s.populate(unicodes=sorted(codepoints))
    s.subset(font)
    font.flavor = "woff2"
    font.save(out)


OUT.mkdir(parents=True, exist_ok=True)
make_subset(NM / "lucide-static/font/lucide.ttf", [lucide_map[n] for n in lucide_used], OUT / "lucide.woff2")
make_subset(NM / "simple-icons-font/font/SimpleIcons.ttf", [si_by_name[n] for n in si_used], OUT / "simple-icons.woff2")

css = [
    "/* 自動生成: tools/build_icons.py(手で編集しない) */",
    '@font-face { font-family: "lucide"; src: url("lucide.woff2") format("woff2"); font-display: block; }',
    '@font-face { font-family: "simple-icons"; src: url("simple-icons.woff2") format("woff2"); font-display: block; }',
    '[class^="icon-"]::before, [class*=" icon-"]::before { font-family: "lucide"; font-style: normal; font-weight: normal; line-height: 1; -webkit-font-smoothing: antialiased; }',
    '[class^="si-"]::before, [class*=" si-"]::before { font-family: "simple-icons"; font-style: normal; font-weight: normal; line-height: 1; -webkit-font-smoothing: antialiased; }',
]
for n in lucide_used:
    css.append(f'.icon-{n}::before {{ content: "\\{lucide_map[n]:x}"; }}')
for n in si_used:
    css.append(f'.si-{n}::before {{ content: "\\{si_by_name[n]:x}"; }}')
    if n in hexes:
        css.append(f".si-{n} {{ --brand: #{hexes[n]}; }}")
(OUT / "icons.css").write_text("\n".join(css) + "\n", encoding="utf-8")

shutil.copy(NM / "lucide-static/LICENSE", OUT / "LICENSE-lucide.txt")
shutil.copy(NM / "simple-icons-font/LICENSE.md", OUT / "LICENSE-simple-icons.md")
shutil.copy(NM / "simple-icons-font/DISCLAIMER.md", OUT / "DISCLAIMER-simple-icons.md")
print(f"Lucide {len(lucide_used)} 個 / Simple Icons {len(si_used)} 個 を生成しました")
for f in sorted(OUT.iterdir()):
    print(f"  {f.name}  {f.stat().st_size} bytes")
