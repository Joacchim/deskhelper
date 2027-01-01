//! The help button window: its shape, and the screen changes it must follow.

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateEllipticRgn, DeleteObject, GetDC, GetPixel, ReleaseDC, SetWindowRgn, CLR_INVALID, HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, GetWindowLongPtrW, SetWindowLongPtrW, GWLP_WNDPROC, WM_DISPLAYCHANGE, WM_DPICHANGED, WNDPROC,
};

use crate::Error;

/// The window procedure `watch_screen` wraps, and where it reports screen changes.
static PREVIOUS: AtomicIsize = AtomicIsize::new(0);
static CHANGED: Mutex<Option<Sender<()>>> = Mutex::new(None);

/// Sends on `changed` whenever Windows tells `window` the screen changed: resolution
/// (`WM_DISPLAYCHANGE`) or scale (`WM_DPICHANGED`). Wraps the window's procedure, so it serves
/// one window at a time: call it again only for a new window, once the previous one is gone.
#[allow(unsafe_code)]
pub fn watch_screen(window: *mut c_void, changed: Sender<()>) -> Result<(), Error> {
    *CHANGED.lock().unwrap_or_else(|e| e.into_inner()) = Some(changed);
    // SAFETY: `window` is a live window handle owned by this process.
    let previous = unsafe { GetWindowLongPtrW(HWND(window), GWLP_WNDPROC) };
    if previous == 0 {
        return Err(Error::Call("GetWindowLongPtrW"));
    }
    // Stored before the swap: `forward` may run as soon as it is installed.
    PREVIOUS.store(previous, Ordering::SeqCst);
    // SAFETY: as above; `forward` passes every message on to `previous`.
    if unsafe { SetWindowLongPtrW(HWND(window), GWLP_WNDPROC, forward as *const () as isize) } == 0 {
        return Err(Error::Call("SetWindowLongPtrW"));
    }
    Ok(())
}

#[allow(unsafe_code)]
extern "system" fn forward(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_DISPLAYCHANGE || message == WM_DPICHANGED {
        if let Some(changed) = CHANGED.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = changed.send(());
        }
    }
    // SAFETY: PREVIOUS holds the procedure Windows gave for this window, a valid WNDPROC.
    let previous = unsafe { std::mem::transmute::<isize, WNDPROC>(PREVIOUS.load(Ordering::SeqCst)) };
    // SAFETY: the message is passed on unchanged to the window's own procedure.
    unsafe { CallWindowProcW(previous, window, message, wparam, lparam) }
}

/// The colour of the screen pixel at (`x`, `y`), in physical pixels, as red, green, blue.
#[allow(unsafe_code)]
pub fn screen_pixel(x: i32, y: i32) -> Result<[u8; 3], Error> {
    // SAFETY: the screen's device context, released below on every path.
    let screen = unsafe { GetDC(None) };
    if screen.is_invalid() {
        return Err(Error::Call("GetDC"));
    }
    // SAFETY: `screen` is the live context obtained above.
    let colour = unsafe { GetPixel(screen, x, y) };
    // SAFETY: released once, by the thread that got it.
    unsafe { ReleaseDC(None, screen) };
    if colour == COLORREF(CLR_INVALID) {
        return Err(Error::Call("GetPixel"));
    }
    let [red, green, blue, _] = colour.0.to_le_bytes();
    Ok([red, green, blue])
}

/// Cuts a window to the circle inscribed in the square at (`left`, `top`) of side `diameter`,
/// in window pixels: Windows draws nothing of the window outside it and sends it no clicks.
#[allow(unsafe_code)]
pub fn clip_to_circle(window: *mut c_void, left: i32, top: i32, diameter: i32) -> Result<(), Error> {
    // SAFETY: plain coordinates; the region returned is owned here until SetWindowRgn takes it.
    let region = unsafe { CreateEllipticRgn(left, top, left + diameter + 1, top + diameter + 1) };
    if region.is_invalid() {
        return Err(Error::Call("CreateEllipticRgn"));
    }
    // SAFETY: `window` is a live window handle; on success the system owns `region`.
    if unsafe { SetWindowRgn(HWND(window), Some(region), true) } == 0 {
        // SAFETY: the system did not take `region`, so it is freed here, once.
        let _ = unsafe { DeleteObject(HGDIOBJ(region.0)) };
        return Err(Error::Call("SetWindowRgn"));
    }
    Ok(())
}
