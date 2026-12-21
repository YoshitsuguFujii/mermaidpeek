# mermaidpeek

Mermaid の図を、ターミナルからすぐ開ける macOS 向けのビューアーです。
図の描画は [merman](https://github.com/Latias94/merman)（Rust 製の Mermaid 実装）をライブラリとして組み込んでいるので、
ブラウザー、Node.js、外部の描画コマンド、ネットワーク接続、常駐プロセスは使いません。

## 使い方

```sh
mermaidpeek diagram.mmd                 # 通常表示
mermaidpeek --transient diagram.mmd     # 一時表示（ESC かウィンドウの外のクリックで閉じる）
mermaidpeek notes.md:42                 # notes.md の 42 行目を含む ```mermaid ブロック
mermaidpeek --index 2 notes.md          # notes.md の 2 番目の図
mermaidpeek --list notes.md             # 図の一覧: 番号<TAB>開始行-終了行<TAB>種類
pbpaste | mermaidpeek --transient       # 標準入力（Mermaid でも Markdown でもよい）
mermaidpeek --check notes.md:42         # ウィンドウを開かずに描けるか確かめる
```

### 表示モード

| | 通常表示（既定） | 一時表示（`--transient`） |
| --- | --- | --- |
| ウィンドウ | タイトルバー付きの普通のウィンドウ、Dock にアイコンが出る | タイトルバーの無い最前面のウィンドウ、Dock に出ない |
| 閉じ方 | 閉じるボタン、Cmd+W、Cmd+Q | 左に加えて ESC、ウィンドウの外のクリック |
| 図の大きさ | ウィンドウに合わせて拡大・縮小する | 図に合わせた大きさで開く（画面より大きい図は縮小） |
| 閉じた後 | そのまま | ESC などで閉じたときは、起動前に前面にあったアプリ（ターミナルなど）に戻る |

どちらのモードでも、コマンドはウィンドウを閉じるまで戻りません。

macOS では、ウィンドウを閉じた後に入力メソッドが標準エラーへ
`error messaging the mach port for IMKCFRunLoopWakeUpReliable` という行を書くことがあります。
動作には影響しないので、mermaidpeek はこの行だけを取り除き、ほかの出力はそのまま出します。

### 表示する図の指定

複数の AI セッションを並行して使っても取り違えないよう、「最後に描いた図」のような
共有の状態は持ちません。表示する図は呼び出しごとに次のどれかで指定します。

- ファイル（`.mmd` / `.mermaid` は全体が 1 つの図、`.md` などは ```` ```mermaid ```` ブロック）
- `FILE:LINE` または `--line LINE`: その行を含む図。ターミナルや AI の出力に出る「ファイル:行」をそのまま渡せる
- `--index N`: N 番目の図
- 標準入力: 呼び出し側が図そのものを渡す

Markdown に図が複数あるのに指定が無いときは、表示せずに一覧を出して終了します（終了コード 2）。

### 終了コード

| コード | 意味 |
| --- | --- |
| 0 | 表示して閉じた、または `--check` / `--list` が成功した |
| 1 | 読み込みや描画に失敗した（構文エラー、`--check` でフォントに無い文字があった など） |
| 2 | 使い方の誤り、図が見つからない、どの図か決まらない |

### フォント

文字幅の計測と描画に同じフォントを使います。既定は macOS ならヒラギノ角ゴシック W3 で、
漢字を日本語の字形で描くため言語は `ja` にしています。`--font PATH`（複数可）と `--lang TAG` で変えられます。

## ビルド

Rust 1.95 以上が必要です。

```sh
cargo build --release
./target/release/mermaidpeek --help
```

### macOS のアプリとして入れる

`cargo build` で作った素の実行ファイルは、macOS からはバンドル ID の無いアプリに見えます。
そのため AeroSpace などからアプリを指定できず、アプリ切り替え（Cmd+Tab）には汎用の「exec」アイコンで出ます。
`.app` にまとめると、バンドル ID `com.yoshitsugufujii.mermaidpeek` を持つアプリになります。

```sh
scripts/bundle-macos.sh --install ~/bin   # target/release/mermaidpeek.app を作り、~/bin/mermaidpeek を置く
```

`~/bin/mermaidpeek` は `.app` の中の実行ファイルを呼ぶだけのスクリプトなので、CLI としての使い方は変わりません。
通常表示は Dock とアプリ切り替えに出て、一時表示はどちらの入れ方でも出ません。

アイコンは `assets/icon.svg` から作った `assets/mermaidpeek.icns` です。
`.app` に入れたときはこのファイルを使い、素の実行ファイルのときは起動時に同じアイコンを設定します。
SVG を変えたら `python3 scripts/make-icon.py` で作り直します（`cargo install resvg` が必要）。

AeroSpace で通常表示のウィンドウを浮かせる設定の例:

```toml
[[on-window-detected]]
if = 'test %{app-bundle-id} = com.yoshitsugufujii.mermaidpeek'   # .app にしたとき
# if = 'test %{app-name} = mermaidpeek'                          # 素の実行ファイルのとき
run = 'layout floating'
```

## ライセンス

mermaidpeek は MIT ライセンスです（[LICENSE](LICENSE)）。

### 依存ライブラリのライセンス表示（バイナリを配布するとき）

配布するバイナリには、依存クレートのライセンス表示を同梱します。
[THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) がその一覧で、次の 2 つをまとめています。

- macOS 向けビルドにリンクされる全クレート（2026-12-21 時点で 211 個）のライセンス本文と、各クレートの入手先（`cargo-about` で生成）
- merman のクレートが同梱している表示（Mermaid、d3、Rough.js などから翻訳・複製したコードのライセンス）

依存を変えたら作り直してコミットします。

```sh
cargo install cargo-about --locked --features cli
./scripts/third-party-licenses.sh
```

配布するときの方針:

- `LICENSE` と `THIRD_PARTY_LICENSES.md` をバイナリと一緒に配る（アーカイブや `.app` の Resources に入れる）
- 依存に GPL・LGPL・AGPL・EPL のものはない。`about.toml` の許可リストに無いライセンスの依存が入ると、生成が失敗して気づける
- MPL-2.0 の 3 クレート（`cssparser`、`cssparser-macros`、`dtoa-short`）は改変せずに使う。ソースの入手先は一覧に書いてある。改変する場合は、そのファイルのソースを MPL-2.0 で公開する必要がある
- merman の EPL-2.0 の ELK レイアウト（`layout-elk` / `layout-mermaid-legacy`）は有効にしない
- フォントは同梱しない。ヒラギノなどは実行時に利用者の Mac にあるものを読むだけなので、再配布にあたらない。merman の `bundled-fonts` も有効にしていない。将来フォントを同梱する場合は、Noto Sans JP（SIL OFL 1.1）のように再配布できるものを選び、その条文も同梱する
