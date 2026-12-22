//! 入力テキストから Mermaid の図を取り出し、表示する 1 つを選ぶ。
//! 表示対象は「どのファイル（または標準入力）の、どの図か」を呼び出し側が明示する。

use std::fmt;
use std::path::{Path, PathBuf};

/// 入力の解釈方法。
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum InputFormat {
    /// 拡張子と中身から判断する。
    Auto,
    /// 入力全体を 1 つの Mermaid 図として扱う。
    Mermaid,
    /// Markdown の ```mermaid コードブロックを図として扱う。
    Markdown,
}

/// 入力から取り出した 1 つの図。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagram {
    /// 入力内での通し番号（1 始まり）。
    pub index: usize,
    /// 図が始まる行（Markdown ではコードフェンスの開始行。1 始まり）。
    pub start_line: usize,
    /// 図が終わる行（Markdown ではコードフェンスの終了行。閉じていなければ最終行）。
    pub end_line: usize,
    /// Mermaid のソース。
    pub source: String,
}

impl Diagram {
    /// `--list` の 1 行（改行なし）: 番号<TAB>開始行-終了行<TAB>説明。
    pub fn list_row(&self) -> String {
        format!(
            "{}\t{}-{}\t{}",
            self.index,
            self.start_line,
            self.end_line,
            self.summary()
        )
    }

    /// 一覧表示用の短い説明。最初の意味のある行（図の種類の宣言など）を返す。
    pub fn summary(&self) -> String {
        let mut in_front_matter = false;
        for (i, line) in self.source.lines().enumerate() {
            let t = line.trim();
            if i == 0 && t == "---" {
                in_front_matter = true;
                continue;
            }
            if in_front_matter {
                if t == "---" {
                    in_front_matter = false;
                }
                continue;
            }
            if t.is_empty() || t.starts_with("%%") {
                continue;
            }
            // 一覧は TAB 区切りなので、説明の TAB は空白にする。
            return truncate(&t.replace('\t', " "), 60);
        }
        "(empty)".to_string()
    }
}

/// UTF-8 の BOM を取り除く。残すと 1 行目のフェンスを見落とす。
fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    }
}

/// 表示する図の指定方法。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selector {
    /// 指定なし。図が 1 つだけのときに限り、それを選ぶ。
    Only,
    /// 通し番号（1 始まり）。
    Index(usize),
    /// この行を含む図。
    Line(usize),
}

/// 図を選べなかった理由。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectError {
    NoDiagram,
    Ambiguous(Vec<Diagram>),
    IndexOutOfRange { index: usize, count: usize },
    NoDiagramAtLine { line: usize, diagrams: Vec<Diagram> },
}

impl fmt::Display for SelectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SelectError::NoDiagram => write!(f, "no Mermaid diagram found in the input"),
            SelectError::Ambiguous(diagrams) => {
                writeln!(
                    f,
                    "the input has {} Mermaid diagrams; choose one with --index N or --line L (or FILE:LINE)",
                    diagrams.len()
                )?;
                write!(f, "{}", format_list(diagrams).trim_end())
            }
            SelectError::IndexOutOfRange { index, count } => {
                write!(
                    f,
                    "--index {index} is out of range: the input has {count} diagram(s)"
                )
            }
            SelectError::NoDiagramAtLine { line, diagrams } => {
                writeln!(f, "no Mermaid diagram contains line {line}")?;
                write!(f, "{}", format_list(diagrams).trim_end())
            }
        }
    }
}

impl std::error::Error for SelectError {}

/// `--list` と同じ形式の一覧。各行は「番号<TAB>開始行-終了行<TAB>説明」。
pub fn format_list(diagrams: &[Diagram]) -> String {
    diagrams.iter().map(|d| d.list_row() + "\n").collect()
}

/// 拡張子と中身から入力の形式を決める。
pub fn resolve_format(format: InputFormat, path: Option<&Path>, text: &str) -> InputFormat {
    if format != InputFormat::Auto {
        return format;
    }
    if let Some(ext) = path
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
    {
        match ext.as_str() {
            "md" | "markdown" | "mdx" | "mdown" | "mkd" => return InputFormat::Markdown,
            "mmd" | "mermaid" => return InputFormat::Mermaid,
            _ => {}
        }
    }
    // コードブロックが 1 つでもあれば Markdown とみなす。mermaid のブロックが無ければ「図が無い」になる。
    if strip_bom(text)
        .lines()
        .any(|line| parse_opening_fence(line).is_some())
    {
        InputFormat::Markdown
    } else {
        InputFormat::Mermaid
    }
}

/// 入力から図を取り出す。`format` は [`resolve_format`] で決めたもの（Auto 以外）を渡す。
pub fn extract(text: &str, format: InputFormat) -> Vec<Diagram> {
    let text = strip_bom(text);
    match format {
        InputFormat::Markdown => extract_markdown(text),
        InputFormat::Mermaid | InputFormat::Auto => {
            if text.trim().is_empty() {
                return Vec::new();
            }
            let lines = text.lines().count().max(1);
            vec![Diagram {
                index: 1,
                start_line: 1,
                end_line: lines,
                source: text.to_string(),
            }]
        }
    }
}

struct OpenFence {
    ch: char,
    len: usize,
    indent: usize,
    is_mermaid: bool,
    start_line: usize,
    body: Vec<String>,
}

/// CommonMark のフェンス付きコードブロックのうち、言語が mermaid のものを取り出す。
/// 言語は情報文字列の最初の語から先頭の `{` と `.` を除き、`{`・`}`・`,` より前を大文字・小文字を区別せずに比べる
/// （`mermaid`、`Mermaid`、`{mermaid}`、`{.mermaid}`、`mermaid{caption=x}` を受け付ける）。
/// 他の言語のコードブロックの中や、HTML コメント（`<!--` で始まる行から `-->` を含む行まで）の中にある
/// ```mermaid は図として扱わない。
fn extract_markdown(text: &str) -> Vec<Diagram> {
    let mut diagrams = Vec::new();
    let mut open: Option<OpenFence> = None;
    let mut in_comment = false;
    let mut last_line = 0;

    for (i, raw) in text.lines().enumerate() {
        let line_no = i + 1;
        last_line = line_no;
        match open.as_mut() {
            None if in_comment => in_comment = !raw.contains("-->"),
            None => {
                if let Some(rest) =
                    strip_up_to_three_spaces(raw).and_then(|r| r.strip_prefix("<!--"))
                {
                    in_comment = !rest.contains("-->");
                } else if let Some((ch, len, indent, info)) = parse_opening_fence(raw) {
                    let lang = info.split_whitespace().next().unwrap_or("");
                    let lang = lang.trim_start_matches('{').trim_start_matches('.');
                    let lang = lang.split(['{', '}', ',']).next().unwrap_or("");
                    open = Some(OpenFence {
                        ch,
                        len,
                        indent,
                        is_mermaid: lang.eq_ignore_ascii_case("mermaid"),
                        start_line: line_no,
                        body: Vec::new(),
                    });
                }
            }
            Some(fence) => {
                if is_closing_fence(raw, fence.ch, fence.len) {
                    let fence = open.take().expect("fence is open");
                    push_diagram(&mut diagrams, fence, line_no);
                } else {
                    fence.body.push(strip_indent(raw, fence.indent).to_string());
                }
            }
        }
    }
    if let Some(fence) = open.take() {
        push_diagram(&mut diagrams, fence, last_line);
    }
    diagrams
}

fn push_diagram(diagrams: &mut Vec<Diagram>, fence: OpenFence, end_line: usize) {
    if !fence.is_mermaid {
        return;
    }
    let mut source = fence.body.join("\n");
    source.push('\n');
    diagrams.push(Diagram {
        index: diagrams.len() + 1,
        start_line: fence.start_line,
        end_line,
        source,
    });
}

fn leading_spaces(line: &str) -> usize {
    line.bytes().take_while(|b| *b == b' ').count()
}

/// 字下げが 3 文字以下なら、字下げを除いた残りを返す（CommonMark でブロックを始められる位置）。
fn strip_up_to_three_spaces(line: &str) -> Option<&str> {
    let indent = leading_spaces(line);
    (indent <= 3).then(|| &line[indent..])
}

fn parse_opening_fence(line: &str) -> Option<(char, usize, usize, &str)> {
    let indent = leading_spaces(line);
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let ch = rest.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let len = rest.chars().take_while(|c| *c == ch).count();
    if len < 3 {
        return None;
    }
    let info = rest[len..].trim();
    if ch == '`' && info.contains('`') {
        return None;
    }
    Some((ch, len, indent, info))
}

fn is_closing_fence(line: &str, ch: char, min_len: usize) -> bool {
    let indent = leading_spaces(line);
    if indent > 3 {
        return false;
    }
    let rest = &line[indent..];
    let len = rest.chars().take_while(|c| *c == ch).count();
    len >= min_len && rest[len * ch.len_utf8()..].trim().is_empty()
}

fn strip_indent(line: &str, indent: usize) -> &str {
    let n = leading_spaces(line).min(indent);
    &line[n..]
}

/// 図を 1 つ選ぶ。
pub fn select(diagrams: &[Diagram], selector: Selector) -> Result<&Diagram, SelectError> {
    if diagrams.is_empty() {
        return Err(SelectError::NoDiagram);
    }
    match selector {
        Selector::Only => {
            if diagrams.len() == 1 {
                Ok(&diagrams[0])
            } else {
                Err(SelectError::Ambiguous(diagrams.to_vec()))
            }
        }
        Selector::Index(index) => {
            diagrams
                .iter()
                .find(|d| d.index == index)
                .ok_or(SelectError::IndexOutOfRange {
                    index,
                    count: diagrams.len(),
                })
        }
        Selector::Line(line) => diagrams
            .iter()
            .find(|d| d.start_line <= line && line <= d.end_line)
            .ok_or_else(|| SelectError::NoDiagramAtLine {
                line,
                diagrams: diagrams.to_vec(),
            }),
    }
}

/// `notes.md:42` のような「パス:行」を分ける。
///
/// 引数どおりの名前のファイルが存在するときは、そのまま（行指定なし）として扱う。
/// `exists` はテストで差し替えられるよう引数で受け取る。
pub fn split_path_line(arg: &str, exists: impl Fn(&Path) -> bool) -> (PathBuf, Option<usize>) {
    let whole = PathBuf::from(arg);
    if exists(&whole) {
        return (whole, None);
    }
    if let Some((path, line)) = arg.rsplit_once(':')
        && !path.is_empty()
        && let Ok(line) = line.parse::<usize>()
        && line > 0
    {
        return (PathBuf::from(path), Some(line));
    }
    (whole, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = r#"# 設計メモ

```mermaid
flowchart TD
  A[開始] --> B[終了]
```

本文

```rust
fn main() {}
```

~~~~ Mermaid title="seq"
sequenceDiagram
  Alice->>Bob: こんにちは
~~~~
"#;

    #[test]
    fn extracts_mermaid_fences_with_line_ranges() {
        let d = extract(DOC, InputFormat::Markdown);
        assert_eq!(d.len(), 2);
        assert_eq!((d[0].index, d[0].start_line, d[0].end_line), (1, 3, 6));
        assert_eq!(d[0].source, "flowchart TD\n  A[開始] --> B[終了]\n");
        assert_eq!((d[1].index, d[1].start_line, d[1].end_line), (2, 14, 17));
        assert_eq!(d[1].summary(), "sequenceDiagram");
    }

    #[test]
    fn ignores_mermaid_fence_nested_in_other_code_block() {
        let text = "````markdown\n```mermaid\ngraph TD\n```\n````\n";
        assert!(extract(text, InputFormat::Markdown).is_empty());
    }

    #[test]
    fn closing_fence_must_be_at_least_as_long() {
        let text = "````mermaid\ngraph TD\n```\nA-->B\n````\n";
        let d = extract(text, InputFormat::Markdown);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].source, "graph TD\n```\nA-->B\n");
    }

    #[test]
    fn unclosed_fence_runs_to_end() {
        let text = "intro\n```mermaid\ngraph LR\nA-->B";
        let d = extract(text, InputFormat::Markdown);
        assert_eq!((d[0].start_line, d[0].end_line), (2, 4));
    }

    #[test]
    fn indented_fence_strips_indent() {
        let text = "  ```mermaid\n  graph LR\n    A-->B\n  ```\n";
        let d = extract(text, InputFormat::Markdown);
        assert_eq!(d[0].source, "graph LR\n  A-->B\n");
    }

    #[test]
    fn three_spaces_of_indent_still_open_and_close_a_fence() {
        let text = "   ```mermaid\n   graph TD\n   ```\n";
        let d = extract(text, InputFormat::Markdown);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].source, "graph TD\n");
    }

    #[test]
    fn four_spaces_of_indent_do_not_close_a_fence() {
        let text = "```mermaid\ngraph TD\n    ```\n```\n";
        let d = extract(text, InputFormat::Markdown);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].source, "graph TD\n    ```\n");
    }

    #[test]
    fn summary_is_cut_at_sixty_characters() {
        let diagram = |first: String| Diagram {
            index: 1,
            start_line: 1,
            end_line: 1,
            source: first,
        };
        let sixty = "あ".repeat(60);
        assert_eq!(diagram(sixty.clone()).summary(), sixty);
        let sixty_one = "あ".repeat(61);
        assert_eq!(
            diagram(sixty_one).summary(),
            format!("{}…", "あ".repeat(59))
        );
    }

    #[test]
    fn rules_and_underlines_do_not_open_a_fence() {
        for text in [
            "---\n```mermaid\ngraph TD\n```\n",
            "Title\n===\n```mermaid\ngraph TD\n```\n",
        ] {
            assert_eq!(extract(text, InputFormat::Markdown).len(), 1, "{text:?}");
        }
    }

    #[test]
    fn only_the_same_fence_character_closes() {
        let text = "```mermaid\ngraph TD\n~~~\nA-->B\n```\n";
        let d = extract(text, InputFormat::Markdown);
        assert_eq!(d[0].source, "graph TD\n~~~\nA-->B\n");
    }

    #[test]
    fn tilde_fence_allows_backticks_in_the_info_string() {
        let text = "~~~mermaid `x`\ngraph TD\n~~~\n";
        assert_eq!(extract(text, InputFormat::Markdown).len(), 1);
    }

    #[test]
    fn language_ends_at_a_comma() {
        let text = "```mermaid,foo\ngraph TD\n```\n";
        assert_eq!(extract(text, InputFormat::Markdown).len(), 1);
    }

    #[test]
    fn info_string_with_attributes() {
        let text = "```{mermaid}\ngraph LR\n```\n```mermaid{caption=x}\ngraph TD\n```\n```mermaidjs\nx\n```\n";
        assert_eq!(extract(text, InputFormat::Markdown).len(), 2);
    }

    #[test]
    fn auto_format_uses_extension_then_content() {
        let md = Path::new("a.md");
        let mmd = Path::new("a.mmd");
        assert_eq!(
            resolve_format(InputFormat::Auto, Some(md), "graph TD"),
            InputFormat::Markdown
        );
        assert_eq!(
            resolve_format(InputFormat::Auto, Some(mmd), DOC),
            InputFormat::Mermaid
        );
        assert_eq!(
            resolve_format(InputFormat::Auto, None, DOC),
            InputFormat::Markdown
        );
        assert_eq!(
            resolve_format(InputFormat::Auto, None, "graph TD\nA-->B"),
            InputFormat::Mermaid
        );
        let txt = Path::new("notes.txt");
        assert_eq!(
            resolve_format(InputFormat::Auto, Some(txt), DOC),
            InputFormat::Markdown,
            "an unknown extension falls back to the content"
        );
        assert_eq!(
            resolve_format(InputFormat::Auto, Some(txt), "graph TD"),
            InputFormat::Mermaid
        );
        assert_eq!(
            resolve_format(
                InputFormat::Auto,
                None,
                "# Notes\n```rust\nfn main() {}\n```\n"
            ),
            InputFormat::Markdown,
            "Markdown without a mermaid block has no diagram"
        );
        assert_eq!(
            resolve_format(InputFormat::Mermaid, Some(md), DOC),
            InputFormat::Mermaid
        );
    }

    #[test]
    fn plain_mermaid_is_one_diagram() {
        let d = extract("graph TD\nA-->B\n", InputFormat::Mermaid);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].start_line, d[0].end_line), (1, 2));
        assert!(extract("  \n", InputFormat::Mermaid).is_empty());
    }

    #[test]
    fn select_by_index_and_line() {
        let d = extract(DOC, InputFormat::Markdown);
        assert_eq!(select(&d, Selector::Index(2)).unwrap().start_line, 14);
        assert_eq!(select(&d, Selector::Line(4)).unwrap().index, 1);
        assert_eq!(select(&d, Selector::Line(3)).unwrap().index, 1);
        assert_eq!(select(&d, Selector::Line(17)).unwrap().index, 2);
        assert!(matches!(
            select(&d, Selector::Line(8)),
            Err(SelectError::NoDiagramAtLine { line: 8, .. })
        ));
        assert!(matches!(
            select(&d, Selector::Index(3)),
            Err(SelectError::IndexOutOfRange { index: 3, count: 2 })
        ));
    }

    #[test]
    fn select_without_selector_requires_single_diagram() {
        let d = extract(DOC, InputFormat::Markdown);
        let err = select(&d, Selector::Only).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("2 Mermaid diagrams"), "{msg}");
        assert!(msg.contains("1\t3-6\tflowchart TD"), "{msg}");
        assert!(matches!(
            select(&[], Selector::Only),
            Err(SelectError::NoDiagram)
        ));
        let one = extract("graph TD", InputFormat::Mermaid);
        assert_eq!(select(&one, Selector::Only).unwrap().index, 1);
    }

    #[test]
    fn summary_skips_front_matter_and_comments() {
        let d = Diagram {
            index: 1,
            start_line: 1,
            end_line: 6,
            source: "---\ntitle: 図\n---\n%% comment\n\nflowchart LR\n".into(),
        };
        assert_eq!(d.summary(), "flowchart LR");
    }

    #[test]
    fn split_path_line_prefers_existing_file() {
        let none = |_: &Path| false;
        assert_eq!(
            split_path_line("notes.md:42", none),
            (PathBuf::from("notes.md"), Some(42))
        );
        assert_eq!(
            split_path_line("notes.md", none),
            (PathBuf::from("notes.md"), None)
        );
        assert_eq!(
            split_path_line("notes.md:0", none),
            (PathBuf::from("notes.md:0"), None)
        );
        assert_eq!(split_path_line(":5", none), (PathBuf::from(":5"), None));
        assert_eq!(
            split_path_line("a.md:abc", none),
            (PathBuf::from("a.md:abc"), None),
            "only digits after the colon are a line"
        );
        let all = |_: &Path| true;
        assert_eq!(
            split_path_line("weird:42", all),
            (PathBuf::from("weird:42"), None)
        );
    }

    #[test]
    fn finds_first_line_fence_after_bom() {
        // 閉じるフェンスが無いので、1 行目を見ないと Markdown と判定できない。
        let text = "\u{feff}```mermaid\ngraph TD\n";
        assert_eq!(extract(text, InputFormat::Markdown).len(), 1);
        assert_eq!(
            resolve_format(InputFormat::Auto, None, text),
            InputFormat::Markdown
        );
    }

    #[test]
    fn skips_diagrams_inside_html_comments() {
        let text = "<!--\n```mermaid\ngraph TD\n  A --- B\n```\n-->\n\n<!-- note -->\n```mermaid\nsequenceDiagram\n```\n";
        let diagrams = extract(text, InputFormat::Markdown);
        assert_eq!(diagrams.len(), 1);
        assert_eq!(diagrams[0].index, 1);
        assert_eq!(diagrams[0].source.trim_end(), "sequenceDiagram");
        assert_eq!(diagrams[0].start_line, 9);
    }

    #[test]
    fn html_comment_ends_at_the_first_arrow_like_commonmark() {
        // コメントは --> を含む最初の行で終わる。後ろの ``` は言語の無いブロックを開くので、図は無い。
        let text = "<!--\n```mermaid\ngraph TD\n    A --> B\n```\n-->\n";
        assert!(extract(text, InputFormat::Markdown).is_empty());
    }

    #[test]
    fn comment_markers_inside_a_code_block_are_text() {
        // 他の言語のブロックの中の <!-- はコメントを始めないので、後の図は見つかる。
        let text = "```html\n<!--\n```\n```mermaid\ngraph TD\n```\n";
        assert_eq!(extract(text, InputFormat::Markdown).len(), 1);
        // 4 文字以上字下げした <!-- もコメントを始めない。
        let text = "    <!--\n```mermaid\ngraph TD\n```\n";
        assert_eq!(extract(text, InputFormat::Markdown).len(), 1);
    }

    #[test]
    fn summary_replaces_tabs() {
        let d = &extract("graph\tTD\n", InputFormat::Mermaid)[0];
        assert_eq!(d.summary(), "graph TD");
    }

    #[test]
    fn rejects_fences_that_commonmark_does_not_open() {
        // 4 個以上の空白で字下げした行、2 本だけのフェンス、情報文字列にバッククォートを含むフェンス。
        for text in [
            "    ```mermaid\ngraph TD\n    ```\n",
            "``mermaid\ngraph TD\n``\n",
            "```mermaid `x`\ngraph TD\n```\n",
        ] {
            assert!(extract(text, InputFormat::Markdown).is_empty(), "{text:?}");
        }
    }

    #[test]
    fn closing_fence_needs_only_fence_characters_and_small_indent() {
        // 情報文字列の付いた行と、4 個以上字下げした行は閉じるフェンスにならない。
        let text = "```text\n```mermaid\n    ```\n```\n";
        assert!(extract(text, InputFormat::Markdown).is_empty());
        let text = "```mermaid\ngraph TD\n```rust\n```\n";
        let d = extract(text, InputFormat::Markdown);
        assert_eq!(d[0].source, "graph TD\n```rust\n");
    }

    #[test]
    fn info_string_variants() {
        let text = "```{.mermaid}\ngraph LR\n```\n";
        assert_eq!(extract(text, InputFormat::Markdown).len(), 1);
    }

    #[test]
    fn auto_format_covers_every_extension_case_insensitively() {
        for name in ["a.markdown", "a.mdx", "a.mdown", "a.mkd", "A.MD"] {
            assert_eq!(
                resolve_format(InputFormat::Auto, Some(Path::new(name)), "graph TD"),
                InputFormat::Markdown,
                "{name}"
            );
        }
        for name in ["a.mermaid", "A.MMD"] {
            assert_eq!(
                resolve_format(InputFormat::Auto, Some(Path::new(name)), DOC),
                InputFormat::Mermaid,
                "{name}"
            );
        }
    }

    #[test]
    fn line_just_outside_a_diagram_selects_nothing() {
        let d = extract(DOC, InputFormat::Markdown);
        for line in [2, 7, 13, 18] {
            assert!(
                matches!(
                    select(&d, Selector::Line(line)),
                    Err(SelectError::NoDiagramAtLine { .. })
                ),
                "line {line}"
            );
        }
    }

    #[test]
    fn split_path_line_accepts_line_one() {
        assert_eq!(
            split_path_line("a.md:1", |_| false),
            (PathBuf::from("a.md"), Some(1))
        );
    }
}
