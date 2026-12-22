//! 実行ファイルを動かして、終了コードと出力を確かめる（ウィンドウを開かない --list と --check だけ）。

use std::io::Write;
use std::process::{Command, Stdio};

fn run(args: &[&str], stdin: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_mermaidpeek"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mermaidpeek");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

const TWO: &str = "```mermaid\ngraph TD\nA-->B\n```\n\n```mermaid\npie\n\"a\" : 1\n```\n";

#[test]
fn list_prints_diagrams_and_exits_zero() {
    let (code, out, _) = run(&["--list", "-"], TWO);
    assert_eq!(code, 0);
    assert_eq!(out, "1\t1-4\tgraph TD\n2\t6-9\tpie\n");
}

#[test]
fn list_without_diagrams_exits_two() {
    let (code, out, err) = run(&["--list", "-"], "no diagram here\n```rust\n```\n");
    assert_eq!(code, 2);
    assert_eq!(out, "");
    assert!(err.contains("no Mermaid diagram found"), "{err}");
}

#[test]
fn markdown_without_code_blocks_needs_the_format_option() {
    let doc = "# 設計書\n\n説明文です\n";
    // コードブロックが無いと、自動判定では全体を Mermaid として扱う（README に書いた制約）。
    let (code, out, _) = run(&["--list", "-"], doc);
    assert_eq!(code, 0);
    assert_eq!(out, "1\t1-3\t# 設計書\n");
    // --format markdown を付ければ、図が無いと判定する。
    let (code, _, err) = run(&["--list", "--format", "markdown", "-"], doc);
    assert_eq!(code, 2);
    assert!(err.contains("no Mermaid diagram found"), "{err}");
}

#[test]
fn list_skips_diagrams_in_html_comments() {
    let doc = "<!--\n```mermaid\npie\n```\n-->\n```mermaid\ngraph TD\n```\n";
    let (code, out, _) = run(&["--list", "-"], doc);
    assert_eq!(code, 0);
    assert_eq!(out, "1\t6-8\tgraph TD\n");
}

#[test]
fn ambiguous_selection_exits_two_with_the_list() {
    let (code, _, err) = run(&["--check", "-"], TWO);
    assert_eq!(code, 2);
    assert!(err.contains("2\t6-9\tpie"), "{err}");
}

#[test]
fn usage_error_exits_two() {
    let (code, _, err) = run(&["--check", "-n", "1", "missing.md:3"], "");
    assert_eq!(code, 2);
    assert!(err.contains("cannot be combined"), "{err}");
}

#[test]
fn unreadable_file_exits_one() {
    let (code, _, err) = run(&["--check", "/nonexistent/diagram.mmd"], "");
    assert_eq!(code, 1);
    assert!(err.contains("failed to read"), "{err}");
}

#[test]
fn syntax_error_exits_one() {
    let (code, _, err) = run(&["--check", "-"], "graph TD\nA[[[\n");
    assert_eq!(code, 1);
    assert!(err.contains("failed to render the diagram"), "{err}");
}

#[test]
fn check_renders_the_selected_diagram() {
    let (code, out, err) = run(&["--check", "-n", "2", "-"], TWO);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("ok\t2\t6-9\tpie\t"), "{out}");
}
