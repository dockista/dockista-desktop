// The WebView2 environment all windows share, and what happens when a page crashes.
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, Runtime, WebviewWindow};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE, CreateCoreWebView2EnvironmentWithOptions,
    ICoreWebView2Environment, ICoreWebView2EnvironmentOptions,
};
use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2EnvironmentCompletedHandler, ProcessFailedEventHandler,
    WindowCloseRequestedEventHandler,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::core::{HSTRING, PCWSTR};

use crate::Core;

#[derive(Clone)]
struct Shared(ICoreWebView2Environment);
// SAFETY: made and used on the window thread. Other threads only hand it on, inside a window
// builder, which Tauri sends to that thread.
unsafe impl Send for Shared {}

#[derive(Default)]
pub(crate) struct Browser(Mutex<Option<Shared>>);

/// The environment. All windows of an app need the same one: Windows refuses a second with
/// other options for the same data folder.
pub(crate) fn environment<R: Runtime>(app: &AppHandle<R>) -> Result<ICoreWebView2Environment, String> {
    if let Some(Shared(known)) = app.state::<Browser>().0.lock().unwrap().clone() {
        return Ok(known);
    }
    let (send, receive) = mpsc::channel();
    let handle = app.clone();
    // Runs at once if this is the window thread already.
    app.run_on_main_thread(move || drop(send.send(create(&handle).map(Shared)))).map_err(|e| e.to_string())?;
    let made = receive.recv().map_err(|_| "the app is closing")??;
    *app.state::<Browser>().0.lock().unwrap() = Some(made.clone());
    Ok(made.0)
}

/// Forgets the environment, for another try after an error.
pub(crate) fn forget<R: Runtime>(app: &AppHandle<R>) {
    *app.state::<Browser>().0.lock().unwrap() = None;
}

fn create<R: Runtime>(app: &AppHandle<R>) -> Result<ICoreWebView2Environment, String> {
    let core = app.state::<Core>();
    let folder = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    let options = CoreWebView2EnvironmentOptions::default();
    // The first two are what Tauri switches off as well: a small menu over selected text, and
    // its counterpart for PDF. Tauri switches off SmartScreen too.
    let mut off = String::from("--disable-features=msWebOOUI,msPdfOOUI");
    if !core.smart_screen {
        off.push_str(",msSmartScreenProtection");
    }
    let (send, receive) = mpsc::channel();
    // SAFETY: plain setters on an object of our own, and a call on the window thread.
    unsafe {
        // Tauri does this as well, but only with the first window. A second time does no harm.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        options.set_additional_browser_arguments(off);
        options.set_allow_single_sign_on_using_os_primary_account(core.single_sign_on);
        // Crash reports stay in the data folder. Otherwise they go to Microsoft.
        options.set_is_custom_crash_reporting_enabled(true);
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &HSTRING::from(folder.as_path()),
            &ICoreWebView2EnvironmentOptions::from(options),
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |error, environment| {
                let _ = send.send(error.map(|()| environment));
                Ok(())
            })),
        )
        .map_err(|e| e.to_string())?;
    }
    let made = webview2_com::wait_with_pump(receive).map_err(|e| format!("{e:?}"))?;
    made.map_err(|e| e.to_string())?.ok_or("WebView2 gave no environment".into())
}

/// Two things Tauri leaves open.
///
/// A page is loaded again after its process crashed or hung. Not more than three times a
/// minute: a page that crashes at once would keep the computer busy for good.
///
/// `window.close()` closes the window. Tauri only takes the page out and leaves an empty frame.
pub(crate) fn look_after<R: Runtime>(window: &WebviewWindow<R>) {
    let (target, closing) = (window.clone(), window.clone());
    let _ = window.with_webview(move |webview| {
        let recent: Mutex<Vec<Instant>> = Mutex::default();
        // SAFETY: on the window thread, where Tauri calls this. The handler lives with the page.
        unsafe {
            let Ok(page) = webview.controller().CoreWebView2() else { return };
            let handler = ProcessFailedEventHandler::create(Box::new(move |_, event| {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                if let Some(event) = event {
                    event.ProcessFailedKind(&mut kind)?;
                }
                eprintln!("{}: a process of the page failed ({})", target.label(), kind.0);
                let is_page = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                    || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE;
                let mut recent = recent.lock().unwrap();
                recent.retain(|at| at.elapsed() < Duration::from_secs(60));
                if is_page && recent.len() < 3 {
                    recent.push(Instant::now());
                    // Not from in here: WebView2 is in the middle of reporting, and may have
                    // more pages of the same process to report.
                    let target = target.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(200));
                        let _ = target.reload();
                    });
                }
                Ok(())
            }));
            let mut token = 0;
            let _ = page.add_ProcessFailed(&handler, &mut token);
            let handler = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                let closing = closing.clone();
                // Not from in here either. And not destroy: a workspace has to let go of its web
                // apps first, or they are gone with it.
                std::thread::spawn(move || drop(closing.close()));
                Ok(())
            }));
            let _ = page.add_WindowCloseRequested(&handler, &mut token);
        }
    });
}
