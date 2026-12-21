#!/usr/bin/env bash
# mermaidpeek を macOS のアプリ（.app）にまとめる。
#
# 素の実行ファイルのままだと macOS はバンドル ID を持たないアプリとして扱い、
# AeroSpace などのウィンドウマネージャーからアプリを指定できず、アプリ切り替えには
# 汎用の「exec」アイコンで出る。.app に入れて Info.plist を持たせるとこれが解消する。
#
# 使い方:
#   scripts/bundle-macos.sh                     # target/release/mermaidpeek.app を作る
#   scripts/bundle-macos.sh --install ~/bin     # 加えて ~/bin/mermaidpeek（.app の中を呼ぶスクリプト）を置く
#
# CLI としての使い方は変わらない。呼び出し用のスクリプトは .app の中の実行ファイルを
# exec するだけなので、引数・標準入力・終了コードはそのまま渡る。
set -euo pipefail

BUNDLE_ID="com.yoshitsugufujii.mermaidpeek"

root="$(cd "$(dirname "$0")/.." && pwd)"
install_dir=""
while [ $# -gt 0 ]; do
    case "$1" in
    --install)
        install_dir="${2:?--install needs a directory}"
        shift 2
        ;;
    *)
        echo "unknown argument: $1" >&2
        exit 2
        ;;
    esac
done

cd "$root"
cargo build --release --locked
version="$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["packages"][0]["version"])')"

app="$root/target/release/mermaidpeek.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$root/target/release/mermaidpeek" "$app/Contents/MacOS/mermaidpeek"
cp "$root/LICENSE" "$root/THIRD_PARTY_LICENSES.md" "$root/assets/mermaidpeek.icns" "$app/Contents/Resources/"
cat >"$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key>
    <string>${BUNDLE_ID}</string>
    <key>CFBundleName</key>
    <string>mermaidpeek</string>
    <key>CFBundleDisplayName</key>
    <string>mermaidpeek</string>
    <key>CFBundleExecutable</key>
    <string>mermaidpeek</string>
    <key>CFBundleIconFile</key>
    <string>mermaidpeek</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${version}</string>
    <key>CFBundleVersion</key>
    <string>${version}</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist" >/dev/null
# 署名が無いと、移動したときなどに起動を止められることがあるので、手元用にアドホック署名する。
codesign --force --sign - "$app" >/dev/null 2>&1 || echo "warning: codesign failed; the app is unsigned" >&2
echo "built $app"

if [ -n "$install_dir" ]; then
    mkdir -p "$install_dir"
    wrapper="$install_dir/mermaidpeek"
    cat >"$wrapper" <<WRAPPER
#!/bin/sh
exec "$app/Contents/MacOS/mermaidpeek" "\$@"
WRAPPER
    chmod +x "$wrapper"
    echo "installed $wrapper"
fi
