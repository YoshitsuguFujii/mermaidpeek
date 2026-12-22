# mermaidpeek

Mermaid の図を、ターミナルからすぐ開ける macOS 向けのビューアーです。
図の描画は [merman](https://github.com/Latias94/merman)（Rust 製の Mermaid 実装）をライブラリとして組み込んでいるので、
ブラウザー、Node.js、外部の描画コマンド、ネットワーク接続、常駐プロセスは使いません。

## 使い方

```sh
mermaidpeek diagram.mmd                 # 通常表示
mermaidpeek --transient diagram.mmd     # 一時表示
mermaidpeek notes.md:42                 # notes.md の 42 行目を含む ```mermaid ブロック
mermaidpeek --index 2 notes.md          # notes.md の 2 番目の図
mermaidpeek --list notes.md             # 図の一覧（書式は --help）
pbpaste | mermaidpeek --transient       # 標準入力（Mermaid か、コードブロックのある Markdown）
mermaidpeek --check notes.md:42         # ウィンドウを開かずに描けるか確かめる
```

### 表示モード

| | 通常表示（既定） | 一時表示（`--transient`） |
| --- | --- | --- |
| ウィンドウ | タイトルバー付きの普通のウィンドウ。Dock とアプリ切り替えに出る | タイトルバーの目立たない最前面のウィンドウ。Dock とアプリ切り替えに出ない |
| 閉じ方 | 閉じるボタン、Cmd+W / Ctrl+W、Cmd+Q / Ctrl+Q | ESC、ウィンドウの外のクリック、Cmd+W / Ctrl+W、Cmd+Q / Ctrl+Q（閉じるボタンは無い） |
| 図の大きさ | ウィンドウに合わせて拡大・縮小する | 図に合わせた大きさで開く（画面より大きい図は縮小） |
| 閉じた後 | そのまま | ESC などで閉じたときは、起動前に前面にあったアプリ（ターミナルなど）に戻る |

どちらのモードでも、コマンドはウィンドウを閉じるまで戻りません。

### 拡大・縮小と表示範囲の移動

どちらのモードでも使えます。

| 操作 | 機能 |
| --- | --- |
| Cmd + +（Cmd + =、JIS 配列では Cmd + ; でも可） | 拡大 |
| Cmd + - | 縮小 |
| Cmd + 0 | ウィンドウに合わせる（一時表示では等倍より大きくしない） |
| ドラッグ、スクロール | 表示範囲の移動（図がウィンドウより大きいとき） |
| トラックパッドのピンチ | ポインターの位置を中心に拡大・縮小 |

Ctrl でも Cmd と同じように操作できます。拡大するとその倍率で描き直しますが、描く画像の大きさに上限があるので、大きな図を大きく拡大すると粗くなります。

### 表示する図の指定

複数の AI セッションを並行して使っても取り違えないよう、「最後に描いた図」のような
共有の状態は持ちません。表示する図は呼び出しごとに、ファイル、`FILE:LINE`、`--line`、`--index`、
標準入力のどれかで指定します（詳しくは `--help`）。`FILE:LINE` には、ターミナルや AI の出力に出る
「ファイル:行」をそのまま渡せます。

Markdown に図が複数あるのに指定が無いときは、表示せずに一覧を出して終了します。
引用（`>`）の中や、リストの中で 4 文字以上字下げした ```` ```mermaid ```` ブロックは見つけません。
HTML コメント（`<!--` 〜 `-->`）の中のブロックは、図として扱いません。CommonMark と同じく、コメントは
`-->` を含む最初の行で終わるので、矢印 `-->` のある図をコメントにすると、その行より後はコメントになりません。

標準入力など拡張子の無い入力は、コードブロックが 1 つも無ければ全体を Mermaid として扱います。
図の無い Markdown をそのまま渡すと、図が無いとは判定されず、描画のエラー（終了コード 1）になります。
Markdown として読ませたいときは `--format markdown` を付けます。

### 終了コード

| コード | 意味 |
| --- | --- |
| 0 | 表示して閉じた、または `--check` / `--list` が成功した |
| 1 | 入力を読めない、描けない（ファイルが無い、構文エラー、`--check` でフォントに無い文字があった など） |
| 2 | 使い方の誤り（引数の組み合わせ、入力が無い）、図が見つからない、どの図か決まらない |

### フォント

既定は OS の日本語フォントです。`--font PATH`（複数可）と `--lang TAG` で変えられます（既定値は `--help`）。

## Claude Code と herdr からの利用

[herdr](https://herdr.dev) の中で動かしている Claude Code の返答に Mermaid の図があると、返答の後に
`📊 図1を開く（Ctrl+クリック） graph TD` のようなリンクが図ごとに出ます。Ctrl+クリックすると、その図が一時表示で開きます。
対象はターンの最後の返答だけで、途中の文章（ツールを実行する前の説明など）の図にはリンクが付きません。

Claude Code のフックと herdr のプラグインの組み合わせで動きます（`integrations/claude-code/`、herdr 0.9.5 以降、macOS）。
どちらも `/usr/bin/python3` で動くので、Xcode か Command Line Tools が要ります。

### 設定

1. mermaidpeek を `.app` にまとめ、`~/Applications` に置きます。

   ```sh
   scripts/bundle-macos.sh
   mkdir -p ~/Applications
   ditto target/release/mermaidpeek.app ~/Applications/mermaidpeek.app
   ```

2. フックとプラグインのスクリプトを、作業ツリーの外に置きます。作業ツリーのものを直接指すと、スクリプトの無いブランチに切り替えたときに、すべてのセッションのフックが失敗します。

   ```sh
   mkdir -p ~/.local/share/mermaidpeek
   ditto integrations/claude-code ~/.local/share/mermaidpeek/claude-code
   ```

3. `~/.claude/settings.json` に `Stop` フックを足します。`/Users/you` は自分のホームディレクトリに変えてください。
   末尾の `|| exit 1` は外さないでください。スクリプトが見つからないときの終了コード 2 は、`Stop` フックでは「止まらずに続ける」という指示になります。

   ```json
   {
     "hooks": {
       "Stop": [
         {
           "hooks": [
             {
               "type": "command",
               "command": "/usr/bin/python3 -E '/Users/you/.local/share/mermaidpeek/claude-code/stop_hook.py' --mermaidpeek '/Users/you/Applications/mermaidpeek.app/Contents/MacOS/mermaidpeek' || exit 1",
               "timeout": 10
             }
           ]
         }
       ]
     }
   }
   ```

4. herdr にプラグインを登録し、設定ファイルの置き場所を調べます。

   ```sh
   herdr plugin link ~/.local/share/mermaidpeek/claude-code
   herdr plugin config-dir mermaidpeek.claude-code
   ```

5. 表示されたディレクトリに `config.json` を作り、mermaidpeek の絶対パスを書きます。

   ```json
   { "mermaidpeek": "/Users/you/Applications/mermaidpeek.app/Contents/MacOS/mermaidpeek" }
   ```

6. 図を開けない理由を見られるように、herdr の `config.toml` で通知を有効にします（既定では無効です。すでに設定していれば不要です）。

   ```toml
   [ui.toast]
   delivery = "herdr"
   ```

mermaidpeek を更新したときは、1 と 2 をやり直します。動作は Claude Code 2.1.355 で確かめています。

リンクを作れないときは Claude Code の画面に、図を開けないときは herdr の通知に理由が出ます。

### 保存する内容と期間

図のコードブロックだけを `~/.cache/mermaidpeek/<セッション ID>/` に保存します（自分だけが読める権限で作ります）。返答のほかの文章は保存しません。
herdr のペインで `claude -p` を動かしたときのように、リンクが画面に出ない返答の図も保存します。
14 日を過ぎた図は、その後の保存のときに消え、リンクからも開けなくなります。同じセッションで同じ図がもう一度出ると、そこから 14 日を数え直します。

### 連携を外す

フックを先に外してください。スクリプトを先に消すと、すべてのセッションでフックのエラーが出ます。

1. `~/.claude/settings.json` から、上の `Stop` フックを消します。
2. `herdr plugin config-dir mermaidpeek.claude-code` で表示されるディレクトリの `config.json` を消します。
3. `herdr plugin unlink mermaidpeek.claude-code` で、プラグインの登録を外します。
4. スクリプトと保存した図を消します: `rm -r ~/.local/share/mermaidpeek/claude-code ~/.cache/mermaidpeek`
5. mermaidpeek をほかで使っていなければ `~/Applications/mermaidpeek.app` を消し、この連携のために通知を有効にしたなら `[ui.toast]` の設定も戻します。

## ビルド

```sh
cargo build --release
./target/release/mermaidpeek --help
```

テストは次のとおりです。連携のテスト（`integrations/`）は、ビルドした mermaidpeek を使います。

```sh
cargo test
/usr/bin/python3 -m unittest discover -s integrations/claude-code/tests
```

### macOS のアプリとして入れる

AeroSpace などからアプリとして指定するには、`.app` にまとめてバンドル ID を持たせます（使い方は `scripts/bundle-macos.sh` の先頭）。

```sh
scripts/bundle-macos.sh --install ~/bin
```

アイコンを作り直すときは `scripts/make-icon.py` を使います。

AeroSpace で通常表示のウィンドウを浮かせる設定の例:

```toml
# 素の実行ファイルのとき（アプリ名で判定）
[[on-window-detected]]
if.app-name-regex-substring = 'mermaidpeek'
run = 'layout floating'

# .app にしたとき（バンドル ID で判定）
[[on-window-detected]]
if.app-id = 'com.yoshitsugufujii.mermaidpeek'
run = 'layout floating'
```

## ライセンス

mermaidpeek は MIT ライセンスです（[LICENSE](LICENSE)）。

### 依存ライブラリのライセンス表示（バイナリを配布するとき）

配布するバイナリには、依存クレートのライセンス表示 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) を同梱します。
`scripts/third-party-licenses.sh` で作り、依存を変えたら作り直してコミットします。

生成には cargo-about と python3 を使います。スクリプトはネットワークを使わないので、先に `cargo fetch` かビルドで依存を取ってきておきます。

```sh
cargo install cargo-about --locked --features cli
./scripts/third-party-licenses.sh
```

配布するときの方針:

- バイナリを単体やアーカイブで配るときは、`LICENSE` と `THIRD_PARTY_LICENSES.md` を一緒に入れる（`scripts/bundle-macos.sh` で作る `.app` には入っている）
- `about.toml` の許可リストにコピーレフトのライセンス（GPL・LGPL・AGPL・EPL）は入れない。許可リストに無いライセンスの依存が入ると、生成が失敗して気づける
- MPL-2.0 のクレートは改変せずに使う。改変する場合は、そのファイルのソースを MPL-2.0 で公開する必要がある
- merman の EPL-2.0 の ELK レイアウト（`layout-elk` / `layout-mermaid-legacy`）は有効にしない
- フォントは同梱しない。ヒラギノなどは実行時に利用者の Mac にあるものを読むだけなので、再配布にあたらない。merman の `bundled-fonts` は有効にしない。将来フォントを同梱する場合は、Noto Sans JP（SIL OFL 1.1）のように再配布できるものを選び、その条文も同梱する
