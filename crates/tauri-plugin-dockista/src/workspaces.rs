// Workspaces: windows in which dockista draws tabs and splitters. The page of a workspace
// reports the panels that belong to web apps, and this module keeps one app window over
// each of them.
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, Runtime, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use windows::Win32::Foundation::HWND;

use crate::dock::{self, Clip, Rect, Undocked};
use crate::{Core, build_window, open_hosted, own_page};

/// Window label -> workspace.
/// Never hold this lock while a window is moved, shown or focused: Windows calls back into
/// this module from there, on the same thread.
#[derive(Default)]
pub(crate) struct Workspaces(Mutex<HashMap<String, Workspace>>, Mutex<Vec<Waiting>>);

/// A web app whose panel is gone. It may be on its way to another window, or its page is
/// reloading: if the same panel shows up again soon, it gets this window back.
struct Waiting {
    panel: String,
    window: Docked,
}
const WAIT: Duration = Duration::from_secs(3);

struct Workspace {
    events: Channel<Event>,
    /// Panel id -> slot.
    slots: HashMap<String, Slot>,
    /// Panels that another window has taken over while this page still reports them.
    moved: Vec<String>,
}

struct Slot {
    rect: Rect,
    visible: bool,
    clip: Clip,
    /// Size and clip as Windows knows them.
    clipped: Option<(Rect, Clip)>,
    window: Option<Docked>,
}

#[derive(Clone)]
struct Docked {
    label: String,
    hwnd: isize,
    before: Undocked,
}

impl Docked {
    fn hwnd(&self) -> HWND {
        HWND(self.hwnd as _)
    }
}

/// What a workspace page hears from the core.
#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum Event {
    /// All app windows that are not docked, after every change.
    Loose { windows: Vec<Loose> },
    /// The app in this panel got the keyboard.
    Focused { panel: String },
    /// The app in this panel closed or could not be opened.
    Gone { panel: String },
    /// Report the panels again.
    Report,
}

/// An app window that is not in a workspace.
#[derive(Clone, Serialize)]
pub(crate) struct Loose {
    window: String,
    app: String,
    title: String,
}

/// One panel as the page reports it.
#[derive(Deserialize)]
pub(crate) struct Report {
    panel: String,
    app: String,
    /// An open window to use for this panel instead of a new one.
    window: Option<String>,
    #[serde(flatten)]
    rect: Rect,
    visible: bool,
    #[serde(default)]
    radius: i32,
    /// What lies above the panel, in pixels of the panel.
    #[serde(default)]
    holes: Vec<Rect>,
}

impl Workspaces {
    /// The workspace and the panel an app window is docked in.
    fn find(&self, label: &str) -> Option<(String, String)> {
        let all = self.0.lock().unwrap();
        let has = |slot: &Slot| slot.window.as_ref().is_some_and(|w| w.label == label);
        all.iter().find_map(|(workspace, w)| {
            w.slots.iter().find(|(_, slot)| has(slot)).map(|(panel, _)| (workspace.clone(), panel.clone()))
        })
    }

    fn tell(&self, workspace: &str, event: Event) {
        let events = self.0.lock().unwrap().get(workspace).map(|w| w.events.clone());
        if let Some(events) = events {
            let _ = events.send(event);
        }
    }
}

/// Panel and window label of every app docked in a workspace window.
pub fn docked<R: Runtime>(app: &AppHandle<R>, workspace: &str) -> Vec<(String, String)> {
    let all = app.state::<Workspaces>();
    let all = all.0.lock().unwrap();
    let slots = all.get(workspace).into_iter().flat_map(|w| &w.slots);
    slots.filter_map(|(panel, slot)| Some((panel.clone(), slot.window.as_ref()?.label.clone()))).collect()
}

/// Opens a further window with the page `workspacePage`. Its label starts with
/// `dockista-workspace-`, for your capabilities. Not from a synchronous command: creating a
/// window there deadlocks on Windows.
pub fn open_workspace<R: Runtime>(app: &AppHandle<R>) -> Result<WebviewWindow<R>, String> {
    let core = app.state::<Core>();
    let label = core.workspace_label();
    let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::App((&core.page).into()))
        .title(&core.title)
        .inner_size(1200.0, 760.0);
    build_window(app, &label, builder)
}

#[tauri::command(rename = "open_workspace")]
pub(crate) async fn open_workspace_command<R: Runtime>(window: WebviewWindow<R>) -> Result<String, String> {
    own_page(&window)?;
    open_workspace(window.app_handle()).map(|w| w.label().to_string())
}

fn loose<R: Runtime>(app: &AppHandle<R>) -> Vec<Loose> {
    let (core, workspaces) = (app.state::<Core>(), app.state::<Workspaces>());
    let mut loose: Vec<_> = app
        .webview_windows()
        .into_keys()
        .filter(|label| workspaces.find(label).is_none() && !workspaces.1.lock().unwrap().iter().any(|w| w.window.label == *label))
        .filter_map(|label| {
            let entry = core.app_of(&label)?;
            Some(Loose { app: entry.id.clone(), title: entry.title.clone(), window: label })
        })
        .collect();
    loose.sort_by(|a, b| a.window.cmp(&b.window));
    loose
}

/// Tells all workspaces which app windows they could dock.
pub(crate) fn announce<R: Runtime>(app: &AppHandle<R>) {
    let windows = loose(app);
    let workspaces = app.state::<Workspaces>();
    let labels: Vec<_> = workspaces.0.lock().unwrap().keys().cloned().collect();
    for label in labels {
        workspaces.tell(&label, Event::Loose { windows: windows.clone() });
    }
}

/// Lays the app windows of a workspace over its panels.
fn place<R: Runtime>(app: &AppHandle<R>, workspace: &str) {
    let mut windows = Vec::new();
    let mut to_clip = Vec::new();
    match app.state::<Workspaces>().0.lock().unwrap().get_mut(workspace) {
        Some(w) => {
            for slot in w.slots.values_mut() {
                let Some(window) = slot.window.as_ref().map(Docked::hwnd) else { continue };
                windows.push((window, slot.rect, slot.visible));
                let size = Rect { x: 0, y: 0, ..slot.rect };
                let clip = Some((size, slot.clip.clone()));
                if slot.visible && slot.clipped != clip {
                    to_clip.push((window, size, slot.clip.clone()));
                    slot.clipped = clip;
                }
            }
        }
        None => return,
    };
    for (window, size, clip) in to_clip {
        dock::clip(window, size, &clip);
    }
    if let Err(error) = dock::place(&windows) {
        eprintln!("{workspace}: could not place the app windows: {error}");
    }
}

/// Takes web apps out of their panels. They stay, invisible, for a moment, see `Waiting`.
fn release<R: Runtime>(app: &AppHandle<R>, slots: impl IntoIterator<Item = (String, Slot)>) {
    let mut any = false;
    for (panel, slot) in slots {
        let Some(window) = slot.window else { continue };
        if let Err(error) = dock::detach(window.hwnd(), window.before, false) {
            eprintln!("{}: {error}", window.label);
        }
        app.state::<Workspaces>().1.lock().unwrap().push(Waiting { panel, window });
        any = true;
    }
    if !any {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        // All that wait now have waited long enough then. Those that come later start a
        // thread of their own.
        let labels: Vec<_> = app.state::<Workspaces>().1.lock().unwrap().iter().map(|w| w.window.label.clone()).collect();
        std::thread::sleep(WAIT);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let over: Vec<_> = {
                let workspaces = handle.state::<Workspaces>();
                let mut waiting = workspaces.1.lock().unwrap();
                waiting.extract_if(.., |w| labels.contains(&w.window.label)).collect()
            };
            for window in over.iter().filter_map(|w| handle.get_webview_window(&w.window.label)) {
                let _ = window.destroy();
            }
        });
    });
}

/// The window of a web app that waits for this panel, or that another workspace still has in it.
fn claim(workspaces: &Workspaces, workspace: &str, panel: &str) -> Option<Docked> {
    {
        let mut waiting = workspaces.1.lock().unwrap();
        if let Some(index) = waiting.iter().position(|w| w.panel == panel) {
            return Some(waiting.remove(index).window);
        }
    }
    let mut all = workspaces.0.lock().unwrap();
    let (_, other) = all.iter_mut().find(|(label, w)| *label != workspace && w.slots.contains_key(panel))?;
    other.moved.push(panel.into());
    other.slots.remove(panel)?.window
}

/// Runs work that moves, shows, focuses or closes windows on the window thread, and waits for
/// it. Every command that does so has to be async and go through here: Tauri holds a lock on
/// all plugins while it calls a command and takes the same lock for every window event. A
/// command that causes such an event while it is called blocks the app for good.
async fn on_window_thread<R: Runtime, T: Send + 'static>(
    window: WebviewWindow<R>,
    work: impl FnOnce(&WebviewWindow<R>, &Workspaces) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    own_page(&window)?;
    let (send, mut receive) = tauri::async_runtime::channel(1);
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            let result = work(&target, &target.state::<Workspaces>());
            let _ = send.try_send(result);
        })
        .map_err(|e| e.to_string())?;
    receive.recv().await.unwrap_or(Err("the app is closing".into()))
}

/// The page of a window is a workspace from now on. After a reload the page starts anew, and
/// so do its apps.
#[tauri::command]
pub(crate) async fn workspace_attach<R: Runtime>(window: WebviewWindow<R>, events: Channel<Event>) -> Result<(), String> {
    on_window_thread(window, |window, workspaces| attach(window, workspaces, events)).await
}

fn attach<R: Runtime>(window: &WebviewWindow<R>, workspaces: &Workspaces, events: Channel<Event>) -> Result<(), String> {
    dock::watch(window.hwnd().map_err(|e| e.to_string())?);
    let known = workspaces.0.lock().unwrap().contains_key(window.label());
    if !known {
        // Windows destroys what is inside a window together with it. Not with on_event of the
        // plugin, see on_window_thread.
        let (app, label) = (window.app_handle().clone(), window.label().to_string());
        window.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { .. } = event {
                let slots = app.state::<Workspaces>().0.lock().unwrap().get_mut(&label).map(|w| {
                    w.moved = w.slots.keys().cloned().collect(); // the page still reports them
                    std::mem::take(&mut w.slots)
                });
                release(&app, slots.into_iter().flatten());
                // Your app may have refused to close the window. Then it gets them back.
                let (app, label) = (app.clone(), label.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(WAIT / 6);
                    let workspaces = app.state::<Workspaces>();
                    if let Some(w) = workspaces.0.lock().unwrap().get_mut(&label) {
                        w.moved.clear();
                    }
                    workspaces.tell(&label, Event::Report);
                });
            }
        });
    }
    let _ = events.send(Event::Loose { windows: loose(window.app_handle()) });
    let new = Workspace { events, slots: HashMap::new(), moved: Vec::new() };
    let old = workspaces.0.lock().unwrap().insert(window.label().into(), new);
    release(window.app_handle(), old.into_iter().flat_map(|w| w.slots));
    Ok(())
}

/// The page reports all its app panels, every time. A panel that is new gets a window as soon
/// as it is visible, a panel that is gone loses its window.
/// The page waits for the answer before it sends the next report, so they stay in order.
#[tauri::command]
pub(crate) async fn workspace_sync<R: Runtime>(window: WebviewWindow<R>, slots: Vec<Report>) -> Result<(), String> {
    on_window_thread(window, |window, workspaces| sync(window, workspaces, slots)).await
}

fn sync<R: Runtime>(window: &WebviewWindow<R>, workspaces: &Workspaces, slots: Vec<Report>) -> Result<(), String> {
    let raw = window.hwnd().map_err(|e| e.to_string())?;
    let (app, workspace) = (window.app_handle(), window.label().to_string());
    let mut to_open = Vec::new();
    let mut to_adopt = Vec::new();
    let gone: Vec<(String, Slot)> = {
        let mut all = workspaces.0.lock().unwrap();
        let Workspace { slots: known, moved, .. } = all.get_mut(&workspace).ok_or("this window is not a workspace")?;
        moved.retain(|id| slots.iter().any(|s| s.panel == *id));
        let gone = known.extract_if(|id, _| !slots.iter().any(|s| s.panel == *id)).collect();
        for Report { panel, app, window, rect, visible, radius, holes } in slots {
            let clip = Clip { radius, holes };
            if let Some(slot) = known.get_mut(&panel) {
                (slot.rect, slot.visible, slot.clip) = (rect, visible, clip);
            } else if (window.is_some() || visible) && !moved.contains(&panel) {
                known.insert(panel.clone(), Slot { rect, visible, clip, clipped: None, window: None });
                match window {
                    Some(label) => to_adopt.push((panel, app, label)),
                    None => to_open.push((panel, app)),
                }
            }
        }
        gone
    };
    for (panel, id, label) in to_adopt {
        // Only a loose window, and of the app the page says.
        let core = app.state::<Core>();
        let usable = workspaces.find(&label).is_none() && core.app_of(&label).is_some_and(|a| a.id == id);
        match app.get_webview_window(&label).filter(|_| usable) {
            Some(window) => adopt(app, &workspace, raw, &panel, &window),
            None => to_open.push((panel, id)),
        }
    }
    place(app, &workspace);
    release(app, gone);
    for (panel, id) in to_open {
        let core = app.state::<Core>();
        let known = claim(workspaces, &workspace, &panel).filter(|d| core.app_of(&d.label).is_some_and(|a| a.id == id));
        if let Some(window) = known.and_then(|docked| app.get_webview_window(&docked.label)) {
            adopt(app, &workspace, raw, &panel, &window);
            place(app, &workspace);
            continue;
        }
        let (app, workspace) = (app.clone(), workspace.clone());
        tauri::async_runtime::spawn_blocking(move || open_docked(&app, &workspace, &panel, &id));
    }
    Ok(())
}

/// Opens an app for a panel. Runs outside the window thread, where opening would deadlock.
fn open_docked<R: Runtime>(app: &AppHandle<R>, workspace: &str, panel: &str, id: &str) {
    let label = match open_hosted(app, id, true) {
        Ok(label) => label,
        Err(error) => {
            eprintln!("could not open {id}: {error}");
            return app.state::<Workspaces>().tell(workspace, Event::Gone { panel: panel.into() });
        }
    };
    let (handle, workspace, panel) = (app.clone(), workspace.to_string(), panel.to_string());
    let _ = app.run_on_main_thread(move || {
        let Some(window) = handle.get_webview_window(&label) else { return };
        // The panel, or the whole workspace, may have been closed while the app was opening.
        let workspaces = handle.state::<Workspaces>();
        let wanted = workspaces.0.lock().unwrap().get(&workspace).is_some_and(|w| w.slots.contains_key(&panel));
        match handle.get_webview_window(&workspace).and_then(|w| w.hwnd().ok()).filter(|_| wanted) {
            Some(raw) => {
                adopt(&handle, &workspace, raw, &panel, &window);
                place(&handle, &workspace);
            }
            None => drop(window.destroy()),
        }
    });
}

/// Docks an open app window. On the window thread.
fn adopt<R: Runtime>(app: &AppHandle<R>, workspace: &str, raw: HWND, panel: &str, window: &WebviewWindow<R>) {
    let workspaces = app.state::<Workspaces>();
    let docked = window.hwnd().map_err(|e| e.to_string()).and_then(|own| {
        let before = dock::attach(own, raw).map_err(|e| e.to_string())?;
        Ok(Docked { label: window.label().into(), hwnd: own.0 as isize, before })
    });
    match docked {
        Ok(docked) => {
            let mut all = workspaces.0.lock().unwrap();
            if let Some(slot) = all.get_mut(workspace).and_then(|w| w.slots.get_mut(panel)) {
                slot.window = Some(docked);
            }
        }
        Err(error) => {
            eprintln!("could not dock {}: {error}", window.label());
            let _ = window.show();
            workspaces.tell(workspace, Event::Gone { panel: panel.into() });
        }
    }
    announce(app);
}

/// Turns a docked app into a window of its own. False while it is still opening.
#[tauri::command]
pub(crate) async fn workspace_undock<R: Runtime>(window: WebviewWindow<R>, panel: String) -> Result<bool, String> {
    on_window_thread(window, |window, workspaces| undock(window, workspaces, panel)).await
}

fn undock<R: Runtime>(window: &WebviewWindow<R>, workspaces: &Workspaces, panel: String) -> Result<bool, String> {
    let app = window.app_handle();
    let docked = {
        let mut all = workspaces.0.lock().unwrap();
        let slots = &mut all.get_mut(window.label()).ok_or("this window is not a workspace")?.slots;
        let Some(docked) = slots.get(&panel).and_then(|slot| slot.window.clone()) else { return Ok(false) };
        slots.remove(&panel);
        docked
    };
    dock::detach(docked.hwnd(), docked.before, true).map_err(|e| e.to_string())?;
    if let Some(loose) = app.get_webview_window(&docked.label) {
        let _ = loose.show(); // it is, but Tauri has to know as well
        let _ = loose.set_focus();
    }
    announce(app);
    Ok(true)
}

/// Gives the keyboard to the app in a panel.
#[tauri::command]
pub(crate) async fn workspace_focus<R: Runtime>(window: WebviewWindow<R>, panel: String) -> Result<(), String> {
    on_window_thread(window, |window, workspaces| focus(window, workspaces, panel)).await
}

fn focus<R: Runtime>(window: &WebviewWindow<R>, workspaces: &Workspaces, panel: String) -> Result<(), String> {
    let docked = {
        let all = workspaces.0.lock().unwrap();
        let slot = all.get(window.label()).and_then(|w| w.slots.get(&panel));
        slot.filter(|s| s.visible).and_then(|s| s.window.clone())
    };
    if let Some(docked) = docked {
        dock::focus(docked.hwnd(), window.hwnd().map_err(|e| e.to_string())?);
    }
    Ok(())
}

/// Where the cursor is, for a panel that is dragged beyond its window.
#[derive(Serialize)]
pub(crate) struct UnderCursor {
    window: String,
    /// In CSS pixels of the page.
    x: f64,
    y: f64,
}

/// The workspace window under the cursor, or none if something else is there.
#[tauri::command]
pub(crate) async fn workspace_under_cursor<R: Runtime>(window: WebviewWindow<R>) -> Result<Option<UnderCursor>, String> {
    on_window_thread(window, |window, workspaces| {
        let Some((cursor, top)) = dock::under_cursor() else { return Ok(None) };
        let labels: Vec<_> = workspaces.0.lock().unwrap().keys().cloned().collect();
        let windows = labels.iter().filter_map(|label| window.app_handle().get_webview_window(label));
        Ok(windows.filter(|w| w.hwnd().is_ok_and(|own| own == top)).find_map(|w| {
            let (at, scale) = (w.inner_position().ok()?, w.scale_factor().ok()?);
            let (x, y) = (f64::from(cursor.0 - at.x) / scale, f64::from(cursor.1 - at.y) / scale);
            Some(UnderCursor { window: w.label().into(), x, y })
        }))
    })
    .await
}

/// The next window that an own page opens belongs under the cursor. With `whole` this window
/// itself moves there.
#[tauri::command]
pub(crate) async fn workspace_tear_off<R: Runtime>(window: WebviewWindow<R>, whole: bool) -> Result<(), String> {
    on_window_thread(window, move |window, _| {
        let cursor = window.cursor_position().map_err(|e| e.to_string())?;
        if whole {
            return to_cursor(window, cursor).map_err(|e| e.to_string());
        }
        *window.state::<Core>().at_cursor.lock().unwrap() = Some(cursor);
        Ok(())
    })
    .await
}

/// Where a window is, in physical pixels: its corner with the title bar, and the size of its page.
/// What a page knows about its place cannot be used for this. Its unit changes from screen to
/// screen, and WebView2 passes on a place left of the main screen as a huge number.
#[derive(Serialize)]
pub(crate) struct Place {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

impl Place {
    /// From the parameter `dk-place=x,y,width,height` of an address.
    pub(crate) fn from_url(url: &Url) -> Option<Self> {
        let (_, text) = url.query_pairs().find(|(name, _)| name == "dk-place")?;
        let numbers: Vec<i32> = text.split(',').map(|n| n.parse().ok()).collect::<Option<_>>()?;
        let &[x, y, width, height] = &numbers[..] else { return None };
        Some(Place { x, y, width: width.try_into().ok()?, height: height.try_into().ok()? })
    }

    /// Moves a window there. Does nothing if no screen has this place any more.
    pub(crate) fn apply<R: Runtime>(&self, window: &WebviewWindow<R>) -> tauri::Result<()> {
        if !is_on_screen(window, self.x, self.y)? {
            return Ok(());
        }
        // On a screen with another scaling Windows changes the size, so that comes second.
        window.set_position(PhysicalPosition::new(self.x, self.y))?;
        window.set_size(PhysicalSize::new(self.width, self.height))
    }
}

/// Whether the title bar of a window with this corner could be seen and grabbed.
pub(crate) fn is_on_screen<R: Runtime>(window: &WebviewWindow<R>, x: i32, y: i32) -> tauri::Result<bool> {
    let (x, y) = (x.saturating_add(60), y.saturating_add(15));
    Ok(window.available_monitors()?.iter().any(|screen| {
        let (at, size) = (screen.position(), screen.size());
        x >= at.x && x < at.x + size.width as i32 && y >= at.y && y < at.y + size.height as i32
    }))
}

#[tauri::command]
pub(crate) async fn workspace_place<R: Runtime>(window: WebviewWindow<R>) -> Result<Place, String> {
    on_window_thread(window, |window, _| {
        let at = window.outer_position().map_err(|e| e.to_string())?;
        let size = window.inner_size().map_err(|e| e.to_string())?;
        Ok(Place { x: at.x, y: at.y, width: size.width, height: size.height })
    })
    .await
}

/// Puts a window where the cursor is on its first tab.
pub(crate) fn to_cursor<R: Runtime>(window: &WebviewWindow<R>, cursor: PhysicalPosition<f64>) -> tauri::Result<()> {
    let scale = window.scale_factor()?;
    window.set_position(PhysicalPosition::new(cursor.x - 60.0 * scale, cursor.y - 50.0 * scale))
}

/// An app window got the keyboard: its workspace marks the panel.
pub(crate) fn on_focus<R: Runtime>(app: &AppHandle<R>, label: &str) {
    let workspaces = app.state::<Workspaces>();
    let Some((workspace, panel)) = workspaces.find(label) else { return };
    let raw = |label: &str| app.get_webview_window(label).and_then(|w| w.hwnd().ok());
    if let (Some(own), Some(of)) = (raw(label), raw(&workspace))
        && dock::focused(own, of)
    {
        workspaces.tell(&workspace, Event::Focused { panel });
    }
}

/// A window is gone: a workspace with all it held, or an app that may have been docked.
pub(crate) fn on_destroyed<R: Runtime>(app: &AppHandle<R>, label: &str) {
    let workspaces = app.state::<Workspaces>();
    workspaces.1.lock().unwrap().retain(|w| w.window.label != label);
    if workspaces.0.lock().unwrap().remove(label).is_some() {
        return;
    }
    if let Some((workspace, panel)) = workspaces.find(label) {
        if let Some(w) = workspaces.0.lock().unwrap().get_mut(&workspace) {
            w.slots.remove(&panel);
        }
        workspaces.tell(&workspace, Event::Gone { panel });
    }
    announce(app);
}
