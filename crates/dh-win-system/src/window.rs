//! The help button window's shape.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{CreateEllipticRgn, DeleteObject, SetWindowRgn, HGDIOBJ};

use crate::Error;

/// Cuts a window to the circle inscribed in the square at (`left`, `top`) of side `diameter`,
/// in window pixels: Windows draws nothing of the window outside it and sends it no clicks.
#[allow(unsafe_code)]
pub fn clip_to_circle(window: *mut c_void, left: i32, top: i32, diameter: i32) -> Result<(), Error> {
    // SAFETY: plain coordinates; the region returned is owned here until SetWindowRgn takes it.
    let region = unsafe { CreateEllipticRgn(left, top, left + diameter + 1, top + diameter + 1) };
    if region.is_invalid() {
        return Err(Error::Gdi("CreateEllipticRgn"));
    }
    // SAFETY: `window` is a live window handle; on success the system owns `region`.
    if unsafe { SetWindowRgn(HWND(window), Some(region), true) } == 0 {
        // SAFETY: the system did not take `region`, so it is freed here, once.
        let _ = unsafe { DeleteObject(HGDIOBJ(region.0)) };
        return Err(Error::Gdi("SetWindowRgn"));
    }
    Ok(())
}
