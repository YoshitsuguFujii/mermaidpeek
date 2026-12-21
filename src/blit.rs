//! 描いた画像をウィンドウの大きさに合わせて貼る。
//!
//! ウィンドウに合わせる（縦横比を保って中央に置く）か、拡大・移動した位置に描く。

use crate::render::Raster;
pub use crate::view::Rect;

/// 背景色（0x00RRGGBB）。図の下地と同じ白。
pub const BACKGROUND: u32 = 0x00FF_FFFF;

/// 画像を置く位置と大きさ（物理画素）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// 図の等倍の大きさ（物理画素）。`window_scale` はウィンドウの画素数 / ポイント（Retina なら 2）。
pub fn natural_size(raster: &Raster, window_scale: f64) -> (f64, f64) {
    let (logical_w, logical_h) = raster.logical_size();
    (logical_w * window_scale, logical_h * window_scale)
}

/// 等倍に対して、ウィンドウに収めるための倍率。`enlarge` が偽なら 1 を超えない。
pub fn fit_factor(
    raster: &Raster,
    dst_width: u32,
    dst_height: u32,
    window_scale: f64,
    enlarge: bool,
) -> f64 {
    let (natural_w, natural_h) = natural_size(raster, window_scale);
    let fit = (dst_width as f64 / natural_w).min(dst_height as f64 / natural_h);
    if enlarge { fit } else { fit.min(1.0) }
}

/// ウィンドウに合わせたときの位置と大きさ。
pub fn placement(
    raster: &Raster,
    dst_width: u32,
    dst_height: u32,
    window_scale: f64,
    enlarge: bool,
) -> Placement {
    let (natural_w, natural_h) = natural_size(raster, window_scale);
    let fit = fit_factor(raster, dst_width, dst_height, window_scale, enlarge);
    let width = ((natural_w * fit).round() as u32).clamp(1, dst_width.max(1));
    let height = ((natural_h * fit).round() as u32).clamp(1, dst_height.max(1));
    Placement {
        x: (dst_width.saturating_sub(width)) / 2,
        y: (dst_height.saturating_sub(height)) / 2,
        width,
        height,
    }
}

/// ウィンドウに合わせて貼る。`dst` は `dst_width * dst_height` 要素の 0x00RRGGBB。
pub fn blit(
    raster: &Raster,
    dst: &mut [u32],
    dst_width: u32,
    dst_height: u32,
    window_scale: f64,
    enlarge: bool,
) {
    let p = placement(raster, dst_width, dst_height, window_scale, enlarge);
    let rect = Rect {
        x: p.x as f64,
        y: p.y as f64,
        width: p.width as f64,
        height: p.height as f64,
    };
    draw(raster, dst, dst_width, dst_height, rect);
}

/// 画像を `rect`（物理画素、ウィンドウからはみ出してよい）に描き、ウィンドウに入る部分だけを貼る。
/// 縮小するときは覆う画素の平均、拡大するときは最も近い画素を使う。
pub fn draw(raster: &Raster, dst: &mut [u32], dst_width: u32, dst_height: u32, rect: Rect) {
    dst.fill(BACKGROUND);
    if raster.width == 0
        || raster.height == 0
        || dst_width == 0
        || dst_height == 0
        || rect.width <= 0.0
        || rect.height <= 0.0
    {
        return;
    }
    let kx = raster.width as f64 / rect.width;
    let ky = raster.height as f64 / rect.height;
    let visible = |start: f64, len: f64, limit: u32| {
        let from = start.max(0.0).floor() as u32;
        let to = ((start + len).min(limit as f64).ceil().max(0.0) as u32).min(limit);
        from.min(to)..to
    };
    for dy in visible(rect.y, rect.height, dst_height) {
        let (sy0, sy1) = span(dy as f64 - rect.y, ky, raster.height);
        let row = dy as usize * dst_width as usize;
        for dx in visible(rect.x, rect.width, dst_width) {
            let (sx0, sx1) = span(dx as f64 - rect.x, kx, raster.width);
            dst[row + dx as usize] = average(raster, sx0, sx1, sy0, sy1);
        }
    }
}

/// 出力の 1 画素（画像の左上から `t` 画素目）が覆う元画像の範囲（半開区間、最低 1 画素）。
fn span(t: f64, k: f64, limit: u32) -> (u32, u32) {
    let start = ((t * k).floor().max(0.0) as u32).min(limit - 1);
    let end = (((t + 1.0) * k).floor().max(0.0) as u32).clamp(start + 1, limit);
    (start, end)
}

fn average(raster: &Raster, x0: u32, x1: u32, y0: u32, y1: u32) -> u32 {
    let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
    for y in y0..y1 {
        let base = (y * raster.width) as usize * 4;
        for x in x0..x1 {
            let i = base + x as usize * 4;
            let a = raster.rgba[i + 3] as u32;
            // 白の下地に合成する（描画時に白で塗っているので通常は不透明）。
            r += (raster.rgba[i] as u32 * a + 255 * (255 - a)) / 255;
            g += (raster.rgba[i + 1] as u32 * a + 255 * (255 - a)) / 255;
            b += (raster.rgba[i + 2] as u32 * a + 255 * (255 - a)) / 255;
            n += 1;
        }
    }
    ((r / n) << 16) | ((g / n) << 8) | (b / n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raster(width: u32, height: u32, scale: f32, rgba: Vec<u8>) -> Raster {
        Raster {
            width,
            height,
            scale,
            limited: false,
            rgba,
        }
    }

    fn solid(width: u32, height: u32, scale: f32, px: [u8; 4]) -> Raster {
        raster(width, height, scale, px.repeat((width * height) as usize))
    }

    #[test]
    fn small_image_is_centered_at_natural_size() {
        // 2 倍で描いた 200x100 の画像は 100x50 ポイント。等倍のウィンドウでは 100x50 画素で置く。
        let r = solid(200, 100, 2.0, [0, 0, 0, 255]);
        assert_eq!(
            placement(&r, 300, 150, 1.0, false),
            Placement {
                x: 100,
                y: 50,
                width: 100,
                height: 50
            }
        );
        // Retina のウィンドウでは 200x100 画素で置く。
        assert_eq!(
            placement(&r, 600, 300, 2.0, false),
            Placement {
                x: 200,
                y: 100,
                width: 200,
                height: 100
            }
        );
    }

    #[test]
    fn large_image_is_shrunk_keeping_aspect_ratio() {
        let r = solid(800, 400, 1.0, [0, 0, 0, 255]);
        assert_eq!(
            placement(&r, 400, 400, 1.0, false),
            Placement {
                x: 0,
                y: 100,
                width: 400,
                height: 200
            }
        );
    }

    #[test]
    fn small_image_is_enlarged_when_allowed() {
        let r = solid(200, 100, 2.0, [0, 0, 0, 255]);
        assert_eq!(
            placement(&r, 400, 400, 1.0, true),
            Placement {
                x: 0,
                y: 100,
                width: 400,
                height: 200
            }
        );
        assert_eq!(fit_factor(&r, 400, 400, 1.0, true), 4.0);
        assert_eq!(fit_factor(&r, 400, 400, 1.0, false), 1.0);
    }

    #[test]
    fn enlarging_samples_nearest_pixel() {
        // 左が黒、右が白の 2x1 画像を 4x2 に拡大すると、左 2 列が黒、右 2 列が白になる。
        let r = raster(2, 1, 1.0, vec![0, 0, 0, 255, 255, 255, 255, 255]);
        let mut dst = vec![0u32; 4 * 2];
        blit(&r, &mut dst, 4, 2, 1.0, true);
        let row = vec![0x000000, 0x000000, 0xFFFFFF, 0xFFFFFF];
        assert_eq!(dst, [row.clone(), row].concat());
    }

    #[test]
    fn blit_fills_background_and_averages_when_shrinking() {
        // 左半分が黒、右半分が白の 4x2 画像を 2x1 に縮めると、黒と白の 2 画素になる。
        let mut px = Vec::new();
        for _ in 0..2 {
            px.extend([
                0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255,
            ]);
        }
        let r = raster(4, 2, 1.0, px);
        let mut dst = vec![0u32; 2 * 3];
        blit(&r, &mut dst, 2, 3, 1.0, false);
        // 2x1 の画像は縦方向の中央（y=1）に置かれる。
        assert_eq!(
            dst,
            vec![
                BACKGROUND, BACKGROUND, 0x000000, 0xFFFFFF, BACKGROUND, BACKGROUND
            ]
        );
    }

    #[test]
    fn blit_converts_rgba_to_rgb() {
        let r = solid(1, 1, 1.0, [0x12, 0x34, 0x56, 255]);
        let mut dst = vec![0u32; 1];
        blit(&r, &mut dst, 1, 1, 1.0, false);
        assert_eq!(dst, vec![0x123456]);
    }

    #[test]
    fn draw_crops_an_image_larger_than_the_window() {
        // 左が黒、右が白の 2x1 画像を 8x2 に拡大し、左に 2 画素ずらして 4x2 のウィンドウに描く。
        let r = raster(2, 1, 1.0, vec![0, 0, 0, 255, 255, 255, 255, 255]);
        let mut dst = vec![0u32; 4 * 2];
        let rect = Rect {
            x: -2.0,
            y: 0.0,
            width: 8.0,
            height: 2.0,
        };
        draw(&r, &mut dst, 4, 2, rect);
        let row = vec![0x000000, 0x000000, 0xFFFFFF, 0xFFFFFF];
        assert_eq!(dst, [row.clone(), row].concat());
    }

    #[test]
    fn draw_outside_the_window_leaves_background() {
        let r = solid(2, 2, 1.0, [0, 0, 0, 255]);
        let mut dst = vec![0u32; 4];
        draw(
            &r,
            &mut dst,
            2,
            2,
            Rect {
                x: 5.0,
                y: 0.0,
                width: 2.0,
                height: 2.0,
            },
        );
        assert_eq!(dst, vec![BACKGROUND; 4]);
    }

    #[test]
    fn blit_handles_empty_image() {
        let r = raster(0, 10, 1.0, Vec::new());
        let mut dst = vec![0u32; 4];
        blit(&r, &mut dst, 2, 2, 1.0, true);
        assert_eq!(dst, vec![BACKGROUND; 4]);
    }

    #[test]
    fn blit_handles_zero_sized_destination() {
        let r = solid(10, 10, 1.0, [0, 0, 0, 255]);
        let mut dst: Vec<u32> = Vec::new();
        blit(&r, &mut dst, 0, 0, 1.0, false);
    }
}
