//! macOS だけで使う処理。

use objc2::rc::Retained;
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};

/// 起動時に前面にあったアプリ（呼び出し元のターミナルなど）。
pub struct PreviousApp(Option<Retained<NSRunningApplication>>);

impl PreviousApp {
    /// 自分のウィンドウを出す前に呼ぶ。
    pub fn capture() -> Self {
        let frontmost = NSWorkspace::sharedWorkspace().frontmostApplication();
        let current = NSRunningApplication::currentApplication();
        // 自分自身が前面なら戻す先は無い。
        Self(frontmost.filter(|app| **app != *current))
    }

    /// 記録したアプリを前面に戻す。
    pub fn reactivate(&self) {
        if let Some(app) = &self.0 {
            app.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    }
}
