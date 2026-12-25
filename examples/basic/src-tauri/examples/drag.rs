// The window trial: drags tabs with the real mouse out of a window, into another one and
// back, and checks after each step where the panel is and that no web app was loaded again.
//
//   pnpm apps                                             (serves the web apps)
//   pnpm --filter example-basic exec vite build           (the pages of the example)
//   cargo run -p example-basic --features tauri/custom-protocol --example drag
//
// Takes the mouse for about half a minute. Do not touch it meanwhile.
mod common;

use std::time::Duration;

use common::{js, wait};
use serde_json::Value;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use tauri_plugin_dockista::{docked, open_workspace};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

type Point = (i32, i32);

fn mouse(flags: MOUSE_EVENT_FLAGS) {
    let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, ..Default::default() } } };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

/// Drags from one point of the screen to another. `end` runs there, before the button is let go.
fn drag(from: Point, to: Point, end: impl FnOnce()) {
    let step = |x: i32, y: i32| {
        unsafe { SetCursorPos(x, y).unwrap() };
        mouse(MOUSEEVENTF_MOVE); // SetCursorPos alone does not reach every window
        std::thread::sleep(Duration::from_millis(12));
    };
    step(from.0, from.1);
    std::thread::sleep(Duration::from_millis(150));
    mouse(MOUSEEVENTF_LEFTDOWN);
    for i in 1..=40 {
        step(from.0 + (to.0 - from.0) * i / 40, from.1 + (to.1 - from.1) * i / 40);
    }
    // A hand trembles, too.
    for i in 0..10 {
        step(to.0 + i % 2, to.1);
    }
    end();
    std::thread::sleep(Duration::from_millis(100));
    mouse(MOUSEEVENTF_LEFTUP);
}

/// A point in an element of a page, on the screen. The parts are shares of its size.
fn point(window: &WebviewWindow, selector: &str, part: (f64, f64)) -> Point {
    let code = format!(
        "(() => {{ const r = document.querySelector('{selector}').getBoundingClientRect(); return [r.x + r.width * {}, r.y + r.height * {}] }})()",
        part.0, part.1
    );
    let at = js(window, &code);
    let (inner, scale) = (window.inner_position().unwrap(), window.scale_factor().unwrap());
    (inner.x + (at[0].as_f64().expect(selector) * scale) as i32, inner.y + (at[1].as_f64().unwrap() * scale) as i32)
}
fn tab(window: &WebviewWindow, panel: &str) -> Point {
    point(window, &format!("[data-tab-panel=\"{panel}\"]"), (0.3, 0.5))
}

fn has(window: &WebviewWindow, panel: &str) -> bool {
    js(window, &format!("!!window.workspace?.engine.findNode('{panel}')")) == Value::Bool(true)
}
/// How many stacks lie side by side in a window.
fn stacks(window: &WebviewWindow) -> Value {
    js(window, "document.querySelectorAll('.dk-stack').length")
}

fn trial(app: AppHandle) {
    let place = |window: &WebviewWindow, x, y| {
        window.set_position(PhysicalPosition::new(x, y)).unwrap();
        window.set_size(PhysicalSize::new(760, 520)).unwrap();
        window.set_always_on_top(true).unwrap();
    };
    let _ = app.get_webview_window("main").unwrap().minimize();
    // Something of our own behind everything, so that no other program gets a click.
    let behind = tauri::WebviewWindowBuilder::new(&app, "behind", tauri::WebviewUrl::App("none.html".into()));
    let behind = tauri_plugin_dockista::build_window(&app, "behind", behind.title("Window trial, hands off the mouse")).unwrap();
    behind.maximize().unwrap();
    behind.set_always_on_top(true).unwrap();

    let main = open_workspace(&app).unwrap();
    place(&main, 40, 60);
    // With a second screen the other windows are there, best with another scaling.
    let screens = main.available_monitors().unwrap();
    let second = screens.iter().find(|m| m.position().x != 0 || m.position().y != 0);
    let (first_place, second_place) = match second.map(|m| m.position()) {
        Some(at) => ((at.x + 100, at.y + 100), (at.x + 900, at.y + 100)),
        None => ((900, 200), (900, 560)),
    };
    println!("screens at {:?}", screens.iter().map(|m| m.scale_factor()).collect::<Vec<_>>());
    wait("the workspace", 20, || js(&main, "!!window.workspace") == Value::Bool(true));
    for (count, (id, app_id)) in [("one", "blotter"), ("two", "chart"), ("three", "blotter")].into_iter().enumerate() {
        js(&main, &format!("window.workspace.add({{ id: '{id}', panelType: 'app', title: '{id}', panelState: {{ app: '{app_id}' }} }})"));
        wait("a web app", 20, || docked(&app, main.label()).len() == count + 1);
    }
    let window_of = |label: &str, panel: &str| docked(&app, label).into_iter().find(|(p, _)| p == panel).map(|(_, w)| w);
    let mut boots = std::collections::BTreeMap::new();
    for (panel, label) in docked(&app, main.label()) {
        let page = app.get_webview_window(&label).unwrap();
        wait("the page of a web app", 20, || js(&page, "document.readyState === 'complete'") == Value::Bool(true));
        boots.insert(panel, (label, js(&page, "window.trialBoot = String(Math.random())")));
    }
    // The panel is shown in this window, by the page it always had.
    let arrived = |step: &str, window: &WebviewWindow, panel: &str| {
        let (label, boot) = &boots[panel];
        wait(&format!("{step}: {panel} in {}", window.label()), 8, || {
            has(window, panel) && window_of(window.label(), panel).as_ref() == Some(label)
        });
        let now = js(&app.get_webview_window(label).unwrap(), "window.trialBoot");
        wait(&format!("{step}: the page of {panel} not to be loaded again"), 1, || now == *boot);
        println!("ok   {step}");
    };
    std::thread::sleep(Duration::from_millis(500));
    main.set_focus().unwrap();

    let known: Vec<String> = app.webview_windows().into_keys().collect();
    let new_window = |step: &str| {
        let find = || app.webview_windows().into_iter().find(|(l, _)| l.starts_with("dockista-workspace-") && !known.contains(l));
        wait(&format!("{step}: a new window"), 8, || find().is_some());
        find().unwrap().1
    };

    drag(tab(&main, "one"), (1000, 300), || ());
    let popup = new_window("dragged out");
    arrived("a tab dragged out of its window gets a window of its own", &popup, "one");
    wait("it to leave the first one", 5, || !has(&main, "one"));
    let at = popup.outer_position().unwrap();
    wait("the new window to be at the cursor", 1, || {
        let scale = popup.scale_factor().unwrap();
        (f64::from(at.x) - 1000.0 + 60.0 * scale).abs() < 40.0 && (f64::from(at.y) - 300.0 + 50.0 * scale).abs() < 40.0
    });
    place(&popup, first_place.0, first_place.1);
    std::thread::sleep(Duration::from_millis(400));

    main.set_focus().unwrap();
    let mut seen = Value::Null;
    drag(tab(&main, "two"), point(&popup, ".dk-content", (0.9, 0.5)), || {
        seen = js(&popup, "[!!document.querySelector('.dk-drop-indicator--visible'), document.body.className]");
    });
    wait("the other window to show where the tab will go", 1, || seen[0] == Value::Bool(true));
    arrived("a tab dragged into another window goes there", &popup, "two");
    wait("it to be beside, not a tab", 5, || stacks(&popup) == 2);

    popup.set_focus().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    drag(tab(&popup, "one"), point(&main, ".dk-content", (0.5, 0.5)), || ());
    arrived("a tab dragged back joins the tabs of the main window", &main, "one");
    wait("it to be a tab there", 5, || js(&main, "window.workspace.engine.getParent('one').children.length") != 1);

    let old = popup.outer_position().unwrap();
    popup.set_focus().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    drag(tab(&popup, "two"), (400, 760), || ());
    wait("a window with one tab to move as a whole", 5, || popup.outer_position().is_ok_and(|now| now != old));
    arrived("a window whose only tab is dragged moves", &popup, "two");
    place(&popup, first_place.0, first_place.1);

    let other = open_workspace(&app).unwrap();
    place(&other, second_place.0, second_place.1);
    wait("another workspace", 20, || js(&other, "!!window.workspace") == Value::Bool(true));
    std::thread::sleep(Duration::from_millis(500));
    main.set_focus().unwrap();
    drag(tab(&main, "three"), point(&other, "#layout", (0.5, 0.5)), || ());
    arrived("a tab goes into an independent workspace", &other, "three");
    wait("it to leave the first one", 5, || !has(&main, "three"));

    popup.set_focus().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    drag(tab(&popup, "two"), point(&other, ".dk-content", (0.1, 0.5)), || ());
    arrived("a tab goes from a popped-out window into an independent workspace", &other, "two");
    wait("the empty window to close", 5, || app.get_webview_window(popup.label()).is_none());

    main.set_focus().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    drag(tab(&main, "one"), point(&other, ".dk-content", (0.5, 0.5)), || {
        let key = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_ESCAPE, dwFlags: flags, ..Default::default() } },
        };
        unsafe { SendInput(&[key(Default::default()), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
    });
    std::thread::sleep(Duration::from_millis(1000));
    arrived("Escape leaves everything as it was", &main, "one");
    let quiet = js(&other, "[!!document.querySelector('.dk-drop-indicator--visible'), document.body.classList.contains('dockista-drag-over')]");
    wait("the other window to forget the drag", 1, || quiet == serde_json::json!([false, false]));

    // A saved layout with a window on the second screen, then on a screen that is gone.
    let open_at = |x: i32, y: i32| {
        js(&main, &format!("(() => {{ const w = window.workspace; w.open({{ ...w.serialize(), popouts: [{{ nodeId: 'one', place: {{ x: {x}, y: {y}, width: 700, height: 450 }} }}] }}) }})()"));
        let labels: Vec<String> = [&main, &other].iter().map(|w| w.label().to_string()).collect();
        let find = || app.webview_windows().into_iter().find(|(l, w)| l.starts_with("dockista-workspace-") && !labels.contains(l) && has(w, "one"));
        wait("the window of the layout", 8, || find().is_some());
        std::thread::sleep(Duration::from_millis(300));
        find().unwrap().1
    };
    let restored = open_at(first_place.0, first_place.1);
    arrived("a saved window opens again", &restored, "one");
    let (at, size) = (restored.outer_position().unwrap(), restored.inner_size().unwrap());
    wait("it to be exactly in its place", 1, || (at.x, at.y, size.width, size.height) == (first_place.0, first_place.1, 700, 450));
    js(&main, "(() => { const w = window.workspace, { popouts, ...layout } = w.serialize(); w.open(layout) })()");
    arrived("a layout without the window takes the panel back", &main, "one");
    wait("the window to close", 5, || app.get_webview_window(restored.label()).is_none());
    let restored = open_at(-9000, -9000);
    let at = restored.outer_position().unwrap();
    wait("a window of a missing screen to be on another one", 1, || {
        screens.iter().any(|m| at.x >= m.position().x - 20 && at.x < m.position().x + m.size().width as i32 && at.y >= m.position().y - 20 && at.y < m.position().y + m.size().height as i32)
    });
    println!("ok   a window whose screen is gone opens on another one");
    std::process::exit(0);
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dockista::Builder::new().build())
        .setup(|app| {
            tauri_plugin_dockista::open_windows(app.handle())?;
            let app = app.handle().clone();
            std::thread::spawn(move || trial(app));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to start");
}
