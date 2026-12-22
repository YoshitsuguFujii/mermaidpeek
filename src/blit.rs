//! 描いた画像を、ウィンドウの中の指定の矩形に貼る（位置と大きさは view が決める）。

use crate::render::Raster;
use crate::view::Rect;

/// 背景色（0x00RRGGBB）。図の透明な部分もこの色に合成する。
pub const BACKGROUND: u32 = 0x00FF_FFFF;

/// 図の等倍の大きさ（物理画素）。`window_scale` はウィンドウの画素数 / ポイント（Retina なら 2）。
pub fn natural_size(raster: &Raster, window_scale: f64) -> (f64, f64) {
    let (logical_w, logical_h) = raster.logical_size();
    (logical_w * window_scale, logical_h * window_scale)
}

/// 画像を `rect`（物理画素、ウィンドウからはみ出してよい）に描き、ウィンドウに入る部分だけを貼る。
/// 縮小するときは覆う画素を同じ重みで平均し、拡大するときは出力の画素の左上の角が乗る元の画素を使う。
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

/// 出力の 1 画素（画像の左上から `t` 画素目）に使う元画像の範囲（半開区間、最低 1 画素）。
/// 元の画素の境目にかかる分は、整数に切り捨てて数える。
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
            // 透明な部分（明るいテーマの図の下地）は背景色に合成する。
            let over = |c: u8, bg: u32| (c as u32 * a + bg * (255 - a)) / 255;
            r += over(raster.rgba[i], BACKGROUND >> 16 & 0xFF);
            g += over(raster.rgba[i + 1], BACKGROUND >> 8 & 0xFF);
            b += over(raster.rgba[i + 2], BACKGROUND & 0xFF);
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

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn natural_size_follows_render_and_window_scale() {
        // 2 倍で描いた 200x100 の画像は 100x50 ポイント。
        let r = solid(200, 100, 2.0, [0, 0, 0, 255]);
        assert_eq!(natural_size(&r, 1.0), (100.0, 50.0));
        assert_eq!(natural_size(&r, 2.0), (200.0, 100.0), "Retina window");
    }

    #[test]
    fn enlarging_samples_nearest_pixel() {
        // 左が黒、右が白の 2x1 画像を 4x2 に拡大すると、左 2 列が黒、右 2 列が白になる。
        let r = raster(2, 1, 1.0, vec![0, 0, 0, 255, 255, 255, 255, 255]);
        let mut dst = vec![0u32; 4 * 2];
        draw(&r, &mut dst, 4, 2, rect(0.0, 0.0, 4.0, 2.0));
        let row = vec![0x000000, 0x000000, 0xFFFFFF, 0xFFFFFF];
        assert_eq!(dst, [row.clone(), row].concat());
    }

    #[test]
    fn shrinking_averages_and_leaves_background_around() {
        // 左半分が黒、右半分が白の 4x2 画像を 2x1 に縮めると、黒と白の 2 画素になる。
        let mut px = Vec::new();
        for _ in 0..2 {
            px.extend([
                0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255,
            ]);
        }
        let r = raster(4, 2, 1.0, px);
        let mut dst = vec![0u32; 2 * 3];
        draw(&r, &mut dst, 2, 3, rect(0.0, 1.0, 2.0, 1.0));
        assert_eq!(
            dst,
            vec![
                BACKGROUND, BACKGROUND, 0x000000, 0xFFFFFF, BACKGROUND, BACKGROUND
            ]
        );
    }

    #[test]
    fn transparent_pixels_take_the_background_color() {
        let r = raster(2, 1, 1.0, vec![0, 0, 0, 0, 0, 0, 0, 255]);
        let mut dst = vec![0u32; 2];
        draw(&r, &mut dst, 2, 1, rect(0.0, 0.0, 2.0, 1.0));
        assert_eq!(dst, vec![BACKGROUND, 0x000000]);
    }

    #[test]
    fn converts_rgba_to_rgb() {
        let r = solid(1, 1, 1.0, [0x12, 0x34, 0x56, 255]);
        let mut dst = vec![0u32; 1];
        draw(&r, &mut dst, 1, 1, rect(0.0, 0.0, 1.0, 1.0));
        assert_eq!(dst, vec![0x123456]);
    }

    #[test]
    fn draw_crops_an_image_larger_than_the_window() {
        // 左が黒、右が白の 2x1 画像を 8x2 に拡大し、左に 2 画素ずらして 4x2 のウィンドウに描く。
        let r = raster(2, 1, 1.0, vec![0, 0, 0, 255, 255, 255, 255, 255]);
        let mut dst = vec![0u32; 4 * 2];
        draw(&r, &mut dst, 4, 2, rect(-2.0, 0.0, 8.0, 2.0));
        let row = vec![0x000000, 0x000000, 0xFFFFFF, 0xFFFFFF];
        assert_eq!(dst, [row.clone(), row].concat());
    }

    #[test]
    fn draw_outside_the_window_leaves_background() {
        let r = solid(2, 2, 1.0, [0, 0, 0, 255]);
        let mut dst = vec![0u32; 4];
        draw(&r, &mut dst, 2, 2, rect(5.0, 0.0, 2.0, 2.0));
        assert_eq!(dst, vec![BACKGROUND; 4]);
    }

    #[test]
    fn empty_image_or_rect_leaves_background() {
        let cases = [
            (raster(0, 10, 1.0, Vec::new()), rect(0.0, 0.0, 2.0, 2.0)),
            (raster(10, 0, 1.0, Vec::new()), rect(0.0, 0.0, 2.0, 2.0)),
            // 端数の位置なら、幅や高さが 0 でもウィンドウの画素に掛かる。
            (solid(2, 2, 1.0, [0, 0, 0, 255]), rect(0.5, 0.0, 0.0, 2.0)),
            (solid(2, 2, 1.0, [0, 0, 0, 255]), rect(0.0, 0.5, 2.0, 0.0)),
        ];
        for (r, area) in cases {
            let mut dst = vec![0u32; 4];
            draw(&r, &mut dst, 2, 2, area);
            assert_eq!(dst, vec![BACKGROUND; 4], "{area:?}");
        }
    }

    #[test]
    fn zero_sized_destination_is_fine() {
        let r = solid(10, 10, 1.0, [0, 0, 0, 255]);
        let mut dst: Vec<u32> = Vec::new();
        draw(&r, &mut dst, 0, 0, rect(0.0, 0.0, 10.0, 10.0));
    }
}
