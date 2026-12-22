//! コマンドライン引数と、入力の読み込み・図の選択。

use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::Parser;

use crate::render;
use crate::source::{self, Diagram, InputFormat, Selector};

/// Mermaid の図をウィンドウで表示する。
///
/// 例:
///   mermaidpeek diagram.mmd
///   mermaidpeek --transient notes.md:42      # notes.md の 42 行目を含む図を一時表示
///   mermaidpeek --index 2 notes.md           # 2 番目の図
///   pbpaste | mermaidpeek --transient        # 標準入力
///   mermaidpeek --list notes.md              # 図の一覧（番号・行範囲・説明）
#[derive(Debug, Parser)]
#[command(name = "mermaidpeek", version, verbatim_doc_comment)]
pub struct Args {
    /// Mermaid ファイル、Markdown ファイル、FILE:LINE、または標準入力を表す "-"。
    /// 省略時は、標準入力がパイプならそれを読む。
    pub input: Option<String>,

    /// 一時表示。ESC か、ほかのウィンドウへのフォーカスの移動（外側のクリックなど）で閉じる。
    #[arg(short, long)]
    pub transient: bool,

    /// 入力の N 番目（1 始まり）の図を表示する。
    #[arg(short = 'n', long, value_name = "N", conflicts_with = "line")]
    pub index: Option<usize>,

    /// この行を含む図を表示する（FILE:LINE と同じ）。
    #[arg(short, long, value_name = "LINE")]
    pub line: Option<usize>,

    /// 図の一覧を「番号<TAB>開始行-終了行<TAB>説明」で出して終わる。説明は図の最初の意味のある行。
    #[arg(long, conflicts_with_all = ["check", "transient", "index", "line", "title", "scale"])]
    pub list: bool,

    /// ウィンドウを開かずに描画だけ試す。フォントに無い文字があっても失敗にする。
    #[arg(long)]
    pub check: bool,

    /// 入力の形式。auto は拡張子で決め、拡張子が無いか知らないものなら、コードブロックが 1 つでもあれば
    /// Markdown、無ければ全体を Mermaid として扱う。
    #[arg(long, value_enum, default_value_t = InputFormat::Auto)]
    pub format: InputFormat,

    /// 使うフォントファイル（優先順、複数可）。省略時は OS の日本語フォントを使う。
    #[arg(long, value_name = "PATH")]
    pub font: Vec<PathBuf>,

    /// 字形を選ぶ言語（BCP 47）。
    #[arg(long, value_name = "TAG", default_value = render::DEFAULT_LANGUAGE)]
    pub lang: String,

    /// ウィンドウのタイトル。
    #[arg(long)]
    pub title: Option<String>,

    /// 描画の倍率。Retina の画面でくっきり見えるよう既定は 2。
    #[arg(long, default_value_t = 2.0, value_parser = parse_scale)]
    pub scale: f32,
}

fn parse_scale(s: &str) -> Result<f32, String> {
    let v: f32 = s.parse().map_err(|_| format!("not a number: {s}"))?;
    if (0.25..=8.0).contains(&v) {
        Ok(v)
    } else {
        Err("scale must be between 0.25 and 8".to_string())
    }
}

/// 使い方の誤り（引数の組み合わせ、入力が無い）。読み込みの失敗とは終了コードを分けるため型にする。
#[derive(Debug)]
pub struct UsageError(pub String);

impl std::fmt::Display for UsageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UsageError {}

/// 読み込んだ入力。
#[derive(Debug)]
pub struct Input {
    /// ファイルから読んだときのパス。標準入力なら None。
    pub path: Option<PathBuf>,
    pub diagrams: Vec<Diagram>,
    pub selector: Selector,
}

impl Input {
    /// ウィンドウタイトルなどに使う入力の名前。
    pub fn label(&self) -> String {
        match &self.path {
            Some(p) => p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string()),
            None => "stdin".to_string(),
        }
    }
}

/// 引数に従って入力を読み、図を取り出す。`stdin` はテストで差し替えるため引数で受け取る。
pub fn load_input(args: &Args, stdin: &mut dyn Read, stdin_is_terminal: bool) -> Result<Input> {
    let (path, line_from_path) = match args.input.as_deref() {
        None | Some("-") => (None, None),
        Some(arg) => {
            let (p, l) = source::split_path_line(arg, Path::exists);
            (Some(p), l)
        }
    };
    if line_from_path.is_some() && args.list {
        return Err(UsageError("FILE:LINE cannot be combined with --list".into()).into());
    }
    if line_from_path.is_some() && (args.line.is_some() || args.index.is_some()) {
        return Err(
            UsageError("FILE:LINE cannot be combined with --line or --index".into()).into(),
        );
    }

    let text = match &path {
        Some(p) => {
            std::fs::read_to_string(p).with_context(|| format!("failed to read {}", p.display()))?
        }
        None => {
            if args.input.is_none() && stdin_is_terminal {
                return Err(UsageError(
                    "no input: pass a file, or pipe a diagram into standard input (see --help)"
                        .into(),
                )
                .into());
            }
            let mut buf = String::new();
            stdin
                .read_to_string(&mut buf)
                .context("failed to read standard input")?;
            buf
        }
    };

    let format = source::resolve_format(args.format, path.as_deref(), &text);
    let diagrams = source::extract(&text, format);
    let selector = match (args.index, args.line.or(line_from_path)) {
        (Some(n), _) => Selector::Index(n),
        (None, Some(l)) => Selector::Line(l),
        (None, None) => Selector::Only,
    };
    Ok(Input {
        path,
        diagrams,
        selector,
    })
}

/// 標準入力が端末かどうか。
pub fn stdin_is_terminal() -> bool {
    std::io::stdin().is_terminal()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Args {
        let mut v = vec!["mermaidpeek"];
        v.extend_from_slice(list);
        Args::try_parse_from(v).unwrap()
    }

    #[test]
    fn default_is_normal_mode() {
        let a = args(&["a.mmd"]);
        assert!(!a.transient);
        assert_eq!(a.lang, "ja");
        assert_eq!(a.scale, 2.0);
    }

    #[test]
    fn index_and_line_conflict() {
        assert!(Args::try_parse_from(["mermaidpeek", "-n", "1", "-l", "3", "a.md"]).is_err());
        assert!(Args::try_parse_from(["mermaidpeek", "--scale", "0", "a.md"]).is_err());
    }

    #[test]
    fn scale_accepts_only_the_documented_range() {
        assert!(parse_scale("0.25").is_ok());
        assert!(parse_scale("8").is_ok());
        assert!(parse_scale("0.24").is_err());
        assert!(parse_scale("8.01").is_err());
        assert!(parse_scale("two").is_err());
    }

    #[test]
    fn list_conflicts_with_check_and_selectors() {
        for extra in [
            ["--check", "a.md"],
            ["-n", "2"],
            ["-l", "3"],
            ["--title", "x"],
            ["--scale", "3"],
            ["--transient", "a.md"],
        ] {
            let mut v = vec!["mermaidpeek", "--list"];
            v.extend_from_slice(&extra);
            assert!(Args::try_parse_from(v).is_err(), "{extra:?}");
        }
    }

    #[test]
    fn reads_stdin_when_piped() {
        let a = args(&["--transient"]);
        let mut stdin = "graph TD\nA-->B\n".as_bytes();
        let input = load_input(&a, &mut stdin, false).unwrap();
        assert_eq!(input.path, None);
        assert_eq!(input.diagrams.len(), 1);
        assert_eq!(input.selector, Selector::Only);
        assert_eq!(input.label(), "stdin");
    }

    #[test]
    fn refuses_terminal_stdin_without_input() {
        let a = args(&[]);
        let err = load_input(&a, &mut "".as_bytes(), true).unwrap_err();
        assert!(err.is::<UsageError>());
        assert!(err.to_string().contains("no input"));
    }

    #[test]
    fn dash_reads_stdin_even_from_terminal() {
        let a = args(&["-"]);
        let input = load_input(&a, &mut "graph TD".as_bytes(), true).unwrap();
        assert_eq!(input.diagrams.len(), 1);
    }

    #[test]
    fn markdown_on_stdin_with_index() {
        let a = args(&["-n", "2"]);
        let md = "```mermaid\ngraph TD\n```\n```mermaid\npie\n```\n";
        let input = load_input(&a, &mut md.as_bytes(), false).unwrap();
        assert_eq!(input.diagrams.len(), 2);
        assert_eq!(input.selector, Selector::Index(2));
    }

    #[test]
    fn line_option_selects_by_line() {
        let md = "```mermaid\ngraph TD\n```\n";
        let input = load_input(&args(&["-l", "2"]), &mut md.as_bytes(), false).unwrap();
        assert_eq!(input.selector, Selector::Line(2));
    }

    #[test]
    fn file_colon_line_selects_by_line() {
        let dir = std::env::temp_dir().join(format!("mermaidpeek-cli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("notes.md");
        std::fs::write(&file, "x\n```mermaid\ngraph TD\n```\n").unwrap();
        let arg = format!("{}:3", file.display());
        let input = load_input(&args(&[&arg]), &mut "".as_bytes(), true).unwrap();
        assert_eq!(input.path.as_deref(), Some(file.as_path()));
        assert_eq!(input.selector, Selector::Line(3));
        assert_eq!(input.label(), "notes.md");
        let err = load_input(&args(&["--list", &arg]), &mut "".as_bytes(), true).unwrap_err();
        assert!(err.is::<UsageError>(), "{err}");
        assert!(err.to_string().contains("cannot be combined with --list"));
        for extra in [["-n", "1"], ["-l", "3"]] {
            let err = load_input(&args(&[extra[0], extra[1], &arg]), &mut "".as_bytes(), true)
                .unwrap_err();
            assert!(err.is::<UsageError>(), "{err}");
            assert!(err.to_string().contains("cannot be combined"));
        }
        let missing = dir.join("missing.md");
        let err = load_input(
            &args(&[missing.to_str().unwrap()]),
            &mut "".as_bytes(),
            true,
        )
        .unwrap_err();
        assert!(
            !err.is::<UsageError>(),
            "a read failure is not a usage error"
        );
        std::fs::remove_file(&file).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
