// Messages between the windows. The sender of a message is taken from the window it came
// from, never from the page.
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{Manager, Runtime, State, WebviewWindow};

use crate::Core;

// ponytail: Tauri hands a message of 8192 bytes or more to the page through a fetch that
// every frame of the window may call, so a foreign iframe could take it. Below that size
// the message goes straight to the top frame. A bigger limit needs an own way of delivery.
const MAX_MESSAGE_BYTES: usize = 8000;

/// How many messages a web app may send per second. All windows share one thread, and a page
/// that floods it would freeze the whole app.
const MAX_PER_SECOND: u32 = 200;

/// Who sent a message.
#[derive(Clone, Serialize)]
pub struct Sender {
    /// The id of the hosted app, or none for a page of your own.
    pub app: Option<String>,
    /// The label of the window.
    pub window: String,
}

#[derive(Clone, Serialize)]
pub struct Message {
    pub from: Sender,
    pub message: serde_json::Value,
}

/// Window label -> the channel that window listens on.
#[derive(Default)]
pub(crate) struct Bus(Mutex<HashMap<String, Channel<Message>>>, Mutex<HashMap<String, (Instant, u32)>>);

impl Bus {
    pub fn leave(&self, label: &str) {
        self.0.lock().unwrap().remove(label);
        self.1.lock().unwrap().remove(label);
    }

    /// Counts a message. False if there were too many in this second.
    fn may_send(&self, label: &str) -> bool {
        let mut all = self.1.lock().unwrap();
        let (since, count) = all.entry(label.into()).or_insert((Instant::now(), 0));
        if since.elapsed() >= Duration::from_secs(1) {
            (*since, *count) = (Instant::now(), 0);
        }
        *count += 1;
        *count <= MAX_PER_SECOND
    }
}

#[tauri::command]
pub(crate) fn subscribe<R: Runtime>(
    window: WebviewWindow<R>,
    core: State<Core>,
    bus: State<Bus>,
    channel: Channel<Message>,
) -> Result<(), String> {
    core.identify(&window)?;
    bus.0.lock().unwrap().insert(window.label().to_string(), channel);
    Ok(())
}

#[tauri::command]
pub(crate) fn publish<R: Runtime>(
    window: WebviewWindow<R>,
    core: State<Core>,
    bus: State<Bus>,
    message: serde_json::Value,
    to: Option<String>,
) -> Result<(), String> {
    let message = Message { from: core.identify(&window)?, message };
    if message.from.app.is_some() && !bus.may_send(window.label()) {
        return Err(format!("more than {MAX_PER_SECOND} messages in one second"));
    }
    let size = serde_json::to_string(&message).map_err(|e| e.to_string())?.len();
    if size > MAX_MESSAGE_BYTES {
        return Err(format!("the message has {size} bytes with its sender, the limit is {MAX_MESSAGE_BYTES}"));
    }
    if let Some(observe) = &core.on_message {
        observe(&message);
    }
    // Copied out first, so that the lock is not held while windows are asked for their page.
    let listeners: Vec<_> = bus.0.lock().unwrap().iter().map(|(l, c)| (l.clone(), c.clone())).collect();
    for (label, channel) in listeners {
        if label == message.from.window {
            continue;
        }
        // Deliver only into a window that shows its app right now. Tauri evaluates the
        // message in whatever page the window holds, and a foreign page could read it.
        let window = window.app_handle().get_webview_window(&label);
        let Some(Ok(receiver)) = window.map(|w| core.identify(&w)) else { continue };
        // The own pages have no id. They are addressed with an empty one.
        if to.as_deref().is_none_or(|to| to == receiver.app.as_deref().unwrap_or_default()) {
            // A window that is reloading misses this message. It subscribes again when it is back.
            let _ = channel.send(message.clone());
        }
    }
    Ok(())
}
