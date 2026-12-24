//! The pictures of the files: the ones File Explorer shows, asked for away from the window and
//! only for what is on screen.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, BorrowAppContext, Global, ImageFrame, RenderImage};
use gracil_core::queue::{Job, JobId};

/// How large pictures are asked for, in pixels of the screen: the ones on a row, and the ones on
/// the stage.
const SIDES: [u32; 2] = [96, 512];
/// How many of each are kept. The oldest go first.
const KEPT: [usize; 2] = [240, 16];
/// How many are asked for at a time, so a long list never keeps the drive busy.
const AT_ONCE: usize = 3;

/// A file's picture at several sizes, each half the last, so that it is never shrunk much while
/// it is drawn, which would make it shimmer.
#[derive(Clone)]
pub struct Picture {
    levels: Vec<(u32, Arc<RenderImage>)>,
    /// Its width for each unit of height.
    pub shape: f32,
    /// Some of it is transparent.
    pub clear: bool,
}

impl Picture {
    pub fn new(picture: gracil_windows::Picture) -> Option<Self> {
        let shape = picture.width as f32 / picture.height.max(1) as f32;
        let clear = picture
            .bgra
            .iter()
            .skip(3)
            .step_by(4)
            .any(|&alpha| alpha < 255);
        let mut levels = Vec::new();
        let mut next = Some(picture);
        while let Some(level) = next {
            next = (level.width.min(level.height) >= 48).then(|| halved(&level));
            let frame =
                ImageFrame::from_bgra(level.width, level.height, level.bgra, Duration::ZERO)
                    .ok()?;
            levels.push((level.width, Arc::new(RenderImage::from_frames([frame]))));
        }
        Some(Self {
            levels,
            shape,
            clear,
        })
    }

    /// The smallest one at least `width` pixels of the screen wide.
    pub fn at(&self, width: f32) -> Option<Arc<RenderImage>> {
        self.levels
            .iter()
            .rev()
            .find(|(level, _)| *level as f32 >= width)
            .or(self.levels.first())
            .map(|(_, image)| Arc::clone(image))
    }
}

/// `picture` at half its size, each pixel the average of the four it stands for.
fn halved(picture: &gracil_windows::Picture) -> gracil_windows::Picture {
    let (width, height) = ((picture.width / 2).max(1), (picture.height / 2).max(1));
    let at = |x: u32, y: u32| {
        let start = (y.min(picture.height - 1) * picture.width + x.min(picture.width - 1)) * 4;
        &picture.bgra[start as usize..start as usize + 4]
    };
    let mut bgra = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let four = [
                at(2 * x, 2 * y),
                at(2 * x + 1, 2 * y),
                at(2 * x, 2 * y + 1),
                at(2 * x + 1, 2 * y + 1),
            ];
            let alpha: u32 = four.iter().map(|pixel| u32::from(pixel[3])).sum();
            for channel in 0..3 {
                // A pixel counts for as much as it shows.
                let sum: u32 = four
                    .iter()
                    .map(|pixel| u32::from(pixel[channel]) * u32::from(pixel[3]))
                    .sum();
                bgra.push((sum / alpha.max(1)) as u8);
            }
            bgra.push((alpha / 4) as u8);
        }
    }
    gracil_windows::Picture {
        width,
        height,
        bgra,
    }
}

/// Which picture: of which file, and whether it is for the stage.
type Key = (JobId, bool);

#[derive(Default)]
pub struct Pictures {
    /// What came of asking: a picture, or none. With when each was last wanted.
    had: HashMap<Key, (Option<Picture>, u64)>,
    wanted: Vec<(Key, PathBuf)>,
    asking: Vec<Key>,
    turn: u64,
}

impl Global for Pictures {}

impl Pictures {
    #[cfg(test)]
    pub fn put(id: JobId, picture: gracil_windows::Picture, cx: &mut App) {
        let picture = Picture::new(picture);
        cx.default_global::<Self>()
            .had
            .extend([false, true].map(|large| ((id, large), (picture.clone(), 0))));
    }

    fn next(&mut self) -> Option<(Key, PathBuf)> {
        if self.asking.len() >= AT_ONCE {
            return None;
        }
        // The last asked for is the one looked at now.
        let next = self.wanted.pop()?;
        self.asking.push(next.0);
        Some(next)
    }

    fn keep(&mut self, key: Key, picture: Option<Picture>) -> Vec<Picture> {
        self.asking.retain(|asking| *asking != key);
        self.had.insert(key, (picture, self.turn));
        let kept = KEPT[usize::from(key.1)];
        let mut same: Vec<(u64, Key)> = self
            .had
            .iter()
            .filter(|(other, _)| other.1 == key.1)
            .map(|(other, (_, turn))| (*turn, *other))
            .collect();
        if same.len() <= kept {
            return Vec::new();
        }
        same.sort_unstable_by_key(|(turn, _)| *turn);
        same.iter()
            .take(same.len() - kept)
            .filter_map(|(_, old)| self.had.remove(old)?.0)
            .collect()
    }
}

/// The picture of `job`, if it is there already; otherwise it is asked for, and the windows are
/// drawn again once it comes. `large` is for the stage.
pub fn picture(job: &Job, large: bool, cx: &mut App) -> Option<Picture> {
    let key = (job.id, large);
    let asked = cx.is_test();
    let pictures = cx.default_global::<Pictures>();
    pictures.turn += 1;
    let turn = pictures.turn;
    if let Some((picture, last)) = pictures.had.get_mut(&key) {
        *last = turn;
        return picture.clone();
    }
    // Meanwhile, the one for the row will do.
    let other = pictures
        .had
        .get(&(job.id, !large))
        .and_then(|(picture, _)| picture.clone());
    if !asked && !pictures.asking.contains(&key) {
        pictures.wanted.retain(|(wanted, _)| *wanted != key);
        pictures.wanted.push((key, job.path.clone()));
        // Rows gone by before their turn came are forgotten.
        let excess = pictures.wanted.len().saturating_sub(48);
        pictures.wanted.drain(..excess);
        ask(cx);
    }
    other
}

fn ask(cx: &mut App) {
    while let Some((key, path)) = cx.default_global::<Pictures>().next() {
        let asked = cx.background_executor().spawn_blocking(move || {
            // One kept only online is never downloaded for its picture.
            let cached = crate::work::is_online_only(&path);
            gracil_windows::thumbnail(&path, SIDES[usize::from(key.1)], cached)
                .ok()
                .and_then(Picture::new)
        });
        cx.spawn(async move |cx| {
            let picture = asked.await;
            cx.update(|cx| {
                let gone = cx.update_default_global(|pictures: &mut Pictures, _| {
                    pictures.keep(key, picture)
                });
                for (_, image) in gone.into_iter().flat_map(|picture| picture.levels) {
                    cx.drop_image(image, None);
                }
                ask(cx);
                cx.refresh_windows();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halving_weighs_each_pixel_by_what_it_shows() {
        let picture = gracil_windows::Picture {
            width: 2,
            height: 2,
            bgra: vec![200, 0, 0, 255, 0, 0, 200, 0, 0, 0, 200, 0, 200, 0, 0, 255],
        };
        let half = halved(&picture);
        assert_eq!((half.width, half.height), (1, 1));
        assert_eq!(half.bgra, [200, 0, 0, 127]);
    }

    #[test]
    fn each_size_is_drawn_from_the_closest_larger_one() {
        let picture = Picture::new(gracil_windows::Picture {
            width: 256,
            height: 128,
            bgra: vec![255; 256 * 128 * 4],
        })
        .unwrap_or_else(|| unreachable!());
        assert_eq!(picture.shape, 2.0);
        let widths: Vec<u32> = picture.levels.iter().map(|(width, _)| *width).collect();
        assert_eq!(widths, [256, 128, 64]);
        let size = |width| picture.at(width).map(|image| image.size(0).width.0);
        assert_eq!(size(100.0), Some(128));
        assert_eq!(size(400.0), Some(256));
    }
}
