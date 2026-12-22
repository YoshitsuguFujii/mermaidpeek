#!/usr/bin/env bash
# 配布物に同梱するサードパーティのライセンス表示を THIRD_PARTY_LICENSES.md に書き出す。
#
# 1. cargo-about で、macOS 向けビルドに入るクレートのライセンス本文を集める。
# 2. リンクされるクレートのうち THIRD_PARTY_NOTICES.md を同梱しているものについて、その表示と、
#    THIRD_PARTY_LICENSES/ があればその条文を後ろに付け足す
#    （merman のクレートが Mermaid、d3 などから翻訳・複製したコードの表示）。
#
# 依存を変えたら実行し直してコミットする（手順は README の「ライセンス」）。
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

# cargo metadata は使われない任意の依存も含めるので、実際にリンクされるクレートは cargo tree で決める。
# 対象のターゲットは about.toml の targets と同じにする。
linked="$(for target in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo tree --locked --offline -e normal --target "$target" --prefix none --format '{p}'
done | awk '{print $1 "\t" substr($2, 2)}' | LC_ALL=C sort -u)"

cargo metadata --locked --offline --format-version 1 |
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

echo "wrote $out"
