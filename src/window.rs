//! 図を表示するウィンドウ（通常表示と一時表示）。
//!
//! 通常表示で図を等倍より大きく（ウィンドウいっぱいまで）合わせるのは、タイル型のウィンドウマネージャーで
//! 大きく配置されたときに図が小さいままにならないようにするため。

use std::num::NonZeroU32;
use std::rc::Rc;

use anyhow::{Result, anyhow};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowAttributes, WindowId, WindowLevel};

use crate::blit;
use crate::render::Raster;
use crate::view::{self, Scroll, ScrollAction, View};

/// 表示モード。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Transient,
}

/// ウィンドウを閉じた理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseReason {
    /// 閉じるボタン、Cmd+W、Cmd+Q、ESC など、このウィンドウでの操作。
    Dismissed,
    /// ほかのアプリやウィンドウにフォーカスが移った（一時表示のみ）。
    FocusLost,
}

/// キー入力とフォーカスの変化から、閉じるかどうかを決める。ウィンドウなしでテストできるよう分けている。
#[derive(Debug, Clone)]
pub struct ClosePolicy {
    mode: Mode,
    has_been_focused: bool,
    closed: Option<CloseReason>,
}

impl ClosePolicy {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            has_been_focused: false,
            closed: None,
        }
    }

    pub fn on_key(&self, key: &Key, modifiers: ModifiersState) -> Option<CloseReason> {
        let command = view::is_command(modifiers);
        match key {
            Key::Named(NamedKey::Escape) if self.mode == Mode::Transient => {
                Some(CloseReason::Dismissed)
            }
            Key::Character(c)
                if command && (c.eq_ignore_ascii_case("w") || c.eq_ignore_ascii_case("q")) =>
            {
                Some(CloseReason::Dismissed)
            }
            _ => None,
        }
    }

    /// 一度もフォーカスを得ていないうちのフォーカス喪失では閉じない。
    /// 起動直後に前面へ出られなかった場合に、表示される前に消えるのを防ぐ。
    pub fn on_focus(&mut self, focused: bool) -> Option<CloseReason> {
        if focused {
            self.has_been_focused = true;
            None
        } else if self.mode == Mode::Transient && self.has_been_focused {
            Some(CloseReason::FocusLost)
        } else {
            None
        }
    }

    /// 閉じた理由を記録する。最初の理由を残す。
    /// ESC でウィンドウを隠した後に届くフォーカス喪失で、理由が上書きされないようにするため。
    pub fn record_close(&mut self, reason: CloseReason) {
        self.closed.get_or_insert(reason);
    }

    /// 記録した閉じた理由。閉じずにイベントループが終わったときは None。
    pub fn close_reason(&self) -> Option<CloseReason> {
        self.closed
    }
}

pub struct ViewOptions {
    pub mode: Mode,
    pub title: String,
}

/// 指定の倍率で描き直す関数。拡大やウィンドウの拡大で、表示に要る画素数が手元の画像より多くなったときに、ぼやけないよう使う。
pub type Rerender = Box<dyn FnMut(f32) -> Result<Raster>>;

/// ウィンドウを開き、閉じられるまで戻らない。
pub fn run(raster: Raster, rerender: Rerender, options: ViewOptions) -> Result<()> {
    #[cfg(target_os = "macos")]
    let previous_app = crate::macos::PreviousApp::capture();
    // ウィンドウを閉じた後に入力メソッドが出す無害なログを、呼び出し元のターミナルに残さない。
    // ほかの出力（本当のエラーを含む）はそのまま流す。プロセスの終了前に外して流し切る。
    #[cfg(target_os = "macos")]
    let stderr_filter = crate::macos::StderrFilter::install();

    let mut builder = EventLoop::builder();
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        // 一時表示は Dock にアイコンを出さない。どちらのモードでも起動時に前面へ出る。
        let policy = match options.mode {
            Mode::Normal => ActivationPolicy::Regular,
            Mode::Transient => ActivationPolicy::Accessory,
        };
        builder.with_activation_policy(policy);
        builder.with_activate_ignoring_other_apps(true);
        // 既定のメニューは Cmd+Q をアプリの終了（terminate:）に結び付けていて、押すとこの関数に戻らずに
        // プロセスが終わる。標準エラーのつなぎ替えを外す処理と前面アプリへの復帰が飛ぶので、
        // メニューを作らず、Cmd+Q も ClosePolicy で受ける。Dock の「終了」やログアウトでの終了は
        // 今も terminate: を通るので、そのときはこの後始末は行われない。
        builder.with_default_menu(false);
    }
    let event_loop = builder
        .build()
        .map_err(|e| anyhow!("failed to start the window system: {e}"))?;

    let mut app = App {
        raster,
        rerenderer: Rerenderer::new(rerender),
        policy: ClosePolicy::new(options.mode),
        view: View::new(options.mode == Mode::Normal),
        options,
        modifiers: ModifiersState::empty(),
        pointer: Pointer::default(),
        scroll: Scroll::default(),
        state: None,
        error: None,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|e| anyhow!("window event loop failed: {e}"))?;
    #[cfg(target_os = "macos")]
    let reason = app.policy.close_reason().unwrap_or(CloseReason::Dismissed);
    #[cfg(target_os = "macos")]
    let mode = app.options.mode;
    let error = app.error.take();
    drop(app);
    // 前面アプリへの復帰で入力メソッドがログを書くことがあるので、復帰の後でつなぎ替えを外す。
    #[cfg(target_os = "macos")]
    {
        if should_reactivate_previous_app(mode, reason, error.is_some()) {
            previous_app.reactivate();
        }
        drop(stderr_filter);
    }
    match error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// 閉じた後に、起動前の前面アプリへ戻すか。
/// 外側をクリックして閉じたときは、クリックした先がすでに前面にあるので戻さない。
/// 失敗して終わったときは、エラーを読めるよう呼び出し元へ戻さない。
pub fn should_reactivate_previous_app(mode: Mode, reason: CloseReason, failed: bool) -> bool {
    !failed && mode == Mode::Transient && reason == CloseReason::Dismissed
}

/// 描き直す倍率。手元の画像の倍率（`current`）では、図の 1 単位あたりに要る画素数（`needed`）に
/// 足りないときだけ、余裕を持たせた倍率を返す。
/// `limited` は、手元の画像がすでに大きさの上限で縮められていること。そのときは描き直しても細かくならない。
/// 倍率そのものに上限は設けない。画像の大きさは merman の上限が抑える。
pub fn rerender_scale(needed: f32, current: f32, limited: bool) -> Option<f32> {
    if !limited && needed > current * 1.01 {
        Some(needed * 1.25)
    } else {
        None
    }
}

/// 描き直す関数を持ち、失敗したら以後は呼ばない。ウィンドウなしでテストできるよう分けている。
struct Rerenderer {
    rerender: Option<Rerender>,
}

impl Rerenderer {
    fn new(rerender: Rerender) -> Self {
        Self {
            rerender: Some(rerender),
        }
    }

    /// 要る画素数（`needed`）に手元の画像が足りなければ描き直し、新しい画像を返す。
    /// 失敗したら理由を 1 度だけ伝え、以後は手元の画像を拡大して使う。
    fn refresh(&mut self, raster: &Raster, needed: f32) -> Option<Raster> {
        let scale = rerender_scale(needed, raster.scale, raster.limited)?;
        let rerender = self.rerender.as_mut()?;
        match rerender(scale) {
            Ok(raster) => Some(raster),
            Err(e) => {
                eprintln!("mermaidpeek: could not re-render at a higher scale: {e:#}");
                self.rerender = None;
                None
            }
        }
    }
}

/// カーソルの位置とドラッグの状態（どちらも物理画素）。ウィンドウなしでテストできるよう分けている。
#[derive(Debug, Default)]
struct Pointer {
    /// まだ一度も動いていなければ None。
    cursor: Option<(f64, f64)>,
    /// 左ボタンを押しているあいだの、直前のカーソル位置。
    /// ウィンドウの外へ出ても、ボタンを離すかフォーカスを失うまで続ける。
    drag_from: Option<(f64, f64)>,
}

impl Pointer {
    fn cursor(&self) -> Option<(f64, f64)> {
        self.cursor
    }

    /// 押したときに位置が分かっていればドラッグを始め、離したら終える。
    fn on_button(&mut self, pressed: bool) {
        self.drag_from = self.cursor.filter(|_| pressed);
    }

    /// カーソルの移動。ドラッグ中なら、前の位置からの移動量を返す。
    fn on_move(&mut self, position: (f64, f64)) -> Option<(f64, f64)> {
        self.cursor = Some(position);
        let (x0, y0) = self.drag_from?;
        self.drag_from = Some(position);
        Some((position.0 - x0, position.1 - y0))
    }

    fn on_focus_lost(&mut self) {
        self.drag_from = None;
    }
}

struct WindowState {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

struct App {
    raster: Raster,
    rerenderer: Rerenderer,
    options: ViewOptions,
    policy: ClosePolicy,
    modifiers: ModifiersState,
    view: View,
    pointer: Pointer,
    scroll: Scroll,
    state: Option<WindowState>,
    error: Option<anyhow::Error>,
}

impl App {
    /// 図の等倍の大きさとウィンドウの大きさ（物理画素）。ウィンドウが無ければ None。
    fn geometry(&self) -> Option<((f64, f64), (f64, f64))> {
        let state = self.state.as_ref()?;
        let size = state.window.inner_size();
        let natural = blit::natural_size(&self.raster, state.window.scale_factor());
        Some((natural, (size.width as f64, size.height as f64)))
    }

    /// 表示の状態を変えて描き直す。
    fn update_view(&mut self, change: impl FnOnce(&mut View, (f64, f64), (f64, f64))) {
        if let Some((natural, window)) = self.geometry() {
            change(&mut self.view, natural, window);
            if let Some(state) = &self.state {
                state.window.request_redraw();
            }
        }
    }

    fn close(&mut self, event_loop: &ActiveEventLoop, reason: CloseReason) {
        self.policy.record_close(reason);
        if let Some(state) = &self.state {
            state.window.set_visible(false);
        }
        event_loop.exit();
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: anyhow::Error) {
        self.error = Some(error);
        event_loop.exit();
    }

    fn attributes(&self, event_loop: &ActiveEventLoop) -> WindowAttributes {
        let (image_w, image_h) = self.raster.logical_size();
        let monitor = event_loop
            .primary_monitor()
            .or_else(|| event_loop.available_monitors().next());
        // 画面の 9 割までに収める。
        let (max_w, max_h, scale, origin, screen) = match &monitor {
            Some(m) => {
                let s = m.scale_factor();
                let size = m.size().to_logical::<f64>(s);
                (
                    size.width * 0.9,
                    size.height * 0.9,
                    s,
                    m.position(),
                    Some(m.size()),
                )
            }
            None => (1600.0, 1000.0, 1.0, PhysicalPosition::new(0, 0), None),
        };
        let width = image_w.clamp(240.0, max_w.max(240.0));
        let height = image_h.clamp(160.0, max_h.max(160.0));

        let mut attrs = Window::default_attributes()
            .with_title(self.options.title.clone())
            .with_inner_size(LogicalSize::new(width, height))
            .with_active(true);
        if let Some(screen) = screen {
            let w = (width * scale) as i32;
            let h = (height * scale) as i32;
            attrs = attrs.with_position(PhysicalPosition::new(
                origin.x + (screen.width as i32 - w) / 2,
                origin.y + (screen.height as i32 - h) / 2,
            ));
        }
        if self.options.mode == Mode::Transient {
            attrs = attrs.with_window_level(WindowLevel::AlwaysOnTop);
            #[cfg(target_os = "macos")]
            {
                use winit::platform::macos::WindowAttributesExtMacOS;
                attrs = attrs
                    .with_titlebar_transparent(true)
                    .with_title_hidden(true)
                    .with_titlebar_buttons_hidden(true)
                    .with_fullsize_content_view(true)
                    // ドラッグは表示範囲の移動に使うので、背景のドラッグでウィンドウを動かさない。
                    .with_movable_by_window_background(false);
            }
        }
        attrs
    }

    fn redraw(&mut self) -> Result<()> {
        let Some(state) = self.state.as_mut() else {
            return Ok(());
        };
        let size = state.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        state
            .surface
            .resize(w, h)
            .map_err(|e| anyhow!("failed to resize the drawing surface: {e}"))?;
        let mut buffer = state
            .surface
            .buffer_mut()
            .map_err(|e| anyhow!("failed to get the drawing buffer: {e}"))?;
        let window_scale = state.window.scale_factor();
        let window = (w.get() as f64, h.get() as f64);
        let zoom = self
            .view
            .zoom(blit::natural_size(&self.raster, window_scale), window);
        // 図の 1 単位あたりに要る画素数が手元の画像より多ければ、余裕を持たせて描き直す。
        let needed = (window_scale * zoom) as f32;
        if let Some(raster) = self.rerenderer.refresh(&self.raster, needed) {
            self.raster = raster;
        }
        let rect = self
            .view
            .image_rect(blit::natural_size(&self.raster, window_scale), window);
        blit::draw(&self.raster, &mut buffer, w.get(), h.get(), rect);
        buffer
            .present()
            .map_err(|e| anyhow!("failed to present the drawing buffer: {e}"))?;
        Ok(())
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let attrs = self.attributes(event_loop);
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Rc::new(w),
            Err(e) => return self.fail(event_loop, anyhow!("failed to open a window: {e}")),
        };
        let context = match softbuffer::Context::new(window.clone()) {
            Ok(c) => c,
            Err(e) => {
                return self.fail(
                    event_loop,
                    anyhow!("failed to create a drawing context: {e}"),
                );
            }
        };
        let surface = match softbuffer::Surface::new(&context, window.clone()) {
            Ok(s) => s,
            Err(e) => {
                return self.fail(
                    event_loop,
                    anyhow!("failed to create a drawing surface: {e}"),
                );
            }
        };
        #[cfg(target_os = "macos")]
        if self.options.mode == Mode::Normal {
            crate::macos::set_app_icon();
        }
        window.focus_window();
        window.request_redraw();
        self.state = Some(WindowState { window, surface });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.close(event_loop, CloseReason::Dismissed),
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => {
                if let Some(reason) = self.policy.on_key(&logical_key, self.modifiers) {
                    self.close(event_loop, reason);
                } else if let Some(command) = view::command_for_key(&logical_key, self.modifiers) {
                    self.update_view(|v, n, w| v.apply(command, n, w));
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.pointer.on_button(state == ElementState::Pressed);
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some((dx, dy)) = self.pointer.on_move((position.x, position.y)) {
                    self.update_view(|v, n, w| v.pan(dx, dy, n, w));
                }
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                let scale = self.state.as_ref().map_or(1.0, |s| s.window.scale_factor());
                #[cfg(target_os = "macos")]
                let is_momentum = crate::macos::is_handling_momentum_scroll();
                #[cfg(not(target_os = "macos"))]
                let is_momentum = false;
                let Some(action) =
                    self.scroll
                        .action(delta, phase, is_momentum, self.modifiers, scale)
                else {
                    return;
                };
                let anchor = self.pointer.cursor();
                self.update_view(|v, n, w| match action {
                    ScrollAction::Pan(dx, dy) => v.pan(dx, dy, n, w),
                    ScrollAction::Zoom(factor) => v.zoom_by(factor, anchor, n, w),
                });
            }
            WindowEvent::PinchGesture { delta, .. } => {
                let anchor = self.pointer.cursor();
                self.update_view(|v, n, w| v.zoom_by(1.0 + delta, anchor, n, w));
            }
            WindowEvent::Focused(focused) => {
                if !focused {
                    self.pointer.on_focus_lost();
                }
                if let Some(reason) = self.policy.on_focus(focused) {
                    self.close(event_loop, reason);
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(state) = &self.state {
                    state.window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.redraw() {
                    self.fail(event_loop, e);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(c: &str) -> Key {
        Key::Character(c.into())
    }

    #[test]
    fn escape_closes_only_transient() {
        let esc = Key::Named(NamedKey::Escape);
        assert_eq!(
            ClosePolicy::new(Mode::Transient).on_key(&esc, ModifiersState::empty()),
            Some(CloseReason::Dismissed)
        );
        assert_eq!(
            ClosePolicy::new(Mode::Normal).on_key(&esc, ModifiersState::empty()),
            None
        );
    }

    #[test]
    fn command_w_and_q_close_both_modes() {
        for mode in [Mode::Normal, Mode::Transient] {
            let p = ClosePolicy::new(mode);
            assert_eq!(
                p.on_key(&ch("w"), ModifiersState::SUPER),
                Some(CloseReason::Dismissed)
            );
            assert_eq!(
                p.on_key(&ch("q"), ModifiersState::SUPER),
                Some(CloseReason::Dismissed)
            );
            // Shift を一緒に押すと大文字で届く。
            assert_eq!(
                p.on_key(&ch("W"), ModifiersState::SUPER | ModifiersState::SHIFT),
                Some(CloseReason::Dismissed)
            );
            assert_eq!(
                p.on_key(&ch("Q"), ModifiersState::SUPER | ModifiersState::SHIFT),
                Some(CloseReason::Dismissed)
            );
            assert_eq!(p.on_key(&ch("w"), ModifiersState::empty()), None);
            assert_eq!(p.on_key(&ch("x"), ModifiersState::SUPER), None);
        }
    }

    #[test]
    fn control_w_and_q_also_close() {
        let p = ClosePolicy::new(Mode::Normal);
        assert_eq!(
            p.on_key(&ch("w"), ModifiersState::CONTROL),
            Some(CloseReason::Dismissed)
        );
        assert_eq!(
            p.on_key(&ch("q"), ModifiersState::CONTROL),
            Some(CloseReason::Dismissed)
        );
        assert_eq!(p.on_key(&ch("w"), ModifiersState::SHIFT), None);
    }

    #[test]
    fn reactivates_previous_app_only_when_transient_is_dismissed() {
        use CloseReason::{Dismissed, FocusLost};
        assert!(should_reactivate_previous_app(
            Mode::Transient,
            Dismissed,
            false
        ));
        assert!(!should_reactivate_previous_app(
            Mode::Transient,
            FocusLost,
            false
        ));
        assert!(!should_reactivate_previous_app(
            Mode::Normal,
            Dismissed,
            false
        ));
        assert!(
            !should_reactivate_previous_app(Mode::Transient, Dismissed, true),
            "stay on the error"
        );
    }

    #[test]
    fn first_close_reason_is_kept() {
        let mut p = ClosePolicy::new(Mode::Transient);
        p.on_focus(true);
        let esc = p.on_key(&Key::Named(NamedKey::Escape), ModifiersState::empty());
        p.record_close(esc.unwrap());
        // ESC でウィンドウを隠すとフォーカスが外れる。
        let lost = p.on_focus(false).unwrap();
        p.record_close(lost);
        assert_eq!(p.close_reason(), Some(CloseReason::Dismissed));
    }

    #[test]
    fn rerenders_only_when_more_pixels_are_needed() {
        assert_eq!(rerender_scale(2.0, 2.0, false), None);
        assert_eq!(
            rerender_scale(2.02, 2.0, false),
            None,
            "within 1% is close enough"
        );
        assert!(
            rerender_scale((2.0f32 * 1.01).next_up(), 2.0, false).is_some(),
            "just past 1%"
        );
        assert_eq!(rerender_scale(2.03, 2.0, false), Some(2.03 * 1.25));
        assert_eq!(
            rerender_scale(32.0, 2.0, false),
            Some(40.0),
            "no fixed cap on the scale"
        );
        assert_eq!(
            rerender_scale(4.0, 2.0, true),
            None,
            "the image is already at the size limit"
        );
    }

    #[test]
    fn transient_closes_on_focus_loss_after_being_focused() {
        let mut p = ClosePolicy::new(Mode::Transient);
        assert_eq!(p.on_focus(false), None, "never focused yet");
        assert_eq!(p.on_focus(true), None);
        assert_eq!(p.on_focus(false), Some(CloseReason::FocusLost));
    }

    #[test]
    fn normal_ignores_focus_loss() {
        let mut p = ClosePolicy::new(Mode::Normal);
        p.on_focus(true);
        assert_eq!(p.on_focus(false), None);
    }

    fn raster(scale: f32) -> Raster {
        Raster {
            width: 1,
            height: 1,
            scale,
            limited: false,
            rgba: vec![0, 0, 0, 255],
        }
    }

    #[test]
    fn rerenderer_stops_after_a_failure() {
        use std::cell::Cell;
        use std::rc::Rc;
        let calls = Rc::new(Cell::new(0));
        let counter = calls.clone();
        let mut r = Rerenderer::new(Box::new(move |_| {
            counter.set(counter.get() + 1);
            Err(anyhow!("out of memory"))
        }));
        assert!(r.refresh(&raster(1.0), 4.0).is_none());
        assert!(r.refresh(&raster(1.0), 4.0).is_none());
        assert_eq!(calls.get(), 1, "not called again after failing");
    }

    #[test]
    fn rerenderer_renders_only_when_needed() {
        let mut r = Rerenderer::new(Box::new(|scale| Ok(raster(scale))));
        assert!(r.refresh(&raster(2.0), 2.0).is_none());
        assert_eq!(r.refresh(&raster(2.0), 4.0).map(|r| r.scale), Some(5.0));
    }

    #[test]
    fn drag_pans_by_the_movement_until_released() {
        let mut p = Pointer::default();
        p.on_button(true);
        assert_eq!(p.on_move((10.0, 10.0)), None, "no position when pressed");
        p.on_button(true);
        assert_eq!(p.on_move((15.0, 8.0)), Some((5.0, -2.0)));
        assert_eq!(p.on_move((15.0, 9.0)), Some((0.0, 1.0)));
        p.on_button(false);
        assert_eq!(p.on_move((30.0, 30.0)), None, "released");
        assert_eq!(p.cursor(), Some((30.0, 30.0)));
    }

    #[test]
    fn focus_loss_ends_a_drag() {
        let mut p = Pointer::default();
        p.on_move((0.0, 0.0));
        p.on_button(true);
        p.on_focus_lost();
        assert_eq!(p.on_move((5.0, 5.0)), None);
    }
}
