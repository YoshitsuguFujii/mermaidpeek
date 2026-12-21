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
| 閉じた後 | そのまま | ESC などで閉じたときは、起動前に前面にあったアプリ（ターミナルなど）に戻る |

どちらのモードでも、コマンドはウィンドウを閉じるまで戻りません。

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

## 依存ライブラリのライセンス（macOS 向けビルド、2026-12-21 時点）

依存は 234 クレートで、GPL・LGPL・AGPL・EPL のものはありません。

- MIT / Apache-2.0 / Zlib / BSD / Unicode-3.0 などの許容的なライセンスがほとんど
- MPL-2.0: `cssparser`、`cssparser-macros`、`dtoa-short`（ファイル単位のコピーレフト。改変せずに使う限り、このリポジトリのコードに義務は及ばない）
- merman 本体は MIT OR Apache-2.0。EPL-2.0 の ELK レイアウトは `layout-elk` / `layout-mermaid-legacy` を有効にしたときだけ入るので、ここでは使っていない

一覧は `cargo metadata --filter-platform aarch64-apple-darwin` で作れます。
