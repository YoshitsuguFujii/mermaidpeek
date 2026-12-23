//! macOS だけで使う処理。

use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSEventPhase, NSImage, NSRunningApplication,
    NSWorkspace,
};
use objc2_foundation::NSData;

/// アプリのアイコン（assets/icon.svg から scripts/make-icon.py で作ったもの）。
const ICON_ICNS: &[u8] = include_bytes!("../assets/mermaidpeek.icns");

/// Dock とアプリ切り替えに出すアイコンを設定する。
/// `.app` に入れずに実行したときも、汎用の「exec」アイコンの代わりにこのアイコンが出る。
/// メインスレッドで、ウィンドウの作成後（NSApplication の初期化後）に呼ぶ。
pub fn set_app_icon() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(ICON_ICNS);
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    // SAFETY: メインスレッドで、有効な NSImage を渡している。
    unsafe { app.setApplicationIconImage(Some(&image)) };
}

/// winit は慣性の開始と終了を、指の開始と終了と同じ値で伝えるので、元のイベントを見る。
pub fn is_handling_momentum_scroll() -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    NSApplication::sharedApplication(mtm)
        .currentEvent()
        .is_some_and(|event| event.momentumPhase() != NSEventPhase::None)
}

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

/// macOS の入力メソッド（InputMethodKit）が、ウィンドウを閉じた後に標準エラーへ書く
/// 「error messaging the mach port for IMKCFRunLoopWakeUpReliable」の行だけを取り除く。
///
/// この行は動作に影響しないが、呼び出し元のターミナルに毎回残る。
/// 標準エラーをパイプにつなぎ替え、この行以外はそのまま元の標準エラーへ流す。
pub struct StderrFilter {
    original: libc::c_int,
    reader: Option<std::thread::JoinHandle<()>>,
}

impl StderrFilter {
    /// つなぎ替えに失敗したときは何もせず None を返す（標準エラーはそのまま）。
    pub fn install() -> Option<Self> {
        // SAFETY: 標準エラー（fd 2）の複製とパイプの作成だけを行い、失敗時は作ったものを閉じる。
        unsafe {
            let original = libc::dup(libc::STDERR_FILENO);
            if original < 0 {
                return None;
            }
            let mut fds = [0 as libc::c_int; 2];
            if libc::pipe(fds.as_mut_ptr()) != 0 {
                libc::close(original);
                return None;
            }
            let (read_end, write_end) = (fds[0], fds[1]);
            // パイプの読み取り側と元の標準エラーの複製を、子プロセスへ引き継がない。
            // 書き込み側は fd 2 として引き継がれるが、このプログラムは子プロセスを起こさない。
            libc::fcntl(read_end, libc::F_SETFD, libc::FD_CLOEXEC);
            libc::fcntl(original, libc::F_SETFD, libc::FD_CLOEXEC);
            if libc::dup2(write_end, libc::STDERR_FILENO) < 0 {
                libc::close(read_end);
                libc::close(write_end);
                libc::close(original);
                return None;
            }
            libc::close(write_end);
            let forward = libc::fcntl(original, libc::F_DUPFD_CLOEXEC, 0);
            if forward < 0 {
                libc::dup2(original, libc::STDERR_FILENO);
                libc::close(original);
                libc::close(read_end);
                return None;
            }
            let reader = std::thread::spawn(move || {
                use std::io::{BufRead, Write};
                use std::os::fd::FromRawFd;
                let input = std::io::BufReader::new(std::fs::File::from_raw_fd(read_end));
                let mut out = std::fs::File::from_raw_fd(forward);
                let mut input = input;
                let mut line = Vec::new();
                // 区切りの改行ごと読み、元の出力に無かった改行は足さない。
                while matches!(input.read_until(b'\n', &mut line), Ok(n) if n > 0) {
                    if !is_imk_noise(&line) {
                        let _ = out.write_all(&line);
                    }
                    line.clear();
                }
            });
            Some(Self {
                original,
                reader: Some(reader),
            })
        }
    }
}

impl Drop for StderrFilter {
    fn drop(&mut self) {
        // 標準エラーを元に戻すとパイプの書き込み側が閉じ、読み取り側のスレッドが残りを流して終わる。
        // SAFETY: install で複製した fd を fd 2 に戻して閉じるだけ。
        unsafe {
            libc::dup2(self.original, libc::STDERR_FILENO);
            libc::close(self.original);
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn is_imk_noise(line: &[u8]) -> bool {
    const NEEDLE: &[u8] = b"error messaging the mach port for IMKCFRunLoopWakeUpReliable";
    line.windows(NEEDLE.len()).any(|w| w == NEEDLE)
}

#[cfg(test)]
mod tests {
    use super::is_imk_noise;

    #[test]
    fn matches_only_the_input_method_line() {
        assert!(is_imk_noise(
            b"2026-12-21 22:15:01.920 mermaidpeek[9728:5203149] error messaging the mach port for IMKCFRunLoopWakeUpReliable"
        ));
        assert!(!is_imk_noise(
            b"mermaidpeek: failed to open a window: error messaging"
        ));
    }
}
