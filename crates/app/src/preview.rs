//! The pictures of the files, read in the background.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{AppContext, Context, RenderImage, Task};
use image::metadata::Orientation;
use image::{DynamicImage, Frame, ImageDecoder, ImageReader, ImageResult, RgbaImage};
use sleektwin_core::is_online_only;

use crate::crash::expected;
use crate::thumbnail::thumbnail;
use crate::window::MainWindow;

/// The longest side of the two versions, in pixels: one for the right side of the window, one for the large
/// view. A picture drawn much smaller than it is looks rough, so one is not enough.
const SMALL: u32 = 720;
const LARGE: u32 = 2560;
/// How many stay in memory, so that going back is instant. The photo of a phone takes about 12 MB.
const KEPT: usize = 8;
/// Going fast through the list reads nothing.
const PAUSE: Duration = Duration::from_millis(80);
/// After that, the window says that it is still reading.
const LONG: Duration = Duration::from_millis(600);

pub struct Picture {
    small: Arc<RenderImage>,
    large: Arc<RenderImage>,
    /// Of the file itself. Not known when the picture comes from the system.
    pub size: Option<(u32, u32)>,
}

impl Picture {
    /// The version for a place of this width, in real pixels.
    pub fn fit(&self, width: f32) -> &Arc<RenderImage> {
        let small = self.small.size(0);
        match small.width.max(small.height).0 as f32 >= width {
            true => &self.small,
            false => &self.large,
        }
    }

    /// Nothing for a file that has no picture, or that cannot be read.
    pub fn read(path: &Path, shown: &Path) -> Option<Picture> {
        let metadata = fs::metadata(path).ok()?;
        // Reading a file that is only online would download it.
        if !metadata.is_file() || is_online_only(&metadata) {
            return None;
        }
        // A damaged file must not close the app.
        let own = expected(|| decode(path)).flatten();
        let (picture, size) = match own {
            Some((picture, size)) => (picture, Some(size)),
            None => (thumbnail(shown)?, None),
        };
        let large = shrink(picture.into_rgba8(), LARGE);
        let small = shrink(large.clone(), SMALL);
        Some(Picture {
            small: drawable(small),
            large: drawable(large),
            size,
        })
    }
}

/// The usual formats, turned the right way up, with their real size.
fn decode(path: &Path) -> Option<(DynamicImage, (u32, u32))> {
    // The other photos, such as HEIC or the raw ones, are for the system.
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    let is_usual = matches!(
        &extension.to_ascii_lowercase()[..],
        "" | "jpg" | "jpeg" | "jfif" | "png" | "webp" | "gif" | "bmp" | "tif" | "tiff"
    );
    if !is_usual {
        return None;
    }
    let read = || -> ImageResult<_> {
        // The name may be wrong: the first bytes say what it is.
        let reader = ImageReader::open(path)?.with_guessed_format()?;
        let mut decoder = reader.into_decoder()?;
        let turn = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        Ok((DynamicImage::from_decoder(decoder)?, turn))
    };
    let (picture, turn) = read().ok()?;
    let (width, height) = (picture.width(), picture.height());
    let mut picture = DynamicImage::from(shrink(picture.into_rgba8(), LARGE));
    picture.apply_orientation(turn);
    let is_on_its_side = matches!(
        turn,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    let size = match is_on_its_side {
        true => (height, width),
        false => (width, height),
    };
    Some((picture, size))
}

/// Small pictures stay as they are. In the others, each pixel becomes the average of a square of the
/// original: it is fast, and smooth whatever the size.
fn shrink(picture: RgbaImage, longest: u32) -> RgbaImage {
    let (width, height) = picture.dimensions();
    let by = width.max(height).div_ceil(longest);
    if by <= 1 {
        return picture;
    }
    let (new_width, new_height) = (width.div_ceil(by), height.div_ceil(by));
    let (line, by) = (width as usize * 4, by as usize);
    let mut pixels = Vec::with_capacity((new_width * new_height) as usize * 4);
    let mut sums = vec![[0_u32; 4]; new_width as usize];
    for lines in picture.as_raw().chunks(line * by) {
        sums.fill([0; 4]);
        for line in lines.chunks_exact(line) {
            for (sum, square) in sums.iter_mut().zip(line.chunks(by * 4)) {
                for pixel in square.as_chunks::<4>().0 {
                    for (sum, value) in sum.iter_mut().zip(pixel) {
                        *sum += u32::from(*value);
                    }
                }
            }
        }
        for (i, sum) in sums.iter().enumerate() {
            // The last squares may be cut.
            let across = by.min(width as usize - i * by);
            let count = (across * (lines.len() / line)) as u32;
            pixels.extend(sum.map(|sum| (sum / count) as u8));
        }
    }
    RgbaImage::from_raw(new_width, new_height, pixels).unwrap_or(picture)
}

fn drawable(mut picture: RgbaImage) -> Arc<RenderImage> {
    // The order that the graphics card expects.
    for pixel in picture.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(picture)]))
}

/// What to draw for a file.
pub enum Preview<'a> {
    Ready(&'a Picture),
    Nothing,
    Reading { is_long: bool },
}

#[derive(Default)]
pub struct Previews {
    /// The one used last is at the end.
    ready: Vec<(PathBuf, Option<Picture>)>,
    reading: Option<Reading>,
}

struct Reading {
    path: PathBuf,
    is_long: bool,
    _tasks: [Task<()>; 2],
}

impl Previews {
    pub fn get(&self, path: &Path) -> Preview<'_> {
        match self.ready.iter().find(|(ready, _)| ready == path) {
            Some((_, Some(picture))) => Preview::Ready(picture),
            Some((_, None)) => Preview::Nothing,
            None => Preview::Reading {
                is_long: matches!(&self.reading, Some(r) if r.is_long && r.path == path),
            },
        }
    }

    /// Reads what is missing, one at a time. The first ones matter most. Each comes with the path that the
    /// user sees.
    pub fn want(&mut self, files: Vec<(PathBuf, PathBuf)>, cx: &mut Context<MainWindow>) {
        for (path, _) in files.iter().rev() {
            if let Some(i) = self.ready.iter().position(|(ready, _)| ready == path) {
                self.ready[i..].rotate_left(1);
            }
        }
        let is_missing =
            |(path, _): &(PathBuf, PathBuf)| self.ready.iter().all(|(ready, _)| ready != path);
        let Some((path, shown)) = files.into_iter().find(is_missing) else {
            self.reading = None;
            return;
        };
        if self.reading.as_ref().is_some_and(|r| r.path == path) {
            return;
        }
        let read = cx.spawn({
            let path = path.clone();
            async move |this, cx| {
                cx.background_executor().timer(PAUSE).await;
                let picture = cx.background_spawn({
                    let path = path.clone();
                    async move { expected(|| Picture::read(&path, &shown)).flatten() }
                });
                let picture = picture.await;
                this.update(cx, |this, cx| {
                    this.previews.add(path, picture, cx);
                    cx.notify();
                })
                .ok();
            }
        });
        let wait = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LONG).await;
            this.update(cx, |this, cx| {
                if let Some(reading) = &mut this.previews.reading {
                    reading.is_long = true;
                    cx.notify();
                }
            })
            .ok();
        });
        self.reading = Some(Reading {
            path,
            is_long: false,
            _tasks: [read, wait],
        });
    }

    fn add(&mut self, path: PathBuf, picture: Option<Picture>, cx: &mut Context<MainWindow>) {
        self.reading = None;
        self.ready.push((path, picture));
        if self.ready.len() > KEPT {
            forget(self.ready.remove(0).1, cx);
        }
    }

    /// The files may have changed.
    pub fn clear(&mut self, cx: &mut Context<MainWindow>) {
        self.reading = None;
        for (_, picture) in self.ready.drain(..) {
            forget(picture, cx);
        }
    }
}

/// The graphics card has its own copy.
fn forget(picture: Option<Picture>, cx: &mut Context<MainWindow>) {
    for image in picture.into_iter().flat_map(|p| [p.small, p.large]) {
        cx.drop_image(image, None);
    }
}

#[cfg(test)]
mod tests {
    use image::{ImageFormat, Rgb, RgbImage, Rgba};
    use tempfile::TempDir;

    use super::*;

    fn read(folder: &TempDir, name: &str) -> Option<Picture> {
        let path = folder.path().join(name);
        Picture::read(&path, &path)
    }

    /// Red on the left, blue on the right.
    fn two_colors(width: u32, height: u32) -> RgbImage {
        RgbImage::from_fn(width, height, |x, _| match x < width / 2 {
            true => Rgb([255, 0, 0]),
            false => Rgb([0, 0, 255]),
        })
    }

    /// In the order of the graphics card: blue, green, red.
    fn pixel(picture: &RenderImage, x: i32, y: i32) -> [u8; 3] {
        let start = (y * picture.size(0).width.0 + x) as usize * 4;
        let pixels = picture.as_bytes(0).unwrap();
        [pixels[start], pixels[start + 1], pixels[start + 2]]
    }

    fn sides(picture: &RenderImage) -> (i32, i32) {
        (picture.size(0).width.0, picture.size(0).height.0)
    }

    #[test]
    fn a_picture_has_two_sizes() {
        let folder = tempfile::tempdir().unwrap();
        two_colors(3000, 1501)
            .save(folder.path().join("a.png"))
            .unwrap();
        let picture = read(&folder, "a.png").unwrap();
        assert_eq!(picture.size, Some((3000, 1501)));
        assert_eq!(sides(&picture.large), (1500, 751));
        assert_eq!(sides(&picture.small), (500, 251));
        for picture in [&picture.small, &picture.large] {
            let (width, height) = sides(picture);
            assert_eq!(pixel(picture, 0, 0), [0, 0, 255]);
            assert_eq!(pixel(picture, width - 1, height - 1), [255, 0, 0]);
        }
        assert_eq!(sides(picture.fit(290.)).0, 500);
        assert_eq!(sides(picture.fit(501.)).0, 1500);

        two_colors(30, 20)
            .save(folder.path().join("b.bmp"))
            .unwrap();
        let picture = read(&folder, "b.bmp").unwrap();
        assert_eq!(
            (sides(&picture.small), sides(&picture.large)),
            ((30, 20), (30, 20))
        );
    }

    #[test]
    fn a_smaller_picture_is_an_average() {
        let gray = |n: u8| Rgba([n, n, n, 255]);
        let picture = RgbaImage::from_fn(5, 3, |x, y| gray((x * 10 + y * 40) as u8));
        let small = shrink(picture.clone(), 3);
        assert_eq!(small.dimensions(), (3, 2));
        let values: Vec<u8> = small.pixels().map(|pixel| pixel.0[0]).collect();
        // The squares of the right and of the bottom are cut.
        assert_eq!(values, [25, 45, 60, 85, 105, 120]);
        assert_eq!(shrink(picture.clone(), 5), picture);
        // Very wide.
        let line = RgbaImage::from_pixel(9000, 2, gray(7));
        assert_eq!(shrink(line, 720), RgbaImage::from_pixel(693, 1, gray(7)));
    }

    /// As phones do: the pixels stay on their side, and the file says how to turn them.
    #[test]
    fn a_photo_is_turned_the_right_way_up() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.jpg");
        let mut jpeg = Vec::new();
        let photo = DynamicImage::from(two_colors(64, 32));
        photo
            .write_to(&mut std::io::Cursor::new(&mut jpeg), ImageFormat::Jpeg)
            .unwrap();
        // A quarter turn to the right, so that the left side goes to the top.
        let turn = b"\xFF\xE1\0\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        jpeg.splice(2..2, turn.iter().copied());
        fs::write(&path, jpeg).unwrap();
        let picture = read(&folder, "a.jpg").unwrap();
        assert_eq!(picture.size, Some((32, 64)));
        assert_eq!(sides(&picture.large), (32, 64));
        let [top, bottom] = [2, 61].map(|y| pixel(&picture.large, 16, y));
        assert!(top[2] > 200 && bottom[0] > 200, "{top:?} {bottom:?}");
    }

    #[test]
    fn the_content_counts_more_than_the_name() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["a.jpg", "no extension"] {
            let file = folder.path().join(name);
            two_colors(8, 8)
                .save_with_format(file, ImageFormat::Png)
                .unwrap();
            assert!(read(&folder, name).is_some(), "{name}");
        }
        let photo = fs::read(folder.path().join("a.jpg")).unwrap();
        let cut = folder.path().join("cut.png");
        fs::write(&cut, &photo[..photo.len() / 2]).unwrap();
        // Windows still gives a picture of it.
        assert!(decode(&cut).is_none());
        fs::write(folder.path().join("text.jpg"), "not a photo").unwrap();
        fs::write(folder.path().join("empty.jpg"), "").unwrap();
        for name in ["text.jpg", "empty.jpg", "gone.jpg", "."] {
            assert!(read(&folder, name).is_none(), "{name}");
        }
    }
}
