//! A stand-in computer: records what it was asked to do. For tests and `run --demo`.

use crate::image::Frame;
use crate::keys::K;
use crate::platform::{Platform, Win};
use std::sync::Mutex;

pub struct Fake {
    pub wins: Vec<Win>,
    pub log: Mutex<Vec<String>>,
}

impl Fake {
    pub fn new(wins: Vec<Win>) -> Fake {
        Fake { wins, log: Mutex::new(Vec::new()) }
    }
    fn note(&self, s: String) {
        self.log.lock().unwrap().push(s);
    }
    #[cfg(test)]
    pub fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

impl Platform for Fake {
    fn capture(&self) -> Result<Frame, String> {
        let (w, h) = (2560u32, 1440u32);
        Ok(Frame { w, h, rgba: (0..w * h).flat_map(|_| [240u8, 240, 240, 255]).collect() })
    }
    fn screen_size(&self) -> (u32, u32) {
        (2560, 1440)
    }
    fn windows(&self) -> Vec<Win> {
        self.wins.clone()
    }
    fn move_to(&self, x: i32, y: i32) {
        self.note(format!("move {x} {y}"));
    }
    fn click(&self, x: i32, y: i32, button: &str) {
        self.note(format!("click {x} {y} {button}"));
    }
    fn type_text(&self, text: &str) {
        self.note(format!("type {text}"));
    }
    fn key(&self, combo: &[K]) {
        self.note(format!("key {combo:?}"));
    }
    fn scroll(&self, x: i32, y: i32, amount: i32) {
        self.note(format!("scroll {x} {y} {amount}"));
    }
    fn open(&self, command: &str) -> Result<(), String> {
        self.note(format!("open {command}"));
        Ok(())
    }
}
