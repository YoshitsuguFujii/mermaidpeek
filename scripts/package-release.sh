#!/usr/bin/env bash
# 配布用の zip を target/release/mermaidpeek-macos-<arm64 か x86_64>.zip に作る。中身は scripts/install.sh が配置する。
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
echo "packaged $out/$zip"
