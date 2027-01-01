//! How far along the work is, on the window's own button in the taskbar (ADR 0103).
//!
//! Windows forgets what a button showed when it makes the button again: as the window first shows,
//! and when File Explorer restarts. It tells the window each time, so a small listener on the
//! window remembers what to show and says it again.

use std::io;
use std::sync::LazyLock;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::{
    ITaskbarList3, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED, TaskbarList,
};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{RegisterWindowMessageW, WM_NCDESTROY};

use crate::integration::Com;
use crate::wide;

/// Names the listener among any others on the same window.
const LISTENER: usize = 1;
/// Marks a paused share in what the listener keeps.
const PAUSED: usize = 1 << 8;

/// The message Windows sends a window once its button is in the taskbar.
static BUTTON_CREATED: LazyLock<u32> = LazyLock::new(|| {
    let name = wide("TaskbarButtonCreated");
    // SAFETY: the name is a NUL-terminated UTF-16 buffer that outlives the call.
    #[allow(unsafe_code)]
    unsafe {
        RegisterWindowMessageW(name.as_ptr())
    }
});

/// What the button shows. Shares are whole percentages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TaskbarProgress {
    /// The button alone.
    #[default]
    None,
    /// The share done, in the color Windows gives it.
    Working(u8),
    /// The share done when it was paused, in yellow.
    Paused(u8),
}

impl TaskbarProgress {
    /// As the one number Windows keeps for the listener.
    fn kept(self) -> usize {
        match self {
            Self::None => 0,
            Self::Working(share) => usize::from(share) + 1,
            Self::Paused(share) => (usize::from(share) + 1) | PAUSED,
        }
    }

    fn from_kept(kept: usize) -> Self {
        match (kept & 0xFF).checked_sub(1) {
            None => Self::None,
            Some(share) if kept & PAUSED == 0 => Self::Working(share as u8),
            Some(share) => Self::Paused(share as u8),
        }
    }
}

/// Shows `progress` on the button `window` has in the taskbar, now and whenever Windows makes the
/// button again. Call it on the window's own thread.
pub fn show_on_taskbar(window: u64, progress: TaskbarProgress) -> io::Result<()> {
    let hwnd = window as usize as *mut core::ffi::c_void;
    // SAFETY: the listener is a plain function that lives as long as the program, and it takes
    // itself off as the window goes. Asked again, Windows only changes the number it keeps. An
    // invalid window, or one of another thread, makes the call fail, which is reported.
    #[allow(unsafe_code)]
    let listening = unsafe { SetWindowSubclass(hwnd, Some(listen), LISTENER, progress.kept()) };
    if listening == 0 {
        return Err(io::Error::other("the window can't be listened to"));
    }
    apply(HWND(hwnd), progress)
}

/// Tells the taskbar. Without a button yet, Windows ignores it.
fn apply(window: HWND, progress: TaskbarProgress) -> io::Result<()> {
    #[cfg(test)]
    tests::TOLD.with_borrow_mut(|told| told.push(progress));
    let (state, share) = match progress {
        TaskbarProgress::None => (TBPF_NOPROGRESS, None),
        TaskbarProgress::Working(share) => (TBPF_NORMAL, Some(share)),
        TaskbarProgress::Paused(share) => (TBPF_PAUSED, Some(share)),
    };
    let _com = Com::start();
    // SAFETY: COM is started on this thread for as long as `_com` lives, and the taskbar's object
    // is made, used and let go here. The calls only name the window.
    #[allow(unsafe_code)]
    unsafe {
        let taskbar: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        taskbar.HrInit()?;
        taskbar.SetProgressState(window, state)?;
        if let Some(share) = share {
            taskbar.SetProgressValue(window, share.into(), 100)?;
        }
    }
    Ok(())
}

/// Hears the window's messages before the window does, and passes every one on.
// SAFETY: Windows calls it with a live window of this thread and that message's own arguments.
#[allow(unsafe_code)]
unsafe extern "system" fn listen(
    window: windows_sys::Win32::Foundation::HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    listener: usize,
    kept: usize,
) -> LRESULT {
    if message == *BUTTON_CREATED && message != 0 {
        // A button without its progress is no reason to trouble anyone; the next step tries again.
        let _ = apply(HWND(window), TaskbarProgress::from_kept(kept));
    } else if message == WM_NCDESTROY {
        // SAFETY: takes off this same listener from a window that is still there.
        unsafe { RemoveWindowSubclass(window, Some(listen), listener) };
    }
    // SAFETY: the message goes on to the window with its own arguments.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::cell::RefCell;
    use std::ptr;

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_MESSAGE, SendMessageW,
    };

    use super::*;

    thread_local! {
        /// Everything this thread told the taskbar.
        pub(super) static TOLD: RefCell<Vec<TaskbarProgress>> = const { RefCell::new(Vec::new()) };
    }

    #[test]
    fn every_progress_is_kept_whole() {
        let shares = || 0..=100;
        let all = shares()
            .map(TaskbarProgress::Working)
            .chain(shares().map(TaskbarProgress::Paused))
            .chain([TaskbarProgress::None]);
        for progress in all {
            assert_eq!(TaskbarProgress::from_kept(progress.kept()), progress);
        }
    }

    #[test]
    fn a_window_remembers_its_last_progress() {
        let class = wide("STATIC");
        // SAFETY: a window of a class of Windows' own, never shown, destroyed below.
        #[allow(unsafe_code)]
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        assert!(!window.is_null());
        let name = window as u64;

        show_on_taskbar(name, TaskbarProgress::Working(42)).unwrap();
        assert_eq!(TOLD.take(), [TaskbarProgress::Working(42)]);
        show_on_taskbar(name, TaskbarProgress::Paused(43)).unwrap();
        assert_eq!(TOLD.take(), [TaskbarProgress::Paused(43)]);
        // SAFETY: the window is this thread's own.
        #[allow(unsafe_code)]
        unsafe {
            SendMessageW(window, *BUTTON_CREATED, 0, 0);
        }
        assert_eq!(TOLD.take(), [TaskbarProgress::Paused(43)]);

        // SAFETY: made above, on this thread.
        #[allow(unsafe_code)]
        unsafe {
            DestroyWindow(window);
        }
        assert!(show_on_taskbar(name, TaskbarProgress::None).is_err());
    }
}
