//! merman で Mermaid を描き、ウィンドウに貼れる画素列にする。
//!
//! 文字幅の計測と描画に同じフォントを使う。計測だけ別の推定値を使うと、
//! 日本語ラベルの幅がノードの枠とずれるため。

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use merman::svg::export::{NativeFontContext, NativeFontOptions, RasterOptions};
use merman::{OperationControl, PngRequest, RenderOutput, RenderRequest, Renderer, SvgRequest};

/// 字形を選ぶ言語の既定。漢字を日本語の字形で描くため `ja`。
pub const DEFAULT_LANGUAGE: &str = "ja";

/// フォントの選び方。
#[derive(Debug, Clone)]
pub struct FontConfig {
    /// 優先順に並べたフォントファイル。空なら [`default_font_candidates`] のうち存在するものを使う。
    pub fonts: Vec<PathBuf>,
    /// 文字の字形選択に使う言語（BCP 47）。既定は [`DEFAULT_LANGUAGE`]。
    pub language: String,
}

impl Default for FontConfig {
    fn default() -> Self {
        Self {
            fonts: Vec::new(),
            language: DEFAULT_LANGUAGE.to_string(),
        }
    }
}

/// OS ごとの日本語フォントの候補（優先順）。存在するものだけを使う。
pub fn default_font_candidates() -> Vec<PathBuf> {
    let candidates: &[&str] = if cfg!(target_os = "macos") {
        &[
            "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/opentype/ipafont-gothic/ipagp.ttf",
            "/usr/share/fonts/opentype/ipafont-gothic/ipag.ttf",
        ]
    };
    candidates.iter().map(PathBuf::from).collect()
}

/// 計測と描画で共有するフォントを読み込む。
///
/// 指定が無く、候補も見つからないときは、OS のフォントフォルダーを走査する。指定したフォントが無ければエラー。
pub fn load_fonts(config: &FontConfig) -> Result<NativeFontContext> {
    load_fonts_with(config, &default_font_candidates(), |p| p.is_file())
}

fn load_fonts_with(
    config: &FontConfig,
    candidates: &[PathBuf],
    exists: impl Fn(&Path) -> bool,
) -> Result<NativeFontContext> {
    let control = OperationControl::new();
    let mut options = NativeFontOptions::default();
    if !config.fonts.is_empty() {
        for font in &config.fonts {
            if !exists(font) {
                return Err(anyhow!("font file not found: {}", font.display()));
            }
            options = options.with_font_file(font);
        }
    } else {
        let found: Vec<&PathBuf> = candidates.iter().filter(|p| exists(p)).collect();
        if found.is_empty() {
            options = options.with_system_fonts(true);
        }
        for font in found {
            options = options.with_font_file(font);
        }
    }
    let context = options
        .load(&control)
        .map_err(|e| anyhow!("failed to load fonts: {e}"))?;
    Ok(context.with_language(config.language.clone()))
}

/// ウィンドウに貼る画像。画素は RGBA（アルファは乗算前）。明るいテーマの下地は透明のまま入る。
#[derive(Debug, Clone)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    /// 図の 1 単位（CSS ピクセル）あたりの画素数。Retina では 2 で描く。
    /// merman が画像の大きさの上限に合わせて縮めたときは、実際に使った倍率になる。
    pub scale: f32,
    /// 画像の大きさの上限で倍率が縮められた。これ以上の倍率で描き直しても細かくならない。
    pub limited: bool,
    pub rgba: Vec<u8>,
}

impl Raster {
    /// 等倍表示したときの論理サイズ（ポイント）。
    pub fn logical_size(&self) -> (f64, f64) {
        (
            self.width as f64 / self.scale as f64,
            self.height as f64 / self.scale as f64,
        )
    }
}

/// フォントを読み込んだ描画器。
pub struct Preview {
    renderer: Renderer,
    fonts: NativeFontContext,
}

impl Preview {
    /// `strict_glyphs` が真なら、フォントに無い文字があると描画をエラーにする。
    pub fn new(fonts: NativeFontContext, strict_glyphs: bool) -> Result<Self> {
        let fonts = fonts.with_strict_glyph_coverage(strict_glyphs);
        let renderer = Renderer::builder()
            .with_native_font_context(fonts.clone())
            .map_err(|e| anyhow!("failed to install fonts: {e}"))?
            .build()
            .map_err(|e| anyhow!("failed to build renderer: {e}"))?;
        Ok(Self { renderer, fonts })
    }

    /// SVG 文字列を返す。ウィンドウでは使わず、文字の位置を調べるテストで使う。
    pub fn render_svg(&self, source: &str) -> Result<String> {
        let output = self
            .renderer
            .render_svg(source)
            .map_err(|e| anyhow!("failed to render the diagram: {e}"))?;
        Ok(output.svg().to_string())
    }

    /// 画素列にする。
    pub fn render_raster(&self, source: &str, scale: f32) -> Result<Raster> {
        let control = OperationControl::new();
        let fonts = self.fonts.clone();
        // 下地の色は指定しない。暗いテーマでは merman がテーマの背景色で塗り、
        // 明るいテーマでは透明のまま返すので、貼るときに白へ合成する。
        let options = RasterOptions::default()
            .with_scale(scale)
            .with_font_context(fonts);
        let output = self
            .renderer
            .render(RenderRequest::png(
                source,
                control,
                PngRequest {
                    svg: SvgRequest::default(),
                    options,
                },
            ))
            .map_err(|e| anyhow!("failed to render the diagram: {e}"))?;
        let RenderOutput::Png(Some(png)) = output else {
            return Err(anyhow!("no Mermaid diagram was detected in the source"));
        };
        let plan = png.plan();
        let (width, height, rgba) = decode_png(png.bytes())?;
        Ok(Raster {
            width,
            height,
            scale: plan.effective_scale as f32,
            limited: plan.limited,
            rgba,
        })
    }

    pub fn fonts(&self) -> &NativeFontContext {
        &self.fonts
    }
}

fn decode_png(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().context("failed to read rendered PNG")?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| anyhow!("rendered PNG is too large"))?;
    let mut buf = vec![0; size];
    let info = reader
        .next_frame(&mut buf)
        .context("failed to decode rendered PNG")?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::GrayscaleAlpha => buf
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        other => return Err(anyhow!("unexpected PNG color type {other:?}")),
    };
    Ok((info.width, info.height, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 既定の候補のうち実在するフォント。無ければ、飛ばす指定が無い限り失敗させる。
    fn any_font_file() -> Option<PathBuf> {
        let found = default_font_candidates().into_iter().find(|p| p.is_file());
        if found.is_none() {
            assert!(
                std::env::var_os("MERMAIDPEEK_SKIP_FONT_TESTS").is_some(),
                "no Japanese font found among the default candidates; install one or set MERMAIDPEEK_SKIP_FONT_TESTS=1"
            );
            eprintln!("skipped: no Japanese font found among the default candidates");
        }
        found
    }

    #[test]
    fn explicit_font_is_used_without_scanning_system_fonts() {
        let Some(font) = any_font_file() else { return };
        let config = FontConfig {
            fonts: vec![font],
            ..FontConfig::default()
        };
        let context = load_fonts_with(&config, &[], |p| p.is_file()).unwrap();
        assert!(!context.uses_system_fonts());
        assert!(context.face_count() > 0);
    }

    #[test]
    fn uses_found_candidate_without_scanning_system_fonts() {
        let Some(font) = any_font_file() else { return };
        let context = load_fonts_with(
            &FontConfig::default(),
            &[PathBuf::from("/nonexistent.ttf"), font],
            |p| p.is_file(),
        )
        .unwrap();
        assert!(!context.uses_system_fonts());
        assert!(context.face_count() > 0);
    }

    #[test]
    fn dark_theme_keeps_its_own_background() {
        let Some(font) = any_font_file() else { return };
        let config = FontConfig {
            fonts: vec![font],
            ..FontConfig::default()
        };
        let preview = Preview::new(load_fonts(&config).unwrap(), false).unwrap();
        let corner = |source: &str| {
            let r = preview.render_raster(source, 1.0).unwrap();
            [r.rgba[0], r.rgba[1], r.rgba[2], r.rgba[3]]
        };
        let dark = corner("%%{init: {'theme':'dark'}}%%\ngraph TD\nA-->B\n");
        assert_eq!(dark[3], 255, "dark theme paints an opaque background");
        assert!(dark[0] < 128 && dark[1] < 128 && dark[2] < 128, "{dark:?}");
        assert_eq!(
            corner("graph TD\nA-->B\n")[3],
            0,
            "light theme stays transparent"
        );
    }

    #[test]
    fn scans_system_fonts_when_no_candidate_exists() {
        let context = load_fonts_with(
            &FontConfig::default(),
            &[PathBuf::from("/nonexistent.ttf")],
            |p| p.is_file(),
        )
        .unwrap();
        assert!(context.uses_system_fonts());
    }

    #[test]
    fn explicit_missing_font_is_an_error() {
        let config = FontConfig {
            fonts: vec![PathBuf::from("/nonexistent/font.ttf")],
            ..FontConfig::default()
        };
        let err = load_fonts_with(&config, &[], |_| false).err().unwrap();
        assert!(err.to_string().contains("font file not found"));
    }
}
