//! Carrying files out of a window the way File Explorer does (ADR 0083): Windows leads the drag,
//! with its own picture of the files, and whatever they are let go on receives a copy.

use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};
use std::ptr;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::DROPEFFECT_COPY;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, ILFree, IShellItemArray, SHCreateShellItemArrayFromIDLists, SHDoDragDrop,
    SHOpenFolderAndSelectItems, SHParseDisplayName,
};
use windows::core::HSTRING;
use windows_sys::Win32::Foundation::{HWND as Handle, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GA_ROOT, GetAncestor, GetCursorPos, GetSystemMetrics,
    HWND_MESSAGE, PostMessageW, RegisterClassW, SM_SWAPBUTTON, WM_APP, WNDCLASSW, WindowFromPoint,
};

use crate::wide;

/// Where carried files were let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carried {
    /// The drop target accepted a copy.
    Away,
    Cancelled,
    /// On the window they came from, which then hears of them as dropped files to ignore.
    Home,
}

/// Reads only the list of files copied from Explorer, on an explicit Paste.
pub fn copied_paths() -> Vec<PathBuf> {
    clipboard_win::get_clipboard(clipboard_win::formats::FileList).unwrap_or_default()
}

/// Opens File Explorer with the given file selected. It may wait for the drive the file is on.
pub fn show_in_folder(path: &Path) -> io::Result<()> {
    let _com = crate::thumbnail::Com::start();
    let item = Items::of(&[path])?;
    // SAFETY: the whole item list stays alive through the call. With no array of children,
    // Windows opens the item's parent and selects the item itself.
    #[allow(unsafe_code)]
    unsafe { SHOpenFolderAndSelectItems(item.0[0], None, 0) }?;
    Ok(())
}

/// Lets the user carry `paths` out of `window` (its handle) while the primary mouse button is
/// held, and tells `done` how it ended once they are let go. Copying is the only thing offered,
/// so the files themselves always stay where they are. Call it on the window's own thread.
///
/// Returns at once. Windows leads the carrying from a loop of its own, which must not start in
/// the middle of the app's work, so it starts from a message to a hidden window instead.
pub fn carry_out(
    window: u64,
    paths: Vec<PathBuf>,
    done: impl FnOnce(io::Result<Carried>) + 'static,
) -> io::Result<()> {
    let porter = porter()?;
    let errand: Box<Errand> = Box::new(Errand {
        window,
        paths,
        done: Box::new(done),
    });
    let errand = Box::into_raw(errand);
    // SAFETY: the window is this thread's own and takes the errand back when the message comes.
    #[allow(unsafe_code)]
    if unsafe { PostMessageW(porter, SET_OUT, 0, errand as isize) } == 0 {
        let error = io::Error::last_os_error();
        // SAFETY: the message was refused, so nothing else will take the errand back.
        #[allow(unsafe_code)]
        drop(unsafe { Box::from_raw(errand) });
        return Err(error);
    }
    Ok(())
}

/// Files to carry, handed to the hidden window.
struct Errand {
    window: u64,
    paths: Vec<PathBuf>,
    done: Box<dyn FnOnce(io::Result<Carried>)>,
}

const SET_OUT: u32 = WM_APP + 1;

/// The hidden window that carrying starts from, made on this thread the first time.
fn porter() -> io::Result<Handle> {
    thread_local!(static PORTER: Cell<Handle> = const { Cell::new(ptr::null_mut()) });
    let made = PORTER.get();
    if !made.is_null() {
        return Ok(made);
    }
    let class = wide("Gracil.Carry");
    // SAFETY: a null name asks for the running executable's module, loaded for the whole process.
    #[allow(unsafe_code)]
    let instance = unsafe { GetModuleHandleW(ptr::null()) };
    let description = WNDCLASSW {
        lpfnWndProc: Some(on_message),
        hInstance: instance,
        lpszClassName: class.as_ptr(),
        ..WNDCLASSW::default()
    };
    // SAFETY: the description is complete and its strings outlive both calls. A window made for
    // messages alone is never shown.
    #[allow(unsafe_code)]
    let window = unsafe {
        RegisterClassW(&description);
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
            instance,
            ptr::null(),
        )
    };
    if window.is_null() {
        return Err(io::Error::last_os_error());
    }
    PORTER.set(window);
    Ok(window)
}

#[allow(unsafe_code)]
unsafe extern "system" fn on_message(
    window: Handle,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message != SET_OUT {
        // SAFETY: passes on exactly what Windows gave.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    // SAFETY: only `carry_out` sends this message, with an errand given up for this.
    let errand = unsafe { Box::from_raw(lparam as *mut Errand) };
    (errand.done)(carry_now(errand.window, &errand.paths));
    0
}

fn carry_now(window: u64, paths: &[PathBuf]) -> io::Result<Carried> {
    if paths.is_empty() || !primary_button_held() {
        return Ok(Carried::Cancelled);
    }
    let hwnd = HWND(window as usize as *mut core::ffi::c_void);
    let items = Items::of(paths)?;
    let pointers: Vec<*const ITEMIDLIST> = items.0.iter().map(|item| item.cast_const()).collect();
    // SAFETY: each pointer is a whole item list made just above, alive until `items` drops.
    #[allow(unsafe_code)]
    let array: IShellItemArray = unsafe { SHCreateShellItemArrayFromIDLists(&pointers) }?;
    // SAFETY: BHID_DataObject is the shell's own id for this handler; no bind context is needed.
    #[allow(unsafe_code)]
    let data: IDataObject = unsafe { array.BindToHandler(None, &BHID_DataObject) }?;
    // SAFETY: the window is this thread's, which Windows needs to lead a drag; with no drop
    // source of ours, Windows uses its own and draws the files' picture itself.
    #[allow(unsafe_code)]
    let effect = unsafe { SHDoDragDrop(Some(hwnd), &data, None, DROPEFFECT_COPY) }?;
    Ok(if pointer_over(window) {
        Carried::Home
    } else if effect == DROPEFFECT_COPY {
        Carried::Away
    } else {
        Carried::Cancelled
    })
}

/// Whether the button that starts a drag is down now: the left one, or the right one when they
/// are swapped.
fn primary_button_held() -> bool {
    // SAFETY: both only read the input state.
    #[allow(unsafe_code)]
    let held = unsafe {
        let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        GetAsyncKeyState(i32::from(key))
    };
    held < 0
}

/// Whether the pointer is over `window` or anything inside it.
fn pointer_over(window: u64) -> bool {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: GetCursorPos writes to the point given; the others only read windows by handle.
    #[allow(unsafe_code)]
    unsafe {
        if GetCursorPos(&mut at) == 0 {
            return false;
        }
        let under = WindowFromPoint(at);
        !under.is_null() && GetAncestor(under, GA_ROOT) as usize as u64 == window
    }
}

/// Item lists for files, freed together.
struct Items(Vec<*mut ITEMIDLIST>);

impl Items {
    /// The item lists of the files still there, or why there is none.
    fn of(paths: &[impl AsRef<Path>]) -> io::Result<Self> {
        let mut items = Self(Vec::with_capacity(paths.len()));
        let mut missing = None;
        for path in paths {
            let mut item = std::ptr::null_mut();
            // SAFETY: the name is a valid string and `item` receives a list this owns from now.
            #[allow(unsafe_code)]
            let parsed = unsafe {
                SHParseDisplayName(
                    &HSTRING::from(path.as_ref().as_os_str()),
                    None,
                    &mut item,
                    0,
                    None,
                )
            };
            match parsed {
                Ok(()) => items.0.push(item),
                Err(error) => missing = Some(error),
            }
        }
        match missing {
            Some(error) if items.0.is_empty() => Err(error.into()),
            _ => Ok(items),
        }
    }
}

impl Drop for Items {
    fn drop(&mut self) {
        for &item in &self.0 {
            // SAFETY: each list was made by SHParseDisplayName and is freed once.
            #[allow(unsafe_code)]
            unsafe {
                ILFree(Some(item))
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_gone_doesnt_hold_back_the_others() {
        let _com = crate::thumbnail::Com::start();
        let folder = std::env::temp_dir().join(format!("gracil-carry-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let here = folder.join("here.jpg");
        std::fs::write(&here, b"here").unwrap();
        let gone = folder.join("gone.jpg");
        let some = Items::of(&[&gone, &here, &gone]).map(|items| items.0.len());
        let none = Items::of(&[&gone]).map(|items| items.0.len());
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(some.unwrap(), 1);
        assert!(none.is_err());
    }
}
