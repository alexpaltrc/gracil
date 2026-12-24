//! The picture File Explorer shows for a file: a photo's own image or a moment of a video.

use std::io;
use std::path::Path;

use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW, HBITMAP,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_INCACHEONLY, SIIGBF_THUMBNAILONLY,
};
use windows::core::HSTRING;

/// A picture in memory: rows from the top, each pixel as blue, green, red and alpha, with the
/// colors not multiplied by the alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// The picture of the file at `path`, as large as fits in a square of `side` pixels. With
/// `cached`, only one Windows already has, so a file kept only online is never downloaded for
/// it. Slow at times: call it away from the window.
pub fn thumbnail(path: &Path, side: u32, cached: bool) -> io::Result<Picture> {
    let _com = Com::start();
    let side = i32::try_from(side).map_err(io::Error::other)?;
    let flags = if cached {
        SIIGBF_THUMBNAILONLY | SIIGBF_INCACHEONLY
    } else {
        SIIGBF_THUMBNAILONLY
    };
    // SAFETY: the name is a valid string alive through the call, and Windows makes the object.
    #[allow(unsafe_code)]
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None) }?;
    // SAFETY: the factory is alive; the bitmap it returns is owned here from now on.
    #[allow(unsafe_code)]
    let bitmap = Bitmap(unsafe { factory.GetImage(SIZE { cx: side, cy: side }, flags) }?);
    bitmap.read()
}

/// Keeps COM started on this thread while it is used.
pub(crate) struct Com(bool);

impl Com {
    pub(crate) fn start() -> Self {
        // SAFETY: takes no pointers; a success is matched by the call in `drop`. A thread that
        // already uses COM another way keeps its own, which serves as well.
        #[allow(unsafe_code)]
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: matches the successful start on this same thread.
            #[allow(unsafe_code)]
            unsafe {
                CoUninitialize();
            }
        }
    }
}

struct Bitmap(HBITMAP);

impl Bitmap {
    fn read(&self) -> io::Result<Picture> {
        let mut shape = BITMAP::default();
        let size = size_of::<BITMAP>() as i32;
        // SAFETY: Windows writes at most `size` bytes to `shape`, which is exactly that large.
        #[allow(unsafe_code)]
        let read = unsafe { GetObjectW(self.0.into(), size, Some((&raw mut shape).cast())) };
        let (width, height) = (shape.bmWidth, shape.bmHeight.abs());
        if read == 0 || width <= 0 || height <= 0 {
            return Err(io::Error::other("the picture has no size"));
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Negative: rows from the top.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..BITMAPINFOHEADER::default()
            },
            ..BITMAPINFO::default()
        };
        let (width, height) = (width.unsigned_abs(), height.unsigned_abs());
        let mut bgra = vec![0; width as usize * height as usize * 4];
        // SAFETY: the buffer holds every row at 32 bits a pixel, as `info` asks, and the device
        // context is made and freed around the call.
        #[allow(unsafe_code)]
        let rows = unsafe {
            let screen = CreateCompatibleDC(None);
            let rows = GetDIBits(
                screen,
                self.0,
                0,
                height,
                Some(bgra.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            let _ = DeleteDC(screen);
            rows
        };
        if rows == 0 {
            return Err(io::Error::other("the picture couldn't be read"));
        }
        separate_alpha(&mut bgra);
        Ok(Picture {
            width,
            height,
            bgra,
        })
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: the bitmap is owned here and freed once.
        #[allow(unsafe_code)]
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

/// Windows multiplies colors by the alpha, and leaves the alpha empty for pictures without one.
fn separate_alpha(bgra: &mut [u8]) {
    let opaque = bgra.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0);
    for pixel in bgra.as_chunks_mut::<4>().0 {
        match pixel[3] {
            _ if opaque => pixel[3] = 255,
            0 | 255 => {}
            alpha => {
                for color in &mut pixel[..3] {
                    *color = (u32::from(*color) * 255 / u32::from(alpha)).min(255) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::fs;

    use gracil_core::testing::fresh_dir;

    use super::*;

    /// A bitmap file two pixels wide and one tall: red, then blue.
    const RED_THEN_BLUE: [u8; 62] = {
        let mut file = [0; 62];
        (file[0], file[1]) = (b'B', b'M');
        (file[2], file[10], file[14]) = (62, 54, 40);
        (file[18], file[22], file[26], file[28]) = (2, 1, 1, 24);
        (file[56], file[57]) = (255, 255);
        file
    };

    #[test]
    fn a_photo_shows_its_own_picture() {
        let dir = fresh_dir("thumbnail");
        let photo = dir.join("Cumpleaños 🎂.bmp");
        fs::write(&photo, RED_THEN_BLUE).unwrap();
        let picture = thumbnail(&photo, 64, false);
        fs::remove_dir_all(&dir).unwrap();

        let picture = picture.unwrap();
        assert!(
            picture.width > picture.height,
            "{}x{}",
            picture.width,
            picture.height
        );
        assert_eq!(
            picture.bgra.len() as u32,
            picture.width * picture.height * 4
        );
        assert_eq!(picture.bgra[3], 255);
        assert!(picture.bgra[2] > picture.bgra[0], "it starts red");
    }

    #[test]
    fn a_missing_file_has_none() {
        let dir = fresh_dir("no-thumbnail");
        let result = thumbnail(&dir.join("gone.jpg"), 64, false);
        fs::remove_dir_all(&dir).unwrap();
        assert!(result.is_err());
    }

    #[test]
    fn see_through_colors_are_restored() {
        let mut pixels = [50, 0, 100, 128, 0, 0, 0, 0];
        separate_alpha(&mut pixels);
        assert_eq!(pixels, [99, 0, 199, 128, 0, 0, 0, 0]);
        let mut opaque = [1, 2, 3, 0];
        separate_alpha(&mut opaque);
        assert_eq!(opaque, [1, 2, 3, 255]);
    }
}
