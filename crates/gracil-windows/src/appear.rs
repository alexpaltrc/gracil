//! Making a new window appear already painted, never white (spec §2.3's calm, §51).
//!
//! A window shows the moment Windows is told to show it, before its first picture is ready, and
//! until then Windows fills it with white: Iced's windows have no background of their own. Hiding
//! it some other way doesn't help, because Windows throws away what a hidden window draws. So a
//! new window is shown far outside every screen, where it draws its first pictures for real, and
//! is moved into view once they are there.

use std::io;

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsIconic, IsZoomed, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
};

/// Moves `window`, given as Iced's `window::raw_id` gives it, far outside every screen, keeping
/// its size.
pub fn park(window: u64) -> io::Result<()> {
    move_to(window, PARKED, PARKED)
}

/// Reads a normal main window's position in physical screen pixels.
pub fn main_position(window: u64) -> io::Result<Option<(i32, i32)>> {
    let hwnd = window as HWND;
    // SAFETY: both functions only read window state by handle.
    #[allow(unsafe_code)]
    if unsafe { IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 } {
        return Ok(None);
    }
    let bounds = window_rect(hwnd)?;
    let point = (bounds.left, bounds.top);
    Ok((point != (PARKED, PARKED)).then_some(point))
}

fn window_rect(hwnd: HWND) -> io::Result<RECT> {
    let mut rect = RECT::default();
    // SAFETY: GetWindowRect writes into `rect`, which outlives the call; an invalid handle makes
    // it fail, which is reported.
    #[allow(unsafe_code)]
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(rect)
}

/// Waits until Windows has put on screen every frame windows have handed it so far: then a new
/// window's first frame is there, and it can come into view without a white flash. Returns at
/// once with an error where Windows can't be waited for that way.
pub fn wait_for_screen() -> io::Result<()> {
    // SAFETY: takes no arguments; it only waits for the desktop's next composition.
    #[allow(unsafe_code)]
    let result = unsafe { DwmFlush() };
    if result < 0 {
        Err(io::Error::from_raw_os_error(result))
    } else {
        Ok(())
    }
}

/// Restores the main window onto the nearest available desktop work area.
pub fn place_main(window: u64, saved: Option<(i32, i32)>) -> io::Result<()> {
    let (x, y) = saved.unwrap_or_default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: Windows fills the correctly sized structure for the monitor it returns.
    #[allow(unsafe_code)]
    if unsafe {
        GetMonitorInfoW(
            MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
            &mut info,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let bounds = window_rect(window as HWND)?;
    let work = info.rcWork;
    let (x, y) = position_in(
        saved,
        (work.left, work.top, work.right, work.bottom),
        (bounds.right - bounds.left, bounds.bottom - bounds.top),
    );
    move_to(window, x, y)
}

fn position_in(
    saved: Option<(i32, i32)>,
    (left, top, right, bottom): (i32, i32, i32, i32),
    (width, height): (i32, i32),
) -> (i32, i32) {
    let max_x = (right - width).max(left);
    let max_y = (bottom - height).max(top);
    let (x, y) = saved.unwrap_or((left + (max_x - left) / 2, top + (max_y - top) / 2));
    (x.clamp(left, max_x), y.clamp(top, max_y))
}

/// Far enough from any screen arrangement, but not the -32000 Windows uses for minimized windows.
const PARKED: i32 = -20000;

fn move_to(window: u64, x: i32, y: i32) -> io::Result<()> {
    let hwnd = window as usize as *mut core::ffi::c_void;
    // SAFETY: SetWindowPos only moves the window; an invalid handle makes it fail, reported.
    #[allow(unsafe_code)]
    let moved = unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    if moved == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::position_in;

    #[test]
    fn restores_onscreen_positions_and_clamps_disconnected_monitors() {
        let screen = (0, 0, 1920, 1040);
        let window = (440, 480);
        assert_eq!(position_in(None, screen, window), (740, 280));
        assert_eq!(position_in(Some((200, 350)), screen, window), (200, 350));
        assert_eq!(position_in(Some((-1300, 900)), screen, window), (0, 560));
        assert_eq!(
            position_in(Some((-1300, 400)), (-1920, 0, 0, 1040), window),
            (-1300, 400),
        );
    }
}
