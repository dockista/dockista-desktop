// What the trials share.
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::Value;
use tauri::WebviewWindow;

/// Runs code in a page and returns its result.
pub fn js(window: &WebviewWindow, code: &str) -> Value {
    let (send, receive) = mpsc::channel();
    window.eval_with_callback(code, move |result| drop(send.send(result))).unwrap();
    let text = receive.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or(Value::Null)
}

pub fn wait(what: &str, seconds: u64, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        if started.elapsed() > Duration::from_secs(seconds) {
            println!("STOPPED: waited {seconds} s for: {what}");
            std::process::exit(2);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
