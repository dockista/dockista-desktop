// The docking trial: drives a frame with three apps through many steps and checks after
// each one that every app window lies exactly over its panel, that no page reloaded and
// that the keyboard reaches the right app.
//
//   pnpm apps                                             (serves the web apps)
//   pnpm --filter example-basic exec vite build           (the pages of the example)
//   DOCK_STEPS=200 cargo run -p example-basic --features tauri/custom-protocol --example dock
//
// The keyboard check sends F13, a key no program uses, and only while a window of this
// process is in front. Steps where another program is in front do not count.
mod common;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use common::{js, wait};
use serde_json::Value;
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewWindow};
use tauri_plugin_dockista::dock::has_keyboard;
use tauri_plugin_dockista::{docked, open_workspace};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn rect(window: HWND) -> RECT {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(window, &mut rect).unwrap() };
    rect
}

struct Trial {
    app: AppHandle,
    frame: WebviewWindow,
    raw: isize,
    boots: BTreeMap<String, Value>,
    failures: BTreeMap<&'static str, (u32, String)>,
    settle: Vec<f64>,
    focus: Vec<f64>,
}

impl Trial {
    fn raw(&self) -> HWND {
        HWND(self.raw as _)
    }
    fn window(&self, label: &str) -> WebviewWindow {
        self.app.get_webview_window(label).expect("app window")
    }
    fn fail(&mut self, kind: &'static str, detail: String) {
        let entry = self.failures.entry(kind).or_insert((0, detail));
        entry.0 += 1;
    }
    fn docked(&self) -> BTreeMap<String, String> {
        docked(&self.app, self.frame.label()).into_iter().collect()
    }

    /// What is wrong with the position of the app windows, or nothing.
    fn misplaced(&self) -> Option<String> {
        let panels = js(&self.frame, "window.workspace.measure()");
        let docked = self.docked();
        let mut origin = POINT::default();
        let _ = unsafe { ClientToScreen(self.raw(), &mut origin) };
        for panel in panels.as_array()? {
            let label = docked.get(panel["panel"].as_str()?)?;
            let own = self.window(label).hwnd().unwrap();
            let shown = unsafe { IsWindowVisible(own).as_bool() };
            if shown != panel["visible"].as_bool()? {
                return Some(format!("{label} visible: {shown}"));
            }
            if shown {
                let n = |key: &str| panel[key].as_i64().unwrap() as i32;
                let (is, x, y) = (rect(own), origin.x + n("x"), origin.y + n("y"));
                let off = [is.left - x, is.top - y, is.right - x - n("width"), is.bottom - y - n("height")];
                if off.iter().any(|d| d.abs() > 1) {
                    return Some(format!("{label} is off by {off:?}"));
                }
            }
        }
        None
    }

    fn check_place(&mut self, step: &str) {
        let started = Instant::now();
        loop {
            match self.misplaced() {
                None => break self.settle.push(started.elapsed().as_secs_f64() * 1000.0),
                Some(problem) if started.elapsed() > Duration::from_millis(1500) => {
                    break self.fail("place", format!("{step}: {problem}"));
                }
                Some(_) => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }

    fn keys(&self) -> BTreeMap<String, i64> {
        self.boots.keys().map(|l| (l.clone(), js(&self.window(l), "window.trialKeys").as_i64().unwrap_or(-1))).collect()
    }

    /// Types one key and checks that exactly this app got it. False if another program is in front.
    fn check_key(&mut self, step: &str, label: &str) -> bool {
        // The focus moves between processes, that takes a moment. How long is measured.
        let started = Instant::now();
        let own = self.window(label).hwnd().unwrap();
        while !has_keyboard(own) && started.elapsed() < Duration::from_millis(1000) {
            std::thread::sleep(Duration::from_millis(2));
        }
        let took = started.elapsed().as_secs_f64() * 1000.0;
        std::thread::sleep(Duration::from_millis(60)); // and it has to stay there
        let before = self.keys();
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process)) };
        if process != std::process::id() {
            return false;
        }
        self.focus.push(took);
        let key = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_F13, dwFlags: flags, ..Default::default() } },
        };
        unsafe { SendInput(&[key(Default::default()), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(400) {
            let after = self.keys();
            if after.iter().all(|(l, n)| *n == before[l] + (l == label) as i64) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let got: Vec<_> = self.keys().into_iter().filter(|(l, n)| *n != before[l]).map(|(l, _)| l).collect();
        self.fail("keyboard", format!("{step}: meant for {label}, reached {got:?}"));
        true
    }

    fn click_tab(&self, panel: &str) {
        js(
            &self.frame,
            &format!(
                "(() => {{ const tab = document.querySelector('[data-tab-panel=\"{panel}\"]');
                  window.workspace.engine.dispatch({{ type: 'setActivePanel', stackId: window.workspace.engine.getParent('{panel}').id, panelId: '{panel}' }});
                  tab.dispatchEvent(new MouseEvent('click', {{ bubbles: true, detail: 1 }})) }})()"
            ),
        );
    }

    /// Moves the frame in small steps, as dragging does, and measures how far app windows trail.
    fn drag(&mut self, step: usize) -> f64 {
        let start = rect(self.raw());
        let (label, own) = {
            let label = self.docked().into_values().find(|l| unsafe { IsWindowVisible(self.window(l).hwnd().unwrap()).as_bool() });
            let label = label.expect("a visible app");
            (label.clone(), self.window(&label).hwnd().unwrap())
        };
        let offset = rect(own).left - start.left;
        let mut worst = 0f64;
        for i in 1..=15 {
            let x = start.left + if step.is_multiple_of(2) { i * 6 } else { -i * 6 };
            unsafe { SetWindowPos(self.raw(), None, x, start.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap() };
            let moved = Instant::now();
            while rect(own).left - rect(self.raw()).left != offset {
                if moved.elapsed() > Duration::from_millis(500) {
                    self.fail("trailing", format!("{label} never caught up"));
                    break;
                }
                std::hint::spin_loop();
            }
            worst = worst.max(moved.elapsed().as_secs_f64() * 1000.0);
            std::thread::sleep(Duration::from_millis(4));
        }
        worst
    }
}

/// Takes the frame to every screen and back, several times, and docks there. With another
/// scaling Windows gives the frame a new size, and each web app has to follow in place and scale.
fn other_screens(t: &mut Trial, panels: &[(String, String)]) {
    let screens = t.frame.available_monitors().unwrap();
    let scales: Vec<_> = screens.iter().map(|m| m.scale_factor()).collect();
    if screens.len() < 2 {
        return println!("one screen only: moving between screens is not tested");
    }
    let mut seen = std::collections::BTreeSet::new();
    let _ = unsafe { ShowWindowAsync(t.raw(), SW_RESTORE) };
    std::thread::sleep(Duration::from_millis(300));
    for step in 0..screens.len() * 6 {
        let screen = &screens[step % screens.len()];
        let name = format!("screen {} at {} %, step {step}", step % screens.len() + 1, screen.scale_factor() * 100.0);
        let (at, size) = (screen.position(), screen.size());
        match step / screens.len() % 3 {
            // In one jump, as Win+Shift+Arrow does it.
            0 => t.frame.set_position(PhysicalPosition::new(at.x + 80, at.y + 80)).unwrap(),
            // Across the edge in small steps, as with the mouse.
            1 => {
                let (from, to) = (rect(t.raw()), (at.x + 60, at.y + 100));
                for i in 1..=40 {
                    let (x, y) = (from.left + (to.0 - from.left) * i / 40, from.top + (to.1 - from.top) * i / 40);
                    unsafe { drop(SetWindowPos(t.raw(), None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE)) };
                    std::thread::sleep(Duration::from_millis(8));
                }
            }
            // Half on this one, half on the next.
            _ => {
                let width = rect(t.raw()).right - rect(t.raw()).left;
                t.frame.set_position(PhysicalPosition::new(at.x + size.width as i32 - width / 2, at.y + 200)).unwrap();
            }
        }
        std::thread::sleep(Duration::from_millis(400));
        let (panel, label) = &panels[step % panels.len()];
        t.click_tab(panel);
        t.check_place(&name);
        let frame = js(&t.frame, "devicePixelRatio");
        seen.insert(frame.to_string());
        let app = js(&t.window(label), "[devicePixelRatio, innerWidth, innerHeight]");
        let slot = js(&t.frame, &format!("(() => {{ const s = window.workspace.measure().find((s) => s.panel === '{panel}'); return [s.width / devicePixelRatio, s.height / devicePixelRatio] }})()"));
        let near = |a: &Value, b: &Value| (a.as_f64().unwrap_or(-9.0) - b.as_f64().unwrap_or(9.0)).abs() <= 1.5;
        if frame != app[0] || !near(&app[1], &slot[0]) || !near(&app[2], &slot[1]) {
            t.fail("scale", format!("{name}: {label} has scale and size {app}, the frame {frame} with a pane of {slot}"));
        }
        t.check_key(&name, label);
        if step % 4 == 3 {
            // Undocked and docked again on this screen.
            js(&t.frame, &format!("void window.workspace.undock('{panel}')"));
            wait("undocking on another screen", 5, || !t.docked().contains_key(panel));
            std::thread::sleep(Duration::from_millis(200));
            let id = if js(&t.window(label), "location.port") == "4802" { "chart" } else { "blotter" };
            js(&t.frame, &format!("window.workspace.add({{ id: '{panel}', panelType: 'app', title: '{id}', panelState: {{ app: '{id}', window: '{label}' }} }})"));
            wait("docking on another screen", 6, || t.docked().get(panel) == Some(label));
            t.check_place(&format!("{name}, docked again"));
        }
    }
    println!("{} moves between screens with {scales:?}, the pages had {seen:?}", screens.len() * 6);
}

/// What the user sees: paints the tab strip green and the app below it magenta, moves the
/// frame quickly and takes pictures of the screen meanwhile. In each picture both colors must
/// start at the same column. Returns the differences in pixels.
fn seen_trailing(t: &Trial) -> Vec<i32> {
    js(&t.frame, "document.querySelectorAll('.dk-header, .dk-header *').forEach((e) => e.style.setProperty('background', '#00ff00', 'important')); document.querySelectorAll('.placeholder').forEach((e) => (e.style.background = '#0000ff')); 0");
    for label in t.boots.keys() {
        js(&t.window(label), "document.documentElement.style.background = '#ff00ff'; document.body.style.display = 'none'; 0");
    }
    unsafe {
        let _ = ShowWindowAsync(t.raw(), SW_RESTORE);
        std::thread::sleep(Duration::from_millis(300));
        SetWindowPos(t.raw(), Some(HWND_TOPMOST), 60, 60, 900, 600, Default::default()).unwrap();
    }
    std::thread::sleep(Duration::from_millis(500));
    // The app that touches the left edge of the frame, and the tab strip right above it.
    let shown = |l: &&String| unsafe { IsWindowVisible(t.window(l).hwnd().unwrap()).as_bool() };
    let left = t.boots.keys().filter(shown).map(|l| rect(t.window(l).hwnd().unwrap())).min_by_key(|r| (r.left, r.top)).unwrap();
    let raw = t.raw;
    let mover = std::thread::spawn(move || {
        for i in 0..240 {
            let x = 60 + if (i / 60) % 2 == 0 { (i % 60) * 12 } else { 720 - (i % 60) * 12 };
            unsafe { drop(SetWindowPos(HWND(raw as _), None, x, 60, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE)) };
            std::thread::sleep(Duration::from_millis(8));
        }
    });
    let (width, top, height) = (1100, left.top - 6, 12);
    let mut found = vec![];
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        SelectObject(memory, bitmap.into());
        let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let mut pixels = vec![0u32; (width * height) as usize];
        while !mover.is_finished() {
            let _ = BitBlt(memory, 0, 0, width, height, Some(screen), 0, top, SRCCOPY);
            GetDIBits(memory, bitmap, 0, height as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
            // Not exactly, because the color profile of a screen changes them.
            let near = |is: u32, color: u32| (0..3).all(|i| (is >> (8 * i) & 0xff).abs_diff(color >> (8 * i) & 0xff) < 0x60);
            let start = |row: i32, color: u32| (0..width).find(|x| near(pixels[(row * width + x) as usize], color));
            if let (Some(tabs), Some(app)) = (start(1, 0x00ff00), start(height - 2, 0xff00ff)) {
                found.push(app - tabs);
            }
        }
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        let _ = SetWindowPos(t.raw(), Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    mover.join().unwrap();
    found
}

fn trial(app: AppHandle, steps: usize) {
    let frame = open_workspace(&app).unwrap();
    wait("the frame page", 20, || js(&frame, "!!window.workspace") == Value::Bool(true));
    for id in ["blotter", "chart", "blotter"] {
        let before = docked(&app, frame.label()).len();
        js(&frame, &format!("void window.workspace.addApp('{id}')"));
        // One by one: an app whose tab is in the back opens only when it is first shown.
        wait("a docked app", 20, || docked(&app, frame.label()).len() == before + 1);
    }
    let raw = frame.hwnd().unwrap().0 as isize;
    let mut t = Trial { app, frame, raw, boots: BTreeMap::new(), failures: BTreeMap::new(), settle: vec![], focus: vec![] };
    let panels: Vec<(String, String)> = t.docked().into_iter().collect();
    for (_, label) in &panels {
        let window = t.window(label);
        wait("the app pages", 20, || js(&window, "document.readyState === 'complete' && !!window.dockista") == Value::Bool(true));
        js(&window, "window.trialKeys = 0; addEventListener('keydown', (e) => { if (e.key === 'F13') window.trialKeys++ }); 0");
        let boot = js(&window, "window.trialBoot = String(Math.random())");
        t.boots.insert(label.clone(), boot);
    }
    let _ = t.frame.set_focus();
    t.check_place("start");

    let (mut keyboard, mut skipped, mut trailing) = (0, 0, vec![]);
    let started = Instant::now();
    for step in 0..steps {
        let (panel, label) = &panels[step % panels.len()];
        let name;
        match step % 7 {
            0 | 1 => {
                name = "tab";
                t.click_tab(panel);
            }
            2 => {
                name = "split";
                let share = 0.5 + (step % 5) as f64 / 4.0;
                js(&t.frame, &format!("(() => {{ const e = window.workspace.engine, r = e.getState().root; if (r.type !== 'stack') e.dispatch({{ type: 'resizeNode', nodeId: r.id, sizes: r.children.map((_, i) => i ? 1 : {share}) }}) }})()"));
                t.click_tab(panel);
            }
            3 => {
                name = "drag the frame";
                let worst = t.drag(step);
                trailing.push(worst);
                t.click_tab(panel);
            }
            4 => {
                name = "undock and dock";
                js(&t.frame, &format!("void window.workspace.undock('{panel}')"));
                wait("undocking", 5, || !t.docked().contains_key(panel));
                wait("the page to follow", 5, || js(&t.frame, &format!("!window.workspace.engine.findNode('{panel}')")) == Value::Bool(true));
                wait("the loose window", 5, || unsafe { IsWindowVisible(t.window(label).hwnd().unwrap()).as_bool() });
                if t.check_key("undocked", label) { keyboard += 1 } else { skipped += 1 }
                let app_id = if js(&t.window(label), "location.port") == "4802" { "chart" } else { "blotter" };
                // Under the same panel id again, so that this list stays right.
                js(&t.frame, &format!("(() => {{ const e = window.workspace.engine; e.dispatch({{ type: 'insertNode', node: {{ type: 'stack', children: [{{ type: 'panel', id: '{panel}', panelType: 'app', title: '{app_id}', panelState: {{ app: '{app_id}', window: '{label}' }} }}] }}, targetId: e.getState().root.id, position: '{}' }}) }})()", if step.is_multiple_of(2) { "right" } else { "bottom" }));
                let asked = Instant::now();
                wait("docking", 6, || {
                    if asked.elapsed() > Duration::from_secs(5) {
                        println!("{name} of {panel} = {label}: docked {:?}\n page {}", t.docked(), js(&t.frame, "JSON.stringify([document.visibilityState, window.workspace.measure()])"));
                    }
                    t.docked().get(panel) == Some(label)
                });
                t.check_place(name);
                t.click_tab(panel);
            }
            5 => {
                name = "resize and maximize the frame";
                unsafe {
                    if step.is_multiple_of(2) {
                        let _ = ShowWindowAsync(t.raw(), SW_MAXIMIZE);
                    } else {
                        let _ = ShowWindowAsync(t.raw(), SW_RESTORE);
                    }
                }
                std::thread::sleep(Duration::from_millis(80));
                t.click_tab(panel);
            }
            _ => {
                // Away to another window and back without a click, as Alt+Tab does it.
                name = "switch away and back";
                t.click_tab(panel);
                std::thread::sleep(Duration::from_millis(150));
                let _ = t.app.get_webview_window("main").unwrap().set_focus();
                std::thread::sleep(Duration::from_millis(100));
                let _ = unsafe { SetForegroundWindow(GetLastActivePopup(t.raw())) };
            }
        }
        t.check_place(name);
        if t.check_key(name, label) { keyboard += 1 } else { skipped += 1 }
        let boot = js(&t.window(label), "window.trialBoot");
        if boot != t.boots[label] {
            t.fail("reload", format!("{name}: {label}"));
        }
    }
    let seconds = started.elapsed().as_secs();
    other_screens(&mut t, &panels);
    t.settle.sort_by(f64::total_cmp);
    trailing.sort_by(f64::total_cmp);
    t.focus.sort_by(f64::total_cmp);
    println!("{steps} steps in {seconds} s, keyboard checked {keyboard} times, skipped {skipped} (another program in front)");
    println!("  in place after: median {:.0} ms, worst {:.0} ms", t.settle[t.settle.len() / 2], t.settle.last().unwrap());
    let late = |part: usize| t.focus[(t.focus.len() - 1) * part / 100];
    println!("  keyboard there after: median {:.0} ms, 99 % within {:.0} ms, worst {:.0} ms", late(50), late(99), late(100));
    println!("  behind a dragged frame: median {:.1} ms, worst {:.1} ms", trailing[trailing.len() / 2], trailing.last().unwrap());
    let seen = seen_trailing(&t);
    let off = seen.iter().filter(|d| d.abs() > 1).count();
    if seen.is_empty() {
        t.fail("pictures", "the colors of the tabs and the app were not found on the screen".into());
    }
    println!("  on the screen: {} pictures while moving, {off} with a gap, worst {} px (1,500 px per second)", seen.len(), seen.iter().map(|d| d.abs()).max().unwrap_or(-1));
    for (kind, (count, first)) in &t.failures {
        println!("  FAIL {kind}: {count} times, first at {first}");
    }
    if t.failures.is_empty() {
        println!("  no failures");
    }
    // An app that closes takes its panel with it, and a frame that closes takes its apps.
    let first = panels[0].1.clone();
    let _ = t.window(&first).destroy();
    wait("the panel of a closed app to go", 5, || js(&t.frame, "window.workspace.measure().length") == 2);
    if std::env::var_os("DOCK_HOLD").is_some() {
        std::thread::sleep(Duration::from_secs(600));
    }
    let _ = t.frame.close();
    wait("the apps of a closed frame to go", 5, || t.app.webview_windows().len() == 1 && t.docked().is_empty());
    println!("  closing an app and closing the frame left nothing behind");
    std::process::exit(!t.failures.is_empty() as i32);
}

fn main() {
    let steps = std::env::var("DOCK_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(200);
    tauri::Builder::default()
        .plugin(tauri_plugin_dockista::Builder::new().build())
        .setup(move |app| {
            tauri_plugin_dockista::open_windows(app.handle())?;
            let app = app.handle().clone();
            std::thread::spawn(move || trial(app, steps));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to start");
}
