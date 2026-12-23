//! 拡大・縮小と表示範囲の移動。
//!
//! 倍率は「図の等倍（ウィンドウの倍率で換算した物理画素）」に対する比で持つ。
//! 何も操作していないあいだはウィンドウに合わせ（フィット）、操作すると倍率を固定する。
//! 表示範囲は、画像の中心がウィンドウの中心からどれだけずれているか（物理画素）で持つ。

use winit::event::{MouseScrollDelta, TouchPhase};
use winit::keyboard::{Key, ModifiersState};

/// 1 回のキー操作や、スクロールの 1 行で変える倍率。
pub const ZOOM_STEP: f64 = 1.25;
/// 操作で変えられる倍率の下限と上限（図の等倍に対する比）。
/// ウィンドウに合わせた倍率や今の倍率がこの外にあるときは、範囲をそこまで広げる。
pub const MIN_ZOOM: f64 = 0.1;
pub const MAX_ZOOM: f64 = 8.0;
const LINE_SCROLL_POINTS: f64 = 40.0;

/// 表示の操作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewCommand {
    ZoomIn,
    ZoomOut,
    /// ウィンドウに合わせる（表示範囲の移動も戻す）。
    Fit,
}

/// ショートカットの修飾キーか。Cmd と Ctrl のどちらでも受ける。
pub fn is_command(modifiers: ModifiersState) -> bool {
    modifiers.super_key() || modifiers.control_key()
}

/// Cmd か Ctrl と組み合わせたキーを操作に変える。
/// 拡大は `+`・`=`（US 配列で Shift なしの +）・`;`（JIS 配列の + のキー）で受ける。
pub fn command_for_key(key: &Key, modifiers: ModifiersState) -> Option<ViewCommand> {
    if !is_command(modifiers) {
        return None;
    }
    match key {
        Key::Character(c) => match c.as_str() {
            "+" | "=" | ";" => Some(ViewCommand::ZoomIn),
            "-" => Some(ViewCommand::ZoomOut),
            "0" => Some(ViewCommand::Fit),
            _ => None,
        },
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollAction {
    /// 表示範囲を動かす量（物理画素）。
    Pan(f64, f64),
    /// 今の倍率に掛ける値。
    Zoom(f64),
}

/// トラックパッドでは、指を動かし始めたときの Cmd で移動か拡大・縮小かを決め、指を離すまで変えない。
/// 指を離した後の慣性では、移動だけを続ける。拡大・縮小も続けると、Cmd + 0 で合わせた直後に倍率が変わってしまう。
#[derive(Debug, Default)]
pub struct Scroll {
    zooms: bool,
    /// 開始と終了の届かないマウスホイールでは false のまま。
    fingers_down: bool,
}

impl Scroll {
    /// Ctrl + スクロールは macOS の画面全体の拡大に割り当てられることがあるので、キー操作と違って Ctrl では拡大・縮小しない。
    pub fn action(
        &mut self,
        delta: MouseScrollDelta,
        phase: TouchPhase,
        is_momentum: bool,
        modifiers: ModifiersState,
        window_scale: f64,
    ) -> Option<ScrollAction> {
        if is_momentum {
            if self.zooms {
                return None;
            }
        } else {
            if phase == TouchPhase::Started || !self.fingers_down {
                self.zooms = modifiers.super_key();
            }
            match phase {
                TouchPhase::Started => self.fingers_down = true,
                TouchPhase::Ended | TouchPhase::Cancelled => self.fingers_down = false,
                TouchPhase::Moved => {}
            }
        }

        let line_pixels = LINE_SCROLL_POINTS * window_scale;
        let (dx, dy) = match delta {
            MouseScrollDelta::LineDelta(x, y) => (x as f64 * line_pixels, y as f64 * line_pixels),
            MouseScrollDelta::PixelDelta(p) => (p.x, p.y),
        };
        Some(if self.zooms {
            ScrollAction::Zoom(ZOOM_STEP.powf(dy / line_pixels))
        } else {
            ScrollAction::Pan(dx, dy)
        })
    }
}

/// 物理画素での矩形。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// 表示の状態。
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    /// None ならウィンドウに合わせる。
    zoom: Option<f64>,
    /// 画像の中心のずれ（物理画素）。
    offset: (f64, f64),
    /// ウィンドウに合わせるとき、等倍より大きくするか（通常表示は真、一時表示は偽）。
    fit_enlarges: bool,
}

impl View {
    pub fn new(fit_enlarges: bool) -> Self {
        Self {
            zoom: None,
            offset: (0.0, 0.0),
            fit_enlarges,
        }
    }

    /// `natural` は図の等倍の大きさ、`window` はウィンドウの大きさ（どちらも物理画素）。
    pub fn fit_zoom(&self, natural: (f64, f64), window: (f64, f64)) -> f64 {
        let fit = (window.0 / natural.0).min(window.1 / natural.1);
        if self.fit_enlarges { fit } else { fit.min(1.0) }
    }

    /// 今の倍率。
    pub fn zoom(&self, natural: (f64, f64), window: (f64, f64)) -> f64 {
        self.zoom.unwrap_or_else(|| self.fit_zoom(natural, window))
    }

    pub fn apply(&mut self, command: ViewCommand, natural: (f64, f64), window: (f64, f64)) {
        let current = self.zoom(natural, window);
        let next = match command {
            ViewCommand::ZoomIn => current * ZOOM_STEP,
            ViewCommand::ZoomOut => current / ZOOM_STEP,
            ViewCommand::Fit => {
                *self = Self::new(self.fit_enlarges);
                return;
            }
        };
        self.zoom_to(next, None, natural, window);
    }

    /// `anchor`（ウィンドウ内の物理画素）に見えている点を保つ。
    /// `anchor` が None ならウィンドウの中心を使う。
    /// 図の端がウィンドウの内側に入るときは、端に寄せる分だけ動く。
    /// `factor` が 1 なら何もせず、ウィンドウに合わせた状態も保つ。
    pub fn zoom_by(
        &mut self,
        factor: f64,
        anchor: Option<(f64, f64)>,
        natural: (f64, f64),
        window: (f64, f64),
    ) {
        if factor == 1.0 {
            return;
        }
        let current = self.zoom(natural, window);
        self.zoom_to(current * factor, anchor, natural, window);
    }

    /// `anchor` に見えている点を保ったまま倍率を変える（端に寄せる分を除く）。
    fn zoom_to(
        &mut self,
        zoom: f64,
        anchor: Option<(f64, f64)>,
        natural: (f64, f64),
        window: (f64, f64),
    ) {
        // 大きさ 0 のウィンドウや、壊れた倍率では、状態を壊さないよう何もしない。
        let sizes = [natural.0, natural.1, window.0, window.1];
        if !(zoom.is_finite() && zoom > 0.0 && sizes.iter().all(|v| v.is_finite() && *v > 0.0)) {
            return;
        }
        let anchor = anchor.unwrap_or((window.0 / 2.0, window.1 / 2.0));
        let current = self.zoom(natural, window);
        // 今の倍率やフィットの倍率が範囲の外でも、操作と逆の向きへ動かさず、フィットまでは戻れるようにする。
        let fit = self.fit_zoom(natural, window);
        let next = zoom.clamp(
            MIN_ZOOM.min(current).min(fit),
            MAX_ZOOM.max(current).max(fit),
        );
        let ratio = next / current;
        // 画像の中心から anchor までの距離が ratio 倍になるよう、中心を動かす。
        let center = (
            window.0 / 2.0 + self.offset.0,
            window.1 / 2.0 + self.offset.1,
        );
        let new_center = (
            anchor.0 - (anchor.0 - center.0) * ratio,
            anchor.1 - (anchor.1 - center.1) * ratio,
        );
        self.offset = (new_center.0 - window.0 / 2.0, new_center.1 - window.1 / 2.0);
        self.zoom = Some(next);
        self.clamp_offset(natural, window);
    }

    /// 表示範囲を物理画素で動かす。正の値で画像が右・下へ動く（ドラッグした向き）。
    pub fn pan(&mut self, dx: f64, dy: f64, natural: (f64, f64), window: (f64, f64)) {
        self.offset = (self.offset.0 + dx, self.offset.1 + dy);
        self.clamp_offset(natural, window);
    }

    /// 画像がウィンドウより大きい向きだけ動かせ、端より内側へは動かさない。
    fn clamp_offset(&mut self, natural: (f64, f64), window: (f64, f64)) {
        let zoom = self.zoom(natural, window);
        let limit = |image: f64, win: f64| ((image - win) / 2.0).max(0.0);
        let lx = limit(natural.0 * zoom, window.0);
        let ly = limit(natural.1 * zoom, window.1);
        self.offset = (self.offset.0.clamp(-lx, lx), self.offset.1.clamp(-ly, ly));
    }

    /// 画像を描く位置と大きさ。ウィンドウの大きさが変わったときも端からはみ出さないよう詰める。
    pub fn image_rect(&mut self, natural: (f64, f64), window: (f64, f64)) -> Rect {
        self.clamp_offset(natural, window);
        let zoom = self.zoom(natural, window);
        let (width, height) = (natural.0 * zoom, natural.1 * zoom);
        Rect {
            x: (window.0 - width) / 2.0 + self.offset.0,
            y: (window.1 - height) / 2.0 + self.offset.1,
            width,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NATURAL: (f64, f64) = (200.0, 100.0);
    const WINDOW: (f64, f64) = (400.0, 400.0);

    fn ch(c: &str) -> Key {
        Key::Character(c.into())
    }

    #[test]
    fn keys_map_to_commands_only_with_command_or_control() {
        for c in ["+", "=", ";"] {
            assert_eq!(
                command_for_key(&ch(c), ModifiersState::SUPER),
                Some(ViewCommand::ZoomIn)
            );
        }
        assert_eq!(
            command_for_key(&ch("-"), ModifiersState::SUPER),
            Some(ViewCommand::ZoomOut)
        );
        assert_eq!(
            command_for_key(&ch("0"), ModifiersState::CONTROL),
            Some(ViewCommand::Fit)
        );
        assert_eq!(command_for_key(&ch("+"), ModifiersState::empty()), None);
        assert_eq!(command_for_key(&ch("w"), ModifiersState::SUPER), None);
    }

    #[test]
    fn command_modifier_is_cmd_or_ctrl() {
        assert!(is_command(ModifiersState::SUPER));
        assert!(is_command(ModifiersState::CONTROL));
        assert!(!is_command(ModifiersState::SHIFT | ModifiersState::ALT));
    }

    #[test]
    fn zoom_never_goes_against_the_command_when_fit_is_out_of_range() {
        // 小さな図を大きなウィンドウに合わせると、倍率は上限の 8 を超える。
        let tiny = (20.0, 10.0);
        let mut v = View::new(true);
        let fit = v.zoom(tiny, WINDOW);
        assert_eq!(fit, 20.0);
        v.apply(ViewCommand::ZoomIn, tiny, WINDOW);
        assert_eq!(
            v.zoom(tiny, WINDOW),
            fit,
            "zoom in must not shrink the image"
        );
        v.apply(ViewCommand::ZoomOut, tiny, WINDOW);
        assert_eq!(v.zoom(tiny, WINDOW), fit / ZOOM_STEP);
        v.apply(ViewCommand::ZoomIn, tiny, WINDOW);
        assert_eq!(v.zoom(tiny, WINDOW), fit, "zoom in goes back to the fit");

        // 大きな図を一時表示で縮めると、倍率は下限の 0.1 を下回る。
        let huge = (10_000.0, 100.0);
        let mut v = View::new(false);
        let fit = v.zoom(huge, WINDOW);
        assert_eq!(fit, 0.04);
        v.apply(ViewCommand::ZoomOut, huge, WINDOW);
        assert_eq!(
            v.zoom(huge, WINDOW),
            fit,
            "zoom out must not enlarge the image"
        );
        v.apply(ViewCommand::ZoomIn, huge, WINDOW);
        assert_eq!(v.zoom(huge, WINDOW), fit * ZOOM_STEP);
        v.apply(ViewCommand::ZoomOut, huge, WINDOW);
        assert_eq!(v.zoom(huge, WINDOW), fit, "zoom out goes back to the fit");
    }

    #[test]
    fn zoom_by_keeps_the_point_under_the_anchor() {
        let mut v = View::new(true);
        v.zoom_by(2.0, None, NATURAL, WINDOW); // 800x400
        let anchor = (300.0, 250.0);
        // anchor に見えている点の、画像の中での割合。
        let fraction = |r: Rect| ((anchor.0 - r.x) / r.width, (anchor.1 - r.y) / r.height);
        let before = fraction(v.image_rect(NATURAL, WINDOW));
        v.zoom_by(1.5, Some(anchor), NATURAL, WINDOW);
        let after = fraction(v.image_rect(NATURAL, WINDOW));
        assert!((before.0 - after.0).abs() < 1e-9, "{before:?} vs {after:?}");
        assert!((before.1 - after.1).abs() < 1e-9, "{before:?} vs {after:?}");
    }

    #[test]
    fn fit_enlarges_only_when_allowed() {
        assert_eq!(View::new(true).zoom(NATURAL, WINDOW), 2.0);
        assert_eq!(View::new(false).zoom(NATURAL, WINDOW), 1.0);
    }

    #[test]
    fn fit_uses_the_tighter_side() {
        // 縦長の図は高さで倍率が決まる。
        assert_eq!(View::new(true).zoom((100.0, 800.0), WINDOW), 0.5);
        assert_eq!(View::new(true).zoom((800.0, 100.0), WINDOW), 0.5);
    }

    #[test]
    fn zoom_out_after_the_window_grows_does_not_enlarge() {
        // 一時表示で大きな図をフィット（0.04）から 1 段拡大して 0.05 に固定する。
        let huge = (10_000.0, 100.0);
        let mut v = View::new(false);
        v.apply(ViewCommand::ZoomIn, huge, WINDOW);
        assert_eq!(v.zoom(huge, WINDOW), 0.05);
        // ウィンドウが広がってフィットが 0.08 になっても、縮小の操作で 0.05 より大きくしない。
        let wide = (800.0, 400.0);
        v.apply(ViewCommand::ZoomOut, huge, wide);
        assert!(v.zoom(huge, wide) <= 0.05, "{}", v.zoom(huge, wide));
    }

    #[test]
    fn zoom_in_after_the_window_shrinks_does_not_reduce() {
        // 通常表示で小さな図を 8 より大きい倍率に固定する。
        let tiny = (20.0, 10.0);
        let mut v = View::new(true);
        v.apply(ViewCommand::ZoomIn, tiny, (400.0, 400.0));
        let fixed = v.zoom(tiny, (400.0, 400.0));
        assert!(fixed > MAX_ZOOM, "{fixed}");
        // ウィンドウが縮んでフィットが 10 に下がっても、拡大の操作で倍率を下げない。
        let small = (200.0, 200.0);
        v.apply(ViewCommand::ZoomIn, tiny, small);
        assert!(v.zoom(tiny, small) >= fixed, "{}", v.zoom(tiny, small));
    }

    #[test]
    fn broken_factor_or_empty_window_keeps_the_view() {
        let mut v = View::new(true);
        v.apply(ViewCommand::ZoomIn, NATURAL, WINDOW);
        let before = (v.zoom(NATURAL, WINDOW), v.offset);
        for factor in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
            v.zoom_by(factor, None, NATURAL, WINDOW);
            assert_eq!((v.zoom(NATURAL, WINDOW), v.offset), before, "{factor}");
        }
        v.zoom_by(1.25, None, NATURAL, (0.0, 0.0));
        assert_eq!((v.zoom(NATURAL, WINDOW), v.offset), before);
    }

    #[test]
    fn zoom_steps_from_the_current_scale_and_fit_resets() {
        let mut v = View::new(true);
        v.apply(ViewCommand::ZoomIn, NATURAL, WINDOW);
        assert_eq!(v.zoom(NATURAL, WINDOW), 2.0 * ZOOM_STEP);
        v.apply(ViewCommand::ZoomOut, NATURAL, WINDOW);
        v.apply(ViewCommand::ZoomOut, NATURAL, WINDOW);
        assert!((v.zoom(NATURAL, WINDOW) - 2.0 / ZOOM_STEP).abs() < 1e-9);
        v.pan(10.0, 0.0, NATURAL, WINDOW);
        v.apply(ViewCommand::Fit, NATURAL, WINDOW);
        assert_eq!(v, View::new(true));
    }

    #[test]
    fn zoom_is_clamped() {
        let mut v = View::new(true);
        for _ in 0..100 {
            v.apply(ViewCommand::ZoomIn, NATURAL, WINDOW);
        }
        assert_eq!(v.zoom(NATURAL, WINDOW), MAX_ZOOM);
        for _ in 0..100 {
            v.apply(ViewCommand::ZoomOut, NATURAL, WINDOW);
        }
        assert_eq!(v.zoom(NATURAL, WINDOW), MIN_ZOOM);
    }

    #[test]
    fn image_smaller_than_window_stays_centered_and_cannot_pan() {
        let mut v = View::new(false);
        v.pan(50.0, 50.0, NATURAL, WINDOW);
        assert_eq!(
            v.image_rect(NATURAL, WINDOW),
            Rect {
                x: 100.0,
                y: 150.0,
                width: 200.0,
                height: 100.0
            }
        );
    }

    #[test]
    fn pan_is_limited_to_the_image_edges() {
        let mut v = View::new(true);
        v.zoom_by(4.0, None, NATURAL, WINDOW); // 1600x800 の画像を 400x400 のウィンドウで見る
        v.pan(10_000.0, -10_000.0, NATURAL, WINDOW);
        let r = v.image_rect(NATURAL, WINDOW);
        assert_eq!(
            (r.x, r.y),
            (0.0, -400.0),
            "left edge and bottom edge reached"
        );
        assert_eq!((r.width, r.height), (1600.0, 800.0));
    }

    #[test]
    fn zoom_keeps_the_point_at_the_window_center() {
        let mut v = View::new(true);
        v.zoom_by(2.0, None, NATURAL, WINDOW); // 800x400
        v.pan(100.0, 0.0, NATURAL, WINDOW);
        // 中心に見えている点の、画像の左端からの割合。
        let center_fraction = |r: Rect| (WINDOW.0 / 2.0 - r.x) / r.width;
        let before = center_fraction(v.image_rect(NATURAL, WINDOW));
        v.apply(ViewCommand::ZoomIn, NATURAL, WINDOW);
        let after = center_fraction(v.image_rect(NATURAL, WINDOW));
        assert!((before - after).abs() < 1e-9, "{before} vs {after}");
    }

    #[test]
    fn widening_the_window_pulls_the_image_back_inside() {
        let mut v = View::new(true);
        v.zoom_by(4.0, None, NATURAL, WINDOW);
        v.pan(-10_000.0, 0.0, NATURAL, WINDOW);
        let wide = (1200.0, 400.0);
        let r = v.image_rect(NATURAL, wide);
        assert_eq!(r.x + r.width, wide.0, "right edge stays at the window edge");
    }

    const HIGH_DPI_WINDOW_SCALE: f64 = 2.0;

    fn lines(x: f32, y: f32) -> MouseScrollDelta {
        MouseScrollDelta::LineDelta(x, y)
    }

    fn pixels(x: f64, y: f64) -> MouseScrollDelta {
        MouseScrollDelta::PixelDelta((x, y).into())
    }

    const OTHER_THAN_CMD: [ModifiersState; 4] = [
        ModifiersState::empty(),
        ModifiersState::CONTROL,
        ModifiersState::SHIFT,
        ModifiersState::ALT,
    ];

    fn wheel(
        scroll: &mut Scroll,
        delta: MouseScrollDelta,
        modifiers: ModifiersState,
    ) -> Option<ScrollAction> {
        scroll.action(
            delta,
            TouchPhase::Moved,
            false,
            modifiers,
            HIGH_DPI_WINDOW_SCALE,
        )
    }

    fn cmd_scroll_factor(delta: MouseScrollDelta) -> f64 {
        match wheel(&mut Scroll::default(), delta, ModifiersState::SUPER) {
            Some(ScrollAction::Zoom(factor)) => factor,
            action => panic!("{delta:?} did not zoom: {action:?}"),
        }
    }

    #[test]
    fn scroll_without_cmd_pans() {
        for modifiers in OTHER_THAN_CMD {
            assert_eq!(
                wheel(&mut Scroll::default(), lines(1.0, -2.0), modifiers),
                Some(ScrollAction::Pan(80.0, -160.0)),
                "{modifiers:?}"
            );
            assert_eq!(
                wheel(&mut Scroll::default(), pixels(30.0, -12.0), modifiers),
                Some(ScrollAction::Pan(30.0, -12.0)),
                "{modifiers:?}"
            );
        }
    }

    #[test]
    fn cmd_scroll_zooms_even_with_other_modifiers() {
        for others in OTHER_THAN_CMD {
            assert_eq!(
                wheel(
                    &mut Scroll::default(),
                    lines(0.0, 1.0),
                    ModifiersState::SUPER | others
                ),
                Some(ScrollAction::Zoom(ZOOM_STEP)),
                "{others:?}"
            );
        }
    }

    #[test]
    fn cmd_scroll_zooms_in_for_positive_and_out_for_negative_vertical_movement() {
        for (delta, expected) in [
            (lines(0.0, 1.0), ZOOM_STEP),
            (lines(0.0, 2.0), ZOOM_STEP * ZOOM_STEP),
            (lines(0.0, -1.0), 1.0 / ZOOM_STEP),
            (lines(5.0, 1.0), ZOOM_STEP),
            (pixels(0.0, 80.0), ZOOM_STEP),
            (pixels(0.0, -80.0), 1.0 / ZOOM_STEP),
            (pixels(300.0, 80.0), ZOOM_STEP),
        ] {
            let factor = cmd_scroll_factor(delta);
            assert!((factor - expected).abs() < 1e-9, "{delta:?}: {factor}");
        }
    }

    #[test]
    fn fine_cmd_scrolls_add_up_to_the_same_zoom_as_one_line() {
        let mut v = View::new(true);
        let fit = v.zoom(NATURAL, WINDOW);
        for _ in 0..80 {
            v.zoom_by(cmd_scroll_factor(pixels(0.0, 1.0)), None, NATURAL, WINDOW);
        }
        let zoom = v.zoom(NATURAL, WINDOW);
        assert!((zoom - fit * ZOOM_STEP).abs() < 1e-9, "{zoom}");
    }

    #[test]
    fn cmd_scroll_without_vertical_movement_keeps_fitting_the_window() {
        let mut v = View::new(true);
        for delta in [pixels(0.0, 0.0), pixels(30.0, 0.0), lines(1.0, 0.0)] {
            v.zoom_by(
                cmd_scroll_factor(delta),
                Some((10.0, 10.0)),
                NATURAL,
                WINDOW,
            );
            assert_eq!(v.zoom(NATURAL, (800.0, 800.0)), 4.0, "{delta:?}");
        }
    }

    const NO_MODIFIER: ModifiersState = ModifiersState::empty();
    const CMD: ModifiersState = ModifiersState::SUPER;
    const SWIPE_PAN: Option<ScrollAction> = Some(ScrollAction::Pan(0.0, 80.0));
    const SWIPE_ZOOM: Option<ScrollAction> = Some(ScrollAction::Zoom(ZOOM_STEP));

    fn fingers(
        scroll: &mut Scroll,
        phase: TouchPhase,
        modifiers: ModifiersState,
    ) -> Option<ScrollAction> {
        scroll.action(
            pixels(0.0, 80.0),
            phase,
            false,
            modifiers,
            HIGH_DPI_WINDOW_SCALE,
        )
    }

    fn momentum(
        scroll: &mut Scroll,
        phase: TouchPhase,
        modifiers: ModifiersState,
    ) -> Option<ScrollAction> {
        scroll.action(
            pixels(0.0, 80.0),
            phase,
            true,
            modifiers,
            HIGH_DPI_WINDOW_SCALE,
        )
    }

    #[test]
    fn pressing_or_releasing_cmd_after_fingers_start_moving_does_not_switch_the_action() {
        for (at_start, later, expected) in [
            (NO_MODIFIER, CMD, SWIPE_PAN),
            (CMD, NO_MODIFIER, SWIPE_ZOOM),
        ] {
            let mut scroll = Scroll::default();
            assert_eq!(
                fingers(&mut scroll, TouchPhase::Started, at_start),
                expected
            );
            assert_eq!(fingers(&mut scroll, TouchPhase::Moved, later), expected);
            assert_eq!(fingers(&mut scroll, TouchPhase::Ended, later), expected);
        }
    }

    // 指を置いただけのときと動かし始めたときの両方で、開始が届く。
    #[test]
    fn cmd_pressed_or_released_between_resting_and_moving_fingers_decides_the_action() {
        for (at_rest, at_move, expected) in [
            (NO_MODIFIER, CMD, SWIPE_ZOOM),
            (CMD, NO_MODIFIER, SWIPE_PAN),
        ] {
            let mut scroll = Scroll::default();
            fingers(&mut scroll, TouchPhase::Started, at_rest);
            assert_eq!(fingers(&mut scroll, TouchPhase::Started, at_move), expected);
        }
    }

    #[test]
    fn momentum_continues_a_pan_but_not_a_zoom_whatever_cmd_is() {
        for (at_start, expected) in [(NO_MODIFIER, SWIPE_PAN), (CMD, None)] {
            for later in [NO_MODIFIER, CMD] {
                let mut scroll = Scroll::default();
                fingers(&mut scroll, TouchPhase::Started, at_start);
                fingers(&mut scroll, TouchPhase::Ended, later);
                for phase in [TouchPhase::Started, TouchPhase::Moved, TouchPhase::Ended] {
                    assert_eq!(
                        momentum(&mut scroll, phase, later),
                        expected,
                        "{at_start:?} then {later:?}, {phase:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_wheel_or_new_swipe_after_a_swipe_follows_the_current_cmd() {
        for finish in [TouchPhase::Ended, TouchPhase::Cancelled] {
            for (before, now, expected) in [
                (NO_MODIFIER, CMD, SWIPE_ZOOM),
                (CMD, NO_MODIFIER, SWIPE_PAN),
            ] {
                let mut scroll = Scroll::default();
                fingers(&mut scroll, TouchPhase::Started, before);
                fingers(&mut scroll, finish, before);
                assert_eq!(wheel(&mut scroll, pixels(0.0, 80.0), now), expected);
                assert_eq!(fingers(&mut scroll, TouchPhase::Started, now), expected);
            }
        }
    }
}
