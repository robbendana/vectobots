//! What the helper needs from the computer. `win.rs` is the real one (Windows); `fake.rs` is a stand-in for tests.

use crate::image::Frame;
use crate::keys::K;

/// One open window, top of the stack first.
#[derive(Clone, Debug)]
pub struct Win {
    pub title: String,
    pub exe: String,
    /// The window class (Windows), like "Shell_TrayWnd".
    pub class: String,
    /// left, top, right, bottom in screen pixels.
    pub rect: (i32, i32, i32, i32),
    pub foreground: bool,
}

pub trait Platform {
    fn capture(&self) -> Result<Frame, String>;
    fn windows(&self) -> Vec<Win>;
    fn screen_size(&self) -> (u32, u32);
    fn move_to(&self, x: i32, y: i32);
    fn click(&self, x: i32, y: i32, button: &str);
    fn type_text(&self, text: &str);
    fn key(&self, combo: &[K]);
    fn scroll(&self, x: i32, y: i32, amount: i32);
    fn open(&self, command: &str) -> Result<(), String>;
}
