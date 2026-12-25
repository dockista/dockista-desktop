//! Dockable workspaces for Tauri apps: your own panels and isolated web apps side by side,
//! in tabs and split panes that the user arranges.
//!
//! ```no_run
//! tauri::Builder::default()
//!     .plugin(tauri_plugin_dockista::Builder::new().build())
//! # ;
//! ```
//!
//! The page of a window becomes a workspace with `createWorkspace` of `@dockista/desktop`.
//! Windows only, so far. The guide is in the
//! [repository](https://github.com/dockista/dockista-desktop/tree/main/docs).

#[cfg(not(windows))]
compile_error!("tauri-plugin-dockista works on Windows only so far");

mod browser;
mod bus;
pub mod dock;
mod workspaces;

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::ipc::CapabilityBuilder;
use tauri::plugin::TauriPlugin;
use tauri::webview::{NewWindowResponse, PermissionKind, PermissionResponse};
use tauri::{
    AppHandle, LogicalPosition, Manager, PhysicalPosition, RunEvent, Runtime, State, Url, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

pub use bus::{Message, Sender};
pub use workspaces::{docked, open_workspace};

/// A web app that can be opened next to your own panels. It runs isolated: it may send and
/// receive messages, from its own origin only, and nothing else.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct App {
    /// Unique, your choice.
    pub id: String,
    pub title: String,
    /// `https`, or `http` for localhost. Give each app an origin of its own: two apps on one
    /// origin are one and the same site to the browser.
    pub url: Url,
    /// What the app may use of the computer. It is not asked for, and nothing is allowed that
    /// is not listed.
    #[serde(default)]
    pub permissions: Vec<Permission>,
    /// Whether the app may open windows, as many sign-ins do. They are plain browser windows
    /// that show their address, without any connection to your app. Default: yes.
    #[serde(default = "yes")]
    pub popups: bool,
}

fn yes() -> bool {
    true
}

impl App {
    pub fn new(id: impl Into<String>, title: impl Into<String>, url: Url) -> Self {
        App { id: id.into(), title: title.into(), url, permissions: Vec::new(), popups: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Permission {
    Camera,
    Microphone,
    Geolocation,
    Notifications,
    ClipboardRead,
    DisplayCapture,
}

impl Permission {
    fn allows(self, kind: &PermissionKind) -> bool {
        matches!(
            (self, kind),
            (Permission::Camera, PermissionKind::Camera)
                | (Permission::Microphone, PermissionKind::Microphone)
                | (Permission::Geolocation, PermissionKind::Geolocation)
                | (Permission::Notifications, PermissionKind::Notifications)
                | (Permission::ClipboardRead, PermissionKind::ClipboardRead)
                | (Permission::DisplayCapture, PermissionKind::DisplayCapture)
        )
    }
}

/// The section `plugins.dockista` of tauri.conf.json.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Config {
    pub apps: Vec<App>,
    /// The page of a further workspace window. `index.html` if not set.
    pub workspace_page: Option<String>,
    /// Its title. The product name if not set.
    pub workspace_title: Option<String>,
    /// Signs web apps in with the Windows account of the user where they accept it (Microsoft
    /// Entra ID). Off by default, because every web app can make use of it.
    pub single_sign_on: bool,
    /// Checks addresses with Microsoft Defender SmartScreen. On if not set.
    pub smart_screen: Option<bool>,
}

type Observer = Box<dyn Fn(&Message) + Send + Sync>;

/// Sets the plugin up. What is set here wins over tauri.conf.json.
#[derive(Default)]
pub struct Builder {
    apps: Option<Vec<App>>,
    on_message: Option<Observer>,
}

impl Builder {
    /// Call this at the start of `main`, before any thread runs: it removes the `WEBVIEW2_*`
    /// environment variables. Through them another program could open a remote debugging port
    /// into every page of your app.
    pub fn new() -> Self {
        for (name, _) in std::env::vars_os() {
            // Windows ignores the case of variable names.
            if name.to_string_lossy().to_uppercase().starts_with("WEBVIEW2_") {
                // SAFETY: see above, no other thread exists yet.
                unsafe { std::env::remove_var(&name) };
            }
        }
        Self::default()
    }

    /// The web apps, for example loaded from your server, instead of those in the config.
    pub fn apps(mut self, apps: Vec<App>) -> Self {
        self.apps = Some(apps);
        self
    }

    /// Sees every message on the bus with its sender, for a log or an audit trail. Runs on
    /// the window thread, inside a call from Tauri: hand slow work, and everything that opens
    /// or changes a window, to a thread of your own. The app would hang otherwise.
    pub fn on_message(mut self, observe: impl Fn(&Message) + Send + Sync + 'static) -> Self {
        self.on_message = Some(Box::new(observe));
        self
    }

    pub fn build<R: Runtime>(self) -> TauriPlugin<R, Option<Config>> {
        tauri::plugin::Builder::<R, Option<Config>>::new("dockista")
            .invoke_handler(tauri::generate_handler![
                bus::publish,
                bus::subscribe,
                apps,
                open_app_command,
                workspaces::open_workspace_command,
                workspaces::workspace_attach,
                workspaces::workspace_sync,
                workspaces::workspace_undock,
                workspaces::workspace_focus,
                workspaces::workspace_under_cursor,
                workspaces::workspace_tear_off,
                workspaces::workspace_place
            ])
            .setup(move |app, api| {
                let config = api.config().clone().unwrap_or_default();
                let apps = self.apps.unwrap_or(config.apps);
                check(&apps)?;
                for (index, entry) in apps.iter().enumerate() {
                    // A hosted app may use the bus, from its own origin, in its own windows.
                    app.add_capability(
                        CapabilityBuilder::new(format!("dockista-app-{index}"))
                            .local(false)
                            .remote(format!("{}/*", entry.url.origin().ascii_serialization()))
                            .window(format!("{HOSTED}{index}-*"))
                            .permission("dockista:bus"),
                    )?;
                }
                app.manage(Core {
                    apps,
                    page: config.workspace_page.unwrap_or("index.html".into()),
                    title: config
                        .workspace_title
                        .or(app.config().product_name.clone())
                        .unwrap_or_default(),
                    next: AtomicU32::new(1),
                    at_cursor: Mutex::default(),
                    single_sign_on: config.single_sign_on,
                    smart_screen: config.smart_screen.unwrap_or(true),
                    on_message: self.on_message,
                });
                app.manage(browser::Browser::default());
                app.manage(bus::Bus::default());
                app.manage(workspaces::Workspaces::default());
                Ok(())
            })
            // Called under the same lock as commands, see on_window_thread: nothing in here
            // may change a window.
            .on_event(|app, event| {
                let RunEvent::WindowEvent { label, event, .. } = event else { return };
                match event {
                    WindowEvent::Destroyed => {
                        app.state::<bus::Bus>().leave(label);
                        workspaces::on_destroyed(app, label);
                    }
                    WindowEvent::Focused(true) => workspaces::on_focus(app, label),
                    _ => {}
                }
            })
            .build()
    }
}

/// Labels of the windows of hosted apps start with this. The plugin alone gives them out.
const HOSTED: &str = "dockista-app-";

pub(crate) struct Core {
    apps: Vec<App>,
    page: String,
    title: String,
    next: AtomicU32,
    /// Where the next window opens: a panel was dragged there, out of its window.
    at_cursor: Mutex<Option<PhysicalPosition<f64>>>,
    single_sign_on: bool,
    smart_screen: bool,
    on_message: Option<Observer>,
}

impl Core {
    fn workspace_label(&self) -> String {
        format!("dockista-workspace-{}", self.next.fetch_add(1, Ordering::Relaxed))
    }

    /// The app behind the window of a hosted app, from its label.
    fn app_of(&self, label: &str) -> Option<&App> {
        let index = label.strip_prefix(HOSTED)?.split('-').next()?.parse::<usize>().ok()?;
        self.apps.get(index)
    }

    /// Who a window is, if it still shows what it was opened for. A check of our own, next to
    /// Tauri's capabilities. It looks at the page in the window; for frames inside that page
    /// only the capability decides.
    fn identify<R: Runtime>(&self, window: &WebviewWindow<R>) -> Result<Sender, String> {
        let label = window.label().to_string();
        if !label.starts_with(HOSTED) {
            own_page(window)?;
            return Ok(Sender { app: None, window: label });
        }
        let app = self.app_of(&label).ok_or("unknown app")?;
        let shown = window.url().map_err(|e| e.to_string())?;
        if shown.origin() != app.url.origin() {
            return Err("this window has left its app".into());
        }
        Ok(Sender { app: Some(app.id.clone()), window: label })
    }
}

/// Refuses everything but a page of the app itself.
fn own_page<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), String> {
    let shown = window.url().map_err(|e| e.to_string())?;
    if window.label().starts_with(HOSTED) || !is_own(window.app_handle(), &shown) {
        return Err("only a page of the app itself may do this".into());
    }
    Ok(())
}

fn is_own<R: Runtime>(app: &AppHandle<R>, url: &Url) -> bool {
    let built_in = url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost");
    let dev = app.config().build.dev_url.as_ref();
    built_in || dev.is_some_and(|dev| tauri::is_dev() && dev.origin() == url.origin())
}

/// Makes a window of your own fit in: call it on the builder of every window you open yourself.
/// It shares the browser environment with the others, `window.open` works in it, and its page is
/// loaded again after a crash. `open_windows` and `open_workspace` do this already.
pub fn build_window<'a, R: Runtime, M: Manager<R>>(
    app: &AppHandle<R>,
    label: &str,
    builder: WebviewWindowBuilder<'a, R, M>,
) -> Result<WebviewWindow<R>, String> {
    let environment = browser::environment(app)?;
    let window = with_popups(app, label, builder.with_environment(environment)).build().map_err(|e| e.to_string())?;
    browser::look_after(&window);
    Ok(window)
}

/// `window.open` of an own page opens an own window, with a label like that of further
/// workspaces. That is how panels move into windows of their own with `@dockista/popout`.
/// Other addresses are refused. Such a window closes together with the one that opened it.
fn with_popups<'a, R: Runtime, M: Manager<R>>(
    app: &AppHandle<R>,
    opener: &str,
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    let (app, opener) = (app.clone(), opener.to_string());
    builder.on_new_window(move |url, features| {
        if !is_own(&app, &url) {
            return NewWindowResponse::Deny;
        }
        let core = app.state::<Core>();
        let label = core.workspace_label();
        // A place left of the main screen or above it arrives as a number that has overflowed.
        // Tauri would panic on it, so the features are not handed on as they are.
        let at = features.position().map(|at| LogicalPosition::new(f64::from(at.x as u32 as i32), f64::from(at.y as u32 as i32)));
        let at_cursor = core.at_cursor.lock().unwrap().take();
        // The page comes from the opener, about:blank only holds its place.
        let blank = WebviewUrl::External("about:blank".parse().expect("an address"));
        let mut popup = WebviewWindowBuilder::new(&app, &label, blank)
            .title(&core.title)
            .with_environment(features.opener().environment.clone())
            .on_document_title_changed(|window, title| drop(window.set_title(&title)));
        if let Some(size) = features.size() {
            popup = popup.inner_size(size.width, size.height);
        }
        match with_popups(&app, &label, popup).build() {
            Ok(window) => {
                // A page knows its own place on the screen, without the title bar. If it asks for
                // that place again, the title bar must not push it down every time.
                if let (Some(at), Ok(outer), Ok(inner), Ok(scale)) =
                    (at, window.outer_position(), window.inner_position(), window.scale_factor())
                {
                    let at = at.to_physical::<i32>(scale);
                    let (x, y) = (at.x - inner.x + outer.x, at.y - inner.y + outer.y);
                    if workspaces::is_on_screen(&window, x, y).unwrap_or(false) {
                        let _ = window.set_position(PhysicalPosition::new(x, y));
                    }
                }
                // Exact, if the page says it that way.
                if let Some(place) = workspaces::Place::from_url(&url) {
                    let _ = place.apply(&window);
                }
                if let Some(cursor) = at_cursor {
                    let _ = workspaces::to_cursor(&window, cursor);
                }
                browser::look_after(&window);
                let popup = window.clone();
                if let Some(opener) = app.get_webview_window(&opener) {
                    opener.on_window_event(move |event| {
                        if let WindowEvent::Destroyed = event {
                            let _ = popup.destroy();
                        }
                    });
                }
                NewWindowResponse::Create { window }
            }
            Err(error) => {
                eprintln!("could not open a window: {error}");
                NewWindowResponse::Deny
            }
        }
    })
}

fn check(apps: &[App]) -> Result<(), String> {
    let mut ids = HashSet::new();
    for App { id, url, .. } in apps {
        if id.is_empty() || id.len() > 100 {
            return Err(format!("dockista: {url} needs an id of up to 100 characters"));
        }
        if !ids.insert(id) {
            return Err(format!("dockista: the app id {id} is used twice"));
        }
        // The host becomes part of a URL pattern in the app's capability, so nothing that
        // such a pattern would read as a wildcard may get in.
        let host = url.host_str().unwrap_or_default();
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.';
        if host.is_empty() || !host.chars().all(plain) {
            return Err(format!("dockista: {id}: {url} has a host name that is not accepted"));
        }
        let local = matches!(host, "localhost" | "127.0.0.1");
        if url.scheme() != "https" && !(url.scheme() == "http" && local) {
            return Err(format!("dockista: {id}: {url} must use https (http is for localhost only)"));
        }
    }
    Ok(())
}

/// Opens a web app in a window of its own and returns the label of that window. Not from a
/// synchronous command: creating a window there deadlocks on Windows.
pub fn open_app<R: Runtime>(app: &AppHandle<R>, id: &str) -> Result<String, String> {
    let label = open_hosted(app, id, false)?;
    workspaces::announce(app);
    Ok(label)
}

/// A window that is meant for a workspace opens invisible, the workspace shows it.
fn open_hosted<R: Runtime>(app: &AppHandle<R>, id: &str, docked: bool) -> Result<String, String> {
    let core = app.state::<Core>();
    let index = core.apps.iter().position(|a| a.id == id).ok_or(format!("unknown app {id}"))?;
    let entry = &core.apps[index];
    // The label carries the index: that ties the window to its capability and its identity.
    let label = format!("{HOSTED}{index}-{}", core.next.fetch_add(1, Ordering::Relaxed));
    let (origin, handle, leaving) = (entry.url.origin(), app.clone(), label.clone());
    let (popups, permissions) = (entry.popups, entry.permissions.clone());
    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(entry.url.clone()))
        .with_environment(browser::environment(app)?)
        .title(&entry.title)
        .inner_size(720.0, 480.0)
        .visible(!docked)
        .focused(!docked)
        .initialization_script(include_str!("preload.js"))
        // Without this Tauri takes over drag and drop, and the app's own stops working.
        .disable_drag_drop_handler()
        // A page from elsewhere must not inherit the subscription of the app it replaced.
        // When the window comes back to its app, the preload subscribes again.
        .on_navigation(move |target| {
            if target.origin() != origin {
                handle.state::<bus::Bus>().leave(&leaving);
            }
            true
        })
        // Allow means a window of WebView2 itself: no preload, no commands, and an address bar.
        .on_new_window(move |url, _| match url.scheme() {
            "https" | "http" | "about" if popups => NewWindowResponse::Allow,
            _ => NewWindowResponse::Deny,
        })
        .on_permission_request(move |_, kind| {
            let allowed = permissions.iter().any(|permission| permission.allows(&kind));
            if allowed { PermissionResponse::Allow } else { PermissionResponse::Deny }
        })
        .build()
        .map_err(|e| e.to_string())?;
    browser::look_after(&window);
    Ok(label)
}

/// Opens the windows of tauri.conf.json that have `"create": false`. Call it from `setup`.
/// After a crash WebView2 holds on to its data folder for a few seconds and refuses a new
/// start with "resource in use". This tries again for a while; Tauri alone would give up.
/// All windows in tauri.conf.json need `"create": false`, because those Tauri opens itself have
/// another browser environment, and Windows allows only one.
pub fn open_windows<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let started = Instant::now();
    for config in app.config().app.windows.iter().filter(|w| !w.create) {
        let builder = || WebviewWindowBuilder::from_config(app, config).map_err(|e| e.to_string());
        while let Err(error) = build_window(app, &config.label, builder()?) {
            browser::forget(app);
            if started.elapsed() > Duration::from_secs(20) {
                return Err(error);
            }
            eprintln!("{} did not open, trying again: {error}", config.label);
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    Ok(())
}

#[tauri::command]
fn apps<R: Runtime>(window: WebviewWindow<R>, core: State<Core>) -> Result<Vec<App>, String> {
    own_page(&window)?;
    Ok(core.apps.clone())
}

// async: creating a window from a synchronous command deadlocks on Windows.
#[tauri::command(rename = "open_app")]
async fn open_app_command<R: Runtime>(window: WebviewWindow<R>, id: String) -> Result<String, String> {
    own_page(&window)?;
    open_app(window.app_handle(), &id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_read_from_an_address() {
        let place = |query: &str| workspaces::Place::from_url(&format!("http://tauri.localhost/?{query}").parse().unwrap());
        assert!(place("dk-node=a&dk-place=-1500,150,800,600").is_some());
        for bad in ["", "dk-place=", "dk-place=1,2,3", "dk-place=1,2,-3,4", "dk-place=1,2,3,99999999999", "dk-place=a,b,c,d"] {
            assert!(place(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_apps_are_checked() {
        let apps = |entries: &[(&str, &str)]| -> Vec<App> {
            entries.iter().map(|(id, url)| App::new(*id, "", url.parse().unwrap())).collect()
        };
        assert!(check(&apps(&[("a", "https://a.example.com/x"), ("b", "http://localhost:4801/")])).is_ok());
        for bad in [
            &[("a", "http://a.example.com/")][..],                              // plain http off this machine
            &[("a", "https://a.example.com/"), ("a", "https://b.example.com/")], // id twice
            &[("a", "https://*.example.com/")],                                 // wildcard in the host
            &[("", "https://a.example.com/")],                                   // no id
            &[("a", "file:///c:/x.html")],                                      // no host at all
        ] {
            assert!(check(&apps(bad)).is_err(), "{}", bad[0].1);
        }
    }
}
