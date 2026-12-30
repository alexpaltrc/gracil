//! Whose something is: the account that owns an open file or pipe.

use std::fs::File;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{
    EqualSid, GetKernelObjectSecurity, GetSecurityDescriptorOwner, GetTokenInformation,
    IsWellKnownSid, OWNER_SECURITY_INFORMATION, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser,
    WinBuiltinAdministratorsSid, WinLocalSystemSid,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// Whether `file` belongs to the person running this process, or to Windows or an administrator,
/// which is what someone's own programs create when run as administrator.
pub(crate) fn is_trusted(file: &File) -> io::Result<bool> {
    let handle: HANDLE = file.as_raw_handle();
    let descriptor = sized(|buffer, size, needed| {
        // SAFETY: the handle is open while `file` is borrowed, `buffer` holds `size` bytes (none
        // the first time), and `needed` is a valid place for the size.
        #[allow(unsafe_code)]
        unsafe {
            GetKernelObjectSecurity(handle, OWNER_SECURITY_INFORMATION, buffer, size, needed)
        }
    })?;
    let mut owner: PSID = ptr::null_mut();
    let mut defaulted = 0;
    // SAFETY: Windows just filled `descriptor`, which is aligned and outlives `owner`; both places
    // for the answer are valid.
    #[allow(unsafe_code)]
    let found = unsafe {
        GetSecurityDescriptorOwner(
            descriptor.as_ptr().cast_mut().cast(),
            &mut owner,
            &mut defaulted,
        )
    };
    if found == 0 {
        return Err(io::Error::last_os_error());
    }
    if owner.is_null() {
        return Ok(false);
    }
    let user = current_user()?;
    // SAFETY: `owner` points into `descriptor`, and the user's into `user`, which Windows filled
    // with a TOKEN_USER; both buffers are alive and aligned.
    #[allow(unsafe_code)]
    Ok(unsafe {
        let user = &*user.as_ptr().cast::<TOKEN_USER>();
        EqualSid(owner, user.User.Sid) != 0
            || IsWellKnownSid(owner, WinBuiltinAdministratorsSid) != 0
            || IsWellKnownSid(owner, WinLocalSystemSid) != 0
    })
}

/// The account running this process: a `TOKEN_USER` and what it points to.
fn current_user() -> io::Result<Vec<u64>> {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: the process's own pseudo-handle, and a valid place for the token.
    #[allow(unsafe_code)]
    let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if opened == 0 {
        return Err(io::Error::last_os_error());
    }
    let user = sized(|buffer, size, needed| {
        // SAFETY: the token is open, `buffer` holds `size` bytes (none the first time), and
        // `needed` is a valid place for the size.
        #[allow(unsafe_code)]
        unsafe {
            GetTokenInformation(token, TokenUser, buffer, size, needed)
        }
    });
    // SAFETY: the token was opened above and is closed once, here.
    #[allow(unsafe_code)]
    unsafe {
        CloseHandle(token)
    };
    user
}

/// What `call` writes, in a buffer of the size it asks for, aligned for what Windows puts in it.
fn sized(call: impl Fn(*mut core::ffi::c_void, u32, *mut u32) -> i32) -> io::Result<Vec<u64>> {
    let mut needed = 0;
    call(ptr::null_mut(), 0, &mut needed);
    if needed == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
    if call(buffer.as_mut_ptr().cast(), needed, &mut needed) == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn only_ones_own_are_trusted() {
        let path = std::env::temp_dir().join(format!("gracil-owner-{}", std::process::id()));
        let own = File::create(&path).unwrap();
        assert!(is_trusted(&own).unwrap());
        drop(own);
        std::fs::remove_file(&path).unwrap();

        // Windows' own files belong to its installer, an account that is nobody here.
        let windows = std::env::var_os("SystemRoot").unwrap();
        let other = File::open(std::path::Path::new(&windows).join("explorer.exe")).unwrap();
        assert!(!is_trusted(&other).unwrap());
    }
}
