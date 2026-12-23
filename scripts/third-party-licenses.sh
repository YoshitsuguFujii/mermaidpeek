#!/usr/bin/env bash
# 配布物に同梱するサードパーティのライセンス表示を THIRD_PARTY_LICENSES.md に書き出す。
#
# 1. cargo-about で、macOS 向けビルドに入るクレートのライセンス本文を集める。
# 2. リンクされるクレートのうち THIRD_PARTY_NOTICES.md を同梱しているものについて、その表示と、
#    THIRD_PARTY_LICENSES/ があればその条文を後ろに付け足す
#    （merman のクレートが Mermaid、d3 などから翻訳・複製したコードの表示）。
#
# 依存を変えたら実行し直してコミットする（手順は README_jp.md の「ライセンス」）。
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/THIRD_PARTY_LICENSES.md"
cd "$root"

cargo about generate --locked --offline licenses/about.hbs -o "$out"

# about.toml の 2 つのターゲットで同じクレートが 2 回載ることがあるので、各「Used by」の重複行を除く。
python3 - "$out" <<'PY'
import sys
path = sys.argv[1]
out, seen = [], None
for line in open(path, encoding="utf-8").read().split("\n"):
    if line == "Used by:":
        seen = set()
    elif seen is not None and line.startswith("- "):
        if line in seen:
            continue
        seen.add(line)
    elif seen is not None and line.startswith("```"):
        seen = None
    out.append(line)
open(path, "w", encoding="utf-8").write("\n".join(out))
PY

{
    echo
    echo "# Notices included in dependency crates"
    echo
    echo "Some crates include material from other projects: translated or copied code, and fonts that"
    echo "only optional features embed (mermaidpeek does not enable them)."
    echo "Their notices and license texts are reproduced below as shipped in each crate."
} >>"$out"

# cargo metadata は使われない任意の依存も含めるので、載せるクレートは cargo tree の通常の依存で決める
# （ビルドのときだけ動く proc-macro も含むので、リンクされるものより少し広い）。
# 対象のターゲットは about.toml の targets から読む（macOS の python3 には tomllib が無いので行を読む）。
targets="$(python3 -c '
import re, sys
m = re.search(r"^targets\s*=\s*\[(.*?)\]", open("about.toml", encoding="utf-8").read(), re.M | re.S)
if not m:
    sys.exit("about.toml has no targets")
print(" ".join(re.findall(r"\"([^\"]+)\"", m.group(1))))
')"
linked="$(for target in $targets; do
    cargo tree --locked --offline -e normal --target "$target" --prefix none --format '{p}'
done | awk '{print $1 "\t" substr($2, 2)}' | LC_ALL=C sort -u)"

metadata="$(cargo metadata --locked --offline --format-version 1)"

printf '%s' "$metadata" |
    LINKED="$linked" python3 -c '
import json, sys, os
m = json.load(sys.stdin)
linked = {tuple(l.split("\t")) for l in os.environ["LINKED"].splitlines() if l}
for p in sorted(m["packages"], key=lambda p: p["name"]):
    if (p["name"], p["version"]) not in linked:
        continue
    d = os.path.dirname(p["manifest_path"])
    if os.path.isfile(os.path.join(d, "THIRD_PARTY_NOTICES.md")):
        print(p["name"], p["version"], d, sep="\t")
' |
    while IFS=$'\t' read -r name version dir; do
        {
            echo
            echo "## ${name} ${version}"
            echo
            # 見出しを 2 段下げて、この文書の中に収める。
            sed -e 's/^#/###/' "$dir/THIRD_PARTY_NOTICES.md"
            if [ -d "$dir/THIRD_PARTY_LICENSES" ]; then
                find "$dir/THIRD_PARTY_LICENSES" -type f | LC_ALL=C sort | while read -r f; do
                    echo
                    echo "#### ${f#"$dir"/}"
                    echo
                    echo '```text'
                    cat "$f"
                    # 末尾に改行の無いファイルでも、閉じる ``` を行頭に置く。
                    [ -n "$(tail -c 1 "$f")" ] && echo
                    echo '```'
                done
            fi
        } >>"$out"
    done

# cargo-about は、標準の条文と違うライセンスファイルを持つクレートに汎用の条文を当てることがあり、
# そのときクレートの著作権表示が載らない。リンクされるクレートのライセンスファイルのうち、
# 著作権の行がまだこの文書に無いものを、そのまま後ろに付け足す。
printf '%s' "$metadata" |
    LINKED="$linked" python3 -c '
import json, sys, os, re
out_path = sys.argv[1]
text = open(out_path, encoding="utf-8").read()
present = {line.strip() for line in text.splitlines()}
m = json.load(sys.stdin)
linked = {tuple(l.split("\t")) for l in os.environ["LINKED"].splitlines() if l}
name_re = re.compile(r"^(LICEN[CS]E|COPYING|NOTICE)", re.I)
# 「Copyright (c) 2020 名前」のような表示の行。条文の中の「copyright owner」などは数えない。
notice_re = re.compile(r"\bcopyright\s*(\(c\)|\u00a9|\d{4})", re.I)
sections = []
for p in sorted(m["packages"], key=lambda p: (p["name"], p["version"])):
    # mermaidpeek 自身（crates.io 以外）は LICENSE で配る。
    if (p["name"], p["version"]) not in linked or p["source"] is None:
        continue
    d = os.path.dirname(p["manifest_path"])
    files = [os.path.join(d, f) for f in sorted(os.listdir(d)) if name_re.match(f)]
    extra = os.path.join(d, ".licenses")
    if os.path.isdir(extra):
        files += [os.path.join(extra, f) for f in sorted(os.listdir(extra))]
    for f in files:
        if not os.path.isfile(f):
            continue
        body = open(f, encoding="utf-8", errors="replace").read()
        notices = [l.strip() for l in body.splitlines() if notice_re.search(l) and "[yyyy]" not in l]
        if any(n not in present for n in notices):
            sections.append((p["name"], p["version"], os.path.relpath(f, d), body))
if sections:
    with open(out_path, "a", encoding="utf-8") as out:
        out.write("\n# License files with copyright notices\n\n")
        out.write("License files of crates whose copyright notices do not appear in the texts above,\n")
        out.write("reproduced as shipped in each crate.\n")
        for name, version, rel, body in sections:
            out.write(f"\n## {name} {version}: {rel}\n\n```text\n{body}")
            if not body.endswith("\n"):
                out.write("\n")
            out.write("```\n")
' "$out"

echo "wrote $out"
