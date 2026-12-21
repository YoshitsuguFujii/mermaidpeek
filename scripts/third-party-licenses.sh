#!/usr/bin/env bash
# 配布物に同梱するサードパーティのライセンス表示を THIRD_PARTY_LICENSES.md に書き出す。
#
# 1. cargo-about で、macOS 向けビルドに入るクレートのライセンス本文を集める。
# 2. merman のクレートが同梱している THIRD_PARTY_NOTICES.md と THIRD_PARTY_LICENSES/ を
#    （Mermaid、d3 などから翻訳・複製したコードの表示）後ろに付け足す。
#
# 依存を変えたら実行し直してコミットする。必要なもの: cargo-about (cargo install cargo-about --features cli)
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/THIRD_PARTY_LICENSES.md"
cd "$root"

cargo about generate --locked --offline licenses/about.hbs -o "$out"

{
    echo
    echo "# Notices included in merman crates"
    echo
    echo "The merman crates translate or copy code from other projects. Their notices and"
    echo "license texts are reproduced below as shipped in each crate."
} >>"$out"

# cargo metadata は使われない任意の依存も含めるので、実際にリンクされるクレートは cargo tree で決める。
linked="$(cargo tree --locked --offline -e normal --target aarch64-apple-darwin --prefix none --format '{p}' |
    awk '{print $1 "\t" substr($2, 2)}' | LC_ALL=C sort -u)"

cargo metadata --locked --offline --format-version 1 --filter-platform aarch64-apple-darwin |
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
                    echo '```'
                done
            fi
        } >>"$out"
    done

echo "wrote $out"
