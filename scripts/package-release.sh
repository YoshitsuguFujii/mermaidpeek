#!/usr/bin/env bash
# 配布するファイルを target/release/ に作る。
#   mermaidpeek-macos-<arm64 か x86_64>.zip（と .sha256）: scripts/install.sh が配置する中身
#   install.sh: 同じ版の zip を取るように、版を埋め込んだ scripts/install.sh の写し
set -euo pipefail

zip="mermaidpeek-macos-$(uname -m).zip"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/target/release"

"$root/scripts/bundle-macos.sh"

staging="$(mktemp -d)"
trap 'rm -rf "$staging"' EXIT
mkdir "$staging/mermaidpeek"
ditto "$out/mermaidpeek.app" "$staging/mermaidpeek/mermaidpeek.app"
ditto "$root/integrations/claude-code" "$staging/mermaidpeek/claude-code"
rm -r "$staging/mermaidpeek/claude-code/tests"
cp "$root/LICENSE" "$staging/mermaidpeek/"

rm -f "$out/$zip"
ditto -c -k --norsrc --noextattr --noacl --keepParent "$staging/mermaidpeek" "$out/$zip"
(cd "$out" && shasum -a 256 "$zip" >"$zip.sha256")

version="$(cd "$root" && cargo pkgid --offline | sed 's/.*[#@]//')"
sed "s|^release=latest/download\$|release=download/v$version|" "$root/scripts/install.sh" >"$out/install.sh"
grep -qx "release=download/v$version" "$out/install.sh"
echo "packaged $out/$zip"
