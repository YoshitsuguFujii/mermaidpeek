#!/usr/bin/env bash
# mermaidpeek と、Claude Code・herdr との連携を配置する。もう一度実行すると新しい版に置き換える。
#
#   curl -fsSL https://github.com/YoshitsuguFujii/mermaidpeek/releases/latest/download/install.sh | bash
#   scripts/install.sh <zip>   # scripts/package-release.sh で作った zip を使う
#
# ~/.claude/settings.json は書き換えず、足す内容を表示する。
set -euo pipefail

# 配布する写しでは、scripts/package-release.sh がここに版を埋め込む。
# latest のままだと、ダウンロードの間に次の版が公開されたとき、違う版の zip と組み合わさる。
release=latest/download
download="https://github.com/YoshitsuguFujii/mermaidpeek/releases/$release"
app="$HOME/Applications/mermaidpeek.app"
integration="$HOME/.local/share/mermaidpeek/claude-code"
settings="$HOME/.claude/settings.json"
# 入れ替えの間だけ置く印。強制終了しても残るので、次の実行が途中だったと分かる。
swapping="$integration.swapping"

# 関数にまとめて最後に呼ぶ。curl が途中で切れたときに、届いた分だけが実行されるのを防ぐ。
main() {
    work="$(mktemp -d)"
    trap clean_up EXIT
    settle
    if [ $# -gt 0 ]; then
        ditto -x -k "$1" "$work"
    else
        fetch
    fi
    "$work/mermaidpeek/mermaidpeek.app/Contents/MacOS/mermaidpeek" --version

    prepare "$work/mermaidpeek/mermaidpeek.app" "$app"
    prepare "$work/mermaidpeek/claude-code" "$integration"
    touch "$swapping"
    swap "$app"
    swap "$integration"
    rm -f "$swapping"
    settle
    echo "配置しました: $app"
    echo "配置しました: $integration"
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

# アプリとスクリプトの版がずれないように、両方のコピーが済んでから入れ替える。
prepare() {
    mkdir -p "$(dirname "$2")"
    ditto "$1" "$2.new"
}

swap() {
    if [ -e "$1" ]; then
        mv "$1" "$1.old"
    fi
    mv "$1.new" "$1"
}

# 入れ替えの途中で終わっていたら両方を前の版に戻し、余ったものを消す。
# 印は両方を戻してから消す。戻している間に止まっても、次の実行が続きから戻せる。
settle() {
    local target
    if [ -e "$swapping" ]; then
        for target in "$app" "$integration"; do
            if [ -e "$target.old" ]; then
                rm -rf "$target.new"
                [ ! -e "$target" ] || mv "$target" "$target.new" || return
                mv "$target.old" "$target" || return
            fi
        done
        rm -f "$swapping" || return
    fi
    rm -rf "$app.old" "$app.new" "$integration.old" "$integration.new"
}

clean_up() {
    # 戻している間に Ctrl+C を重ねて押されても、最後まで進める。
    trap '' INT TERM HUP
    set +e
    settle
    rm -rf "$work"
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
    local json
    if ! json="$(/usr/bin/python3 -I -c 'import json, sys; print(json.dumps({"mermaidpeek": sys.argv[1]}))' \
        "$app/Contents/MacOS/mermaidpeek")"; then
        echo "/usr/bin/python3 が動きません。xcode-select --install を実行してから、もう一度実行してください。"
        return
    fi
    mkdir -p "$config"
    printf '%s\n' "$json" >"$config/config.json"
    echo "herdr にプラグインを登録しました。"
}

hook_is_set() {
    [ -e "$settings" ] && /usr/bin/python3 -I - "$settings" <<'PYTHON'
import json, sys

try:
    stop = json.load(open(sys.argv[1], encoding="utf-8"))["hooks"]["Stop"]
    commands = [str(hook.get("command")) for entry in stop for hook in entry["hooks"]]
except (OSError, ValueError, KeyError, TypeError, AttributeError):
    commands = []
sys.exit(not any("mermaidpeek/claude-code/stop_hook.py" in command for command in commands))
PYTHON
}

show_hook() {
    if hook_is_set; then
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
