// Puts app windows into a frame window, as its children, and takes them out again. This module knows
// window handles and nothing else, so another container could use it as it is.
//
// An app window stays the same window all the time: its page never reloads. Only its style
// and its parent change, and both are put back on the way out.
//
// The alternative, windows that lie above the frame and follow it, was tried and dropped:
// they trail visibly behind a frame that is moved (docs/recherche-finanzbranche.md, 10.3).
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, HRGN, RGN_DIFF, SetWindowRgn};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

#[derive(Clone, Copy, Default, PartialEq, Debug, serde::Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// The part of an app window that can be seen: without its rounded corners, and without the
/// places where a menu or a floating panel of the page lies above it. In pixels of the window.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Clip {
    pub radius: i32,
    pub holes: Vec<Rect>,
}

/// The look of an app window before it was docked.
#[derive(Clone, Copy)]
pub struct Undocked {
    style: isize,
    ex_style: isize,
}

const FRAME_STYLE: u32 =
    WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0;
const REFOCUS: u32 = WM_APP + 0x3d0;

/// Prepares a frame window. Call once, on its thread.
pub fn watch(frame: HWND) {
    // SAFETY: the subclass has no data of its own and lives as long as the window.
    let _ = unsafe { SetWindowSubclass(frame, Some(frame_proc), 1, 0) };
}

/// When the frame is activated by anything but a click, for example with Alt+Tab, the
/// keyboard goes back to the app that had it last. A click decides for itself.
unsafe extern "system" fn frame_proc(
    frame: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if message == WM_ACTIVATE && (wparam.0 & 0xffff) as u32 == WA_ACTIVE {
            // Posted, because the default handling still sets the focus itself.
            let _ = PostMessageW(Some(frame), REFOCUS, WPARAM(0), LPARAM(0));
        }
        if message == REFOCUS {
            let app = HWND(GetPropW(frame, w!("dockista.focus")).0);
            let usable = IsWindow(Some(app)).as_bool() && IsChild(frame, app).as_bool() && IsWindowVisible(app).as_bool();
            // Not when it has the keyboard already. WebView2 hands the focus over in its own
            // time, and a second request can overtake a newer one for another app.
            if usable && !has_keyboard(app) {
                let _ = SetFocus(Some(app));
            }
            return LRESULT(0);
        }
        DefSubclassProc(frame, message, wparam, lparam)
    }
}

/// Puts a window into a frame. It is invisible until `place`.
pub fn attach(app: HWND, frame: HWND) -> windows::core::Result<Undocked> {
    unsafe {
        let before = Undocked {
            style: GetWindowLongPtrW(app, GWL_STYLE),
            ex_style: GetWindowLongPtrW(app, GWL_EXSTYLE),
        };
        let _ = ShowWindow(app, SW_HIDE);
        let style = before.style & !(FRAME_STYLE as isize | WS_VISIBLE.0 as isize | WS_MAXIMIZE.0 as isize);
        SetWindowLongPtrW(app, GWL_STYLE, style | WS_CHILD.0 as isize);
        SetWindowLongPtrW(app, GWL_EXSTYLE, before.ex_style & !(WS_EX_APPWINDOW.0 | WS_EX_WINDOWEDGE.0) as isize);
        if let Err(error) = SetParent(app, Some(frame)) {
            SetWindowLongPtrW(app, GWL_STYLE, before.style);
            SetWindowLongPtrW(app, GWL_EXSTYLE, before.ex_style);
            return Err(error);
        }
        Ok(before)
    }
}

/// Takes a window out of its frame and leaves it where it is on the screen, with its old
/// borders around it. Invisible, unless `show` is set.
pub fn detach(app: HWND, before: Undocked, show: bool) -> windows::core::Result<()> {
    unsafe {
        let mut at = RECT::default();
        GetWindowRect(app, &mut at)?;
        let _ = ShowWindow(app, SW_HIDE);
        SetParent(app, None)?;
        SetWindowRgn(app, None, false);
        let style = before.style & !(WS_VISIBLE.0 as isize | WS_MAXIMIZE.0 as isize | WS_MINIMIZE.0 as isize);
        SetWindowLongPtrW(app, GWL_STYLE, style);
        SetWindowLongPtrW(app, GWL_EXSTYLE, before.ex_style);
        // A step down and to the right, so that it is seen that the window came loose.
        let (width, height) = ((at.right - at.left).max(320), (at.bottom - at.top).max(200));
        SetWindowPos(app, Some(HWND_TOP), at.left + 24, at.top + 24, width, height, SWP_FRAMECHANGED | SWP_NOACTIVATE | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW })
    }
}

/// Moves, shows and hides all app windows of a frame in one step. The rectangles are in
/// physical pixels of the frame's client area.
pub fn place(windows: &[(HWND, Rect, bool)]) -> windows::core::Result<()> {
    if windows.is_empty() {
        return Ok(());
    }
    unsafe {
        let mut batch = BeginDeferWindowPos(windows.len() as i32)?;
        for &(app, rect, visible) in windows {
            let mut flags = SWP_NOACTIVATE;
            // Without a size of its own a hidden panel keeps the one it had: the page in it
            // would lay itself out for nothing otherwise.
            flags |= if visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE };
            batch = DeferWindowPos(batch, app, Some(HWND_TOP), rect.x, rect.y, rect.width, rect.height, flags)?;
        }
        EndDeferWindowPos(batch)
    }
}

/// The cursor in physical pixels of the screen, and the top-level window under it.
pub fn under_cursor() -> Option<((i32, i32), HWND)> {
    unsafe {
        let mut at = POINT::default();
        GetCursorPos(&mut at).ok()?;
        Some(((at.x, at.y), GetAncestor(WindowFromPoint(at), GA_ROOT)))
    }
}

/// Whether the keyboard is in this window or in anything inside it.
pub fn has_keyboard(window: HWND) -> bool {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe { GetGUIThreadInfo(0, &mut info).is_ok() && (info.hwndFocus == window || IsChild(window, info.hwndFocus).as_bool()) }
}

/// Cuts an app window to the part that can be seen.
pub fn clip(app: HWND, size: Rect, clip: &Clip) {
    unsafe {
        if *clip == Clip::default() {
            SetWindowRgn(app, None, true);
            return;
        }
        // The corners at the top stay: the tabs are there.
        let region = CreateRoundRectRgn(0, -clip.radius, size.width + 1, size.height + 1, 2 * clip.radius, 2 * clip.radius);
        for hole in &clip.holes {
            let cut: HRGN = CreateRectRgn(hole.x, hole.y, hole.x + hole.width, hole.y + hole.height);
            CombineRgn(Some(region), Some(region), Some(cut), RGN_DIFF);
            let _ = DeleteObject(cut.into());
        }
        SetWindowRgn(app, Some(region), true); // the window owns the region now
    }
}

/// Gives the keyboard to a docked app.
pub fn focus(app: HWND, frame: HWND) {
    unsafe {
        // Noted before it happens, so that an activation on its way goes to this app too.
        let _ = SetPropW(frame, w!("dockista.focus"), Some(HANDLE(app.0)));
        let _ = SetFocus(Some(app));
    }
}

/// An app says that it got the keyboard. Remembers it for its frame. False if that is
/// already over: the message comes late, and another app may have the keyboard by now.
pub fn focused(app: HWND, frame: HWND) -> bool {
    if !has_keyboard(app) {
        return false;
    }
    unsafe {
        let _ = SetPropW(frame, w!("dockista.focus"), Some(HANDLE(app.0)));
    }
    true
}
