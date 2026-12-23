# mermaidpeek

[English](README.md)

Mermaid の図を、ターミナルからすぐ開ける macOS 向けのビューアーです。
Claude Code などの AI から利用する前提で作りました。AI の返答に出てきた図を、その場で確かめられます。

描画には [merman](https://github.com/Latias94/merman)（Rust 製の Mermaid 実装）を使います。ブラウザーやネットワーク接続は要りません。

## インストール

Apple シリコンの Mac では、次を実行します。更新するときも同じです。

```sh
curl -fsSL https://github.com/YoshitsuguFujii/mermaidpeek/releases/latest/download/install.sh | bash
```

`~/Applications/mermaidpeek.app` と、[Claude Code・herdr との連携](#claude-code-と-herdr-からの利用)に使うスクリプトが入ります。

`mermaidpeek` コマンドとして使うには、`~/.zshrc` に次を足します。

```sh
export PATH="$HOME/Applications/mermaidpeek.app/Contents/MacOS:$PATH"
```

Intel の Mac では、リポジトリでビルドして入れます（Rust が必要です）。

```sh
scripts/package-release.sh
scripts/install.sh "target/release/mermaidpeek-macos-$(uname -m).zip"
```

アプリは Apple の公証を受けていないので、macOS の設定によっては起動を止められることがあります。

## 使い方

```sh
mermaidpeek diagram.mmd                 # 通常のウィンドウで開く
mermaidpeek --transient diagram.mmd     # 一時表示。ESC かウィンドウの外のクリックで閉じる
mermaidpeek notes.md:42                 # notes.md の 42 行目を含む図
mermaidpeek --index 2 notes.md          # notes.md の 2 番目の図
mermaidpeek --list notes.md             # 図の一覧
pbpaste | mermaidpeek                   # 標準入力
mermaidpeek --check notes.md:42         # ウィンドウを開かずに、描けるか確かめる
```

コマンドは、ウィンドウを閉じるまで戻りません。ほかのオプションは `mermaidpeek --help` で確かめられます。

| 操作 | 機能 |
| --- | --- |
| Cmd + + / Cmd + - / Cmd + スクロール / ピンチ | 拡大・縮小 |
| Cmd + 0 | ウィンドウに合わせる |
| ドラッグ、スクロール | 表示範囲の移動 |
| Cmd + W | 閉じる |

Cmd + スクロールのほかは、Cmd の代わりに Ctrl も使えます。

| 終了コード | 意味 |
| --- | --- |
| 0 | 成功 |
| 1 | 入力を読めない、図を描けない |
| 2 | 引数の誤り、図が見つからない、どの図か決まらない |

## Claude Code と herdr からの利用

[herdr](https://herdr.dev) の中で動かす Claude Code の返答から、図を直接開けます。

1. 返答に Mermaid の図があると、Claude Code の `Stop` フックが `📊 図1を開く（Ctrl+クリック） graph TD` のようなリンクを出します。
2. リンクを Ctrl+クリックすると、herdr のプラグインが図を一時表示で開きます。

リンクが付くのは、ターンの最後の返答にある図だけです。

### 設定

herdr 0.9.5 以降と、Xcode か Command Line Tools が必要です。

1. herdr を起動した状態で、[インストール](#インストール)のコマンドを実行します。herdr のプラグインも登録されます。
2. 最後に表示されるフックの設定を、`~/.claude/settings.json` に足します。末尾の `|| exit 1` は外さないでください。外すと、スクリプトが見つからないときに Claude Code が止まらなくなります。
3. 図を開けない理由を通知で見られるように、herdr の `config.toml` に次を足します。

   ```toml
   [ui.toast]
   delivery = "herdr"
   ```

図は `~/.cache/mermaidpeek/` に保存します。14 日を過ぎた図は、次に図を保存するときに消えます。

### 連携を外す

1. `~/.claude/settings.json` から `Stop` フックを消します。スクリプトを先に消すと、すべてのセッションでフックのエラーが出ます。
2. 次を実行します。

   ```sh
   rm -r "$(herdr plugin config-dir mermaidpeek.claude-code)"
   herdr plugin unlink mermaidpeek.claude-code
   rm -r ~/.local/share/mermaidpeek ~/.cache/mermaidpeek
   ```

## 開発

```sh
cargo build --release
cargo test
/usr/bin/python3 -m unittest discover -s integrations/claude-code/tests   # ビルドした mermaidpeek を使う
/usr/bin/python3 -m unittest discover -s scripts/tests
```

新しい版を配るときは、`Cargo.toml` の版を上げてコミットし、同じ版のタグ（`v0.1.0` の形）を push します。
GitHub Actions が Releases に下書きを作るので、中身を確かめて公開します。

## ライセンス

mermaidpeek は [MIT ライセンス](LICENSE)です。依存ライブラリのライセンス表示は [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) にあります。

依存を変えたら、ライセンス表示を作り直してコミットします。

```sh
cargo install cargo-about --locked --features cli
cargo fetch
scripts/third-party-licenses.sh
```
