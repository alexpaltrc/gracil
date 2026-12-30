//! Where the main window was left, putting it back there, and showing a window without taking the
//! focus.

use std::io;

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsIconic, IsZoomed, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    SetWindowPos, ShowWindow,
};

/// Reads a normal main window's position in physical screen pixels.
pub fn main_position(window: u64) -> io::Result<Option<(i32, i32)>> {
    let hwnd = window as HWND;
    // SAFETY: both functions only read window state by handle.
    #[allow(unsafe_code)]
    if unsafe { IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 } {
        return Ok(None);
    }
    let bounds = window_rect(hwnd)?;
    Ok(Some((bounds.left, bounds.top)))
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

/// Shows `window` above the others without taking the focus from the one in use.
pub fn show_quietly(window: u64) {
    // SAFETY: ShowWindow only shows the window; an invalid handle makes it do nothing.
    #[allow(unsafe_code)]
    unsafe {
        ShowWindow(window as HWND, SW_SHOWNOACTIVATE)
    };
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
    let work = info.rcWork;
    let work = (work.left, work.top, work.right, work.bottom);
    let size = window_size(window as HWND)?;
    let (x, y) = position_in(saved, work, size);
    move_to(window, x, y)?;
    // On a screen of another scale the window took another size on arriving there: its place is
    // worked out again, or it could end past the edge or off center.
    let arrived = window_size(window as HWND)?;
    if arrived != size {
        let (x, y) = position_in(saved, work, arrived);
        move_to(window, x, y)?;
    }
    Ok(())
}

fn window_size(hwnd: HWND) -> io::Result<(i32, i32)> {
    let bounds = window_rect(hwnd)?;
    Ok((bounds.right - bounds.left, bounds.bottom - bounds.top))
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
