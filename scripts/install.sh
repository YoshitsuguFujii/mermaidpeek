#!/usr/bin/env bash
# mermaidpeek と、Claude Code・herdr との連携を配置する。もう一度実行すると新しい版に置き換える。
#
#   curl -fsSL https://github.com/YoshitsuguFujii/mermaidpeek/releases/latest/download/install.sh | bash
#   scripts/install.sh <zip>   # scripts/package-release.sh で作った zip を使う
#
# ~/.claude/settings.json は書き換えず、足す内容を表示する。
set -euo pipefail

download="https://github.com/YoshitsuguFujii/mermaidpeek/releases/latest/download"
app="$HOME/Applications/mermaidpeek.app"
integration="$HOME/.local/share/mermaidpeek/claude-code"
settings="$HOME/.claude/settings.json"

# 関数にまとめて最後に呼ぶ。curl が途中で切れたときに、届いた分だけが実行されるのを防ぐ。
main() {
    work="$(mktemp -d)"
    trap 'rm -rf "$work"' EXIT
    if [ $# -gt 0 ]; then
        ditto -x -k "$1" "$work"
    else
        fetch
    fi
    "$work/mermaidpeek/mermaidpeek.app/Contents/MacOS/mermaidpeek" --version

    replace "$work/mermaidpeek/mermaidpeek.app" "$app"
    replace "$work/mermaidpeek/claude-code" "$integration"
    set_up_herdr
    show_hook
}

fetch() {
    # uname -m は、Rosetta で動くシェルでは Apple シリコンでも x86_64 になる。
    if [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" != 1 ]; then
        echo "ビルド済みのアプリは Apple シリコンの Mac 用だけです。" >&2
        echo "ほかの Mac では、リポジトリで scripts/package-release.sh を実行し、できた zip を scripts/install.sh に渡してください。" >&2
        exit 1
    fi
    local zip=mermaidpeek-macos-arm64.zip
    echo "ダウンロードしています: $download/$zip"
    curl -fsSL -o "$work/$zip" "$download/$zip"
    curl -fsSL -o "$work/$zip.sha256" "$download/$zip.sha256"
    (cd "$work" && shasum -a 256 --check --quiet "$zip.sha256")
    ditto -x -k "$work/$zip" "$work"
}

# 隣にコピーし終えてから入れ替える。コピーに失敗しても、動いている版が残る。
replace() {
    mkdir -p "$(dirname "$2")"
    rm -rf "$2.new"
    ditto "$1" "$2.new"
    rm -rf "$2"
    mv "$2.new" "$2"
    echo "配置しました: $2"
}

set_up_herdr() {
    if ! command -v herdr >/dev/null; then
        echo "herdr が見つからないので、プラグインは登録していません。herdr を入れてから、もう一度実行してください。"
        return
    fi
    local config
    if ! herdr plugin link "$integration" >/dev/null ||
        ! config="$(herdr plugin config-dir mermaidpeek.claude-code)"; then
        echo "herdr にプラグインを登録できませんでした。herdr を起動してから、もう一度実行してください。"
        return
    fi
    mkdir -p "$config"
    printf '{ "mermaidpeek": "%s" }\n' "$app/Contents/MacOS/mermaidpeek" >"$config/config.json"
    echo "herdr にプラグインを登録しました。"
}

show_hook() {
    if grep -qs 'mermaidpeek/claude-code/stop_hook.py' "$settings"; then
        echo "Claude Code のフックは設定済みです。"
        return
    fi
    cat <<'HOOK'

あと 1 つです。~/.claude/settings.json に次を足してください。
"Stop" がすでにあるときは、[ ] の中の 1 件だけを足します。

"hooks": {
  "Stop": [
    {
      "hooks": [
        {
          "type": "command",
          "command": "/usr/bin/python3 -E \"$HOME/.local/share/mermaidpeek/claude-code/stop_hook.py\" --mermaidpeek \"$HOME/Applications/mermaidpeek.app/Contents/MacOS/mermaidpeek\" || exit 1",
          "timeout": 10
        }
      ]
    }
  ]
}
HOOK
}

main "$@"
