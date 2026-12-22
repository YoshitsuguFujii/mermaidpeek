//! 日本語ラベルが、ノードの枠に収まって描かれることを確かめる。
//!
//! 実際の描画に使うフォントで SVG のテキストを字形に変換し、その外接矩形が
//! ノードの図形の外接矩形に収まっているかを見る。
//! 既定の候補に日本語フォントが無い環境では失敗する。MERMAIDPEEK_SKIP_FONT_TESTS を設定したときだけ飛ばす。

use mermaidpeek::render::{self, FontConfig, Preview};
use merman::svg::export::usvg;

fn preview(strict: bool) -> Option<Preview> {
    if !render::default_font_candidates()
        .iter()
        .any(|p| p.is_file())
    {
        // 黙って通らないよう、日本語フォントの無い環境では明示的に飛ばす指定を求める。
        assert!(
            std::env::var_os("MERMAIDPEEK_SKIP_FONT_TESTS").is_some(),
            "no Japanese font found among the default candidates; install one (e.g. IPA or Noto CJK) or set MERMAIDPEEK_SKIP_FONT_TESTS=1"
        );
        eprintln!("skipped: MERMAIDPEEK_SKIP_FONT_TESTS is set");
        return None;
    }
    let fonts = render::load_fonts(&FontConfig::default()).expect("load fonts");
    Some(Preview::new(fonts, strict).expect("build preview"))
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl From<usvg::Rect> for Rect {
    fn from(r: usvg::Rect) -> Self {
        Rect {
            left: r.left(),
            top: r.top(),
            right: r.right(),
            bottom: r.bottom(),
        }
    }
}

impl Rect {
    fn contains(&self, other: &Rect, tolerance: f32) -> bool {
        other.left >= self.left - tolerance
            && other.right <= self.right + tolerance
            && other.top >= self.top - tolerance
            && other.bottom <= self.bottom + tolerance
    }
}

/// id に `-node-` を含むグループ（フローチャートのノード）ごとに、図形とテキストの外接矩形を集める。
fn node_boxes(svg: &str, preview: &Preview) -> Vec<(String, Rect, Rect)> {
    let mut options = usvg::Options::default();
    preview.fonts().apply_to_usvg_options(&mut options);
    let tree = usvg::Tree::from_str(svg, &options).expect("parse SVG");
    let mut out = Vec::new();
    collect(tree.root(), &mut out);
    out
}

fn collect(group: &usvg::Group, out: &mut Vec<(String, Rect, Rect)>) {
    for node in group.children() {
        if let usvg::Node::Group(g) = node {
            if g.id().contains("-node-") {
                let mut shape: Option<Rect> = None;
                let mut text: Option<Rect> = None;
                visit(g, &mut shape, &mut text);
                if let (Some(s), Some(t)) = (shape, text) {
                    out.push((g.id().to_string(), s, t));
                }
            } else {
                collect(g, out);
            }
        }
    }
}

fn visit(group: &usvg::Group, shape: &mut Option<Rect>, text: &mut Option<Rect>) {
    for node in group.children() {
        match node {
            usvg::Node::Path(p) if shape.is_none() && p.fill().is_some() => {
                if let Some(b) = p.abs_bounding_box() {
                    *shape = Some(b.into());
                }
            }
            usvg::Node::Text(t) => {
                let r: Rect = t.abs_bounding_box().into();
                *text = Some(match *text {
                    None => r,
                    Some(o) => Rect {
                        left: o.left.min(r.left),
                        top: o.top.min(r.top),
                        right: o.right.max(r.right),
                        bottom: o.bottom.max(r.bottom),
                    },
                });
            }
            usvg::Node::Group(g) => visit(g, shape, text),
            _ => {}
        }
    }
}

const FLOWCHART: &str = "flowchart TD
    A[ユーザー] -->|リクエストを送信する| B(認証サーバー)
    B --> C{トークンは有効？}
    C -->|はい| D[データベースから注文履歴を取得]
    C -->|いいえ| E[ログイン画面へリダイレクト]
    E --> F[Mixed 日本語 and English ラベル]
";

#[test]
fn japanese_flowchart_labels_fit_inside_nodes() {
    let Some(preview) = preview(false) else {
        return;
    };
    let svg = preview.render_svg(FLOWCHART).expect("render");
    let boxes = node_boxes(&svg, &preview);
    assert_eq!(boxes.len(), 6, "expected 6 nodes, got {boxes:?}");
    for (id, shape, text) in &boxes {
        assert!(
            text.right - text.left > 10.0,
            "{id}: label was not painted ({text:?})"
        );
        assert!(
            shape.contains(text, 1.0),
            "{id}: label {text:?} overflows its node {shape:?}"
        );
    }
}

#[test]
fn japanese_labels_have_glyphs_in_common_diagram_types() {
    let Some(preview) = preview(true) else { return };
    let diagrams = [
        FLOWCHART,
        "sequenceDiagram
    participant U as 利用者
    participant S as サーバー
    U->>S: ログイン要求
    S-->>U: トークンを返す
    Note over U,S: 通信は暗号化される",
        "classDiagram
    class 注文 {
      +注文番号 String
      +確定する()
    }
    注文 --> 顧客 : 所有される",
        "stateDiagram-v2
    [*] --> 待機中
    待機中 --> 処理中 : 受付
    処理中 --> [*]",
        "erDiagram
    顧客 ||--o{ 注文 : 行う",
        "pie title 売上の内訳
    \"東日本\" : 42
    \"西日本\" : 58",
        "gantt
    title 開発計画
    dateFormat YYYY-MM-DD
    section 設計
    要件定義 :a1, 2026-01-05, 5d
    section 実装
    描画 :after a1, 7d",
        "mindmap
  root((プレビュー))
    通常表示
    一時表示",
    ];
    for src in diagrams {
        let raster = preview
            .render_raster(src, 1.0)
            .unwrap_or_else(|e| panic!("failed to render:\n{src}\n{e:#}"));
        assert!(raster.width > 50 && raster.height > 30, "{src}");
        let non_white = raster.rgba.chunks_exact(4).filter(|p| p[0] < 200).count();
        assert!(non_white > 100, "nothing visible was painted:\n{src}");
    }
}

#[test]
fn scale_reports_what_was_actually_used_when_the_size_limit_applies() {
    let Some(preview) = preview(false) else {
        return;
    };
    // 横に長い図を大きな倍率で描くと、画像の大きさの上限（4096 px）で縮められる。
    let mut src = String::from("flowchart LR\n");
    for i in 0..12 {
        src.push_str(&format!(
            "    N{i}[ノード{i}] --> N{}[ノード{}]\n",
            i + 1,
            i + 1
        ));
    }
    let base = preview.render_raster(&src, 1.0).expect("render at 1x");
    let big = preview.render_raster(&src, 8.0).expect("render at 8x");
    assert!(!base.limited);
    assert!(big.limited, "expected the size limit to apply");
    assert!(big.scale < 8.0);
    let (bw, bh) = base.logical_size();
    let (gw, gh) = big.logical_size();
    assert!((bw - gw).abs() / bw < 0.01, "{bw} vs {gw}");
    assert!((bh - gh).abs() / bh < 0.02, "{bh} vs {gh}");
}
