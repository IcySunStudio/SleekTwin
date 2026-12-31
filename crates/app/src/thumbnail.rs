//! The small picture that the system already makes of a file, for what the app cannot read itself, such as
//! a video. It is the one of the file explorer.

use std::path::Path;

use image::DynamicImage;

/// Nothing when the system has none. The path must be the one the user sees, not the one with `\\?\`.
#[cfg(windows)]
pub fn thumbnail(path: &Path) -> Option<DynamicImage> {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::core::HSTRING;

    let path = HSTRING::from(path);
    // Windows wants each thread that asks for a picture to be prepared for it. With a thread of its own,
    // the others are not affected.
    let ask = move || {
        #[allow(unsafe_code)] // Each start has its end, after everything made in between is gone.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
            let picture = shell::ask(&path);
            CoUninitialize();
            picture
        }
    };
    let asked = std::thread::spawn(|| crate::crash::expected(ask));
    asked.join().ok()??
}

#[cfg(windows)]
mod shell {
    use image::{DynamicImage, RgbaImage};
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
        GetDIBits, GetObjectW, HBITMAP, ReleaseDC,
    };
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
        SIIGBF_THUMBNAILONLY,
    };
    use windows::core::HSTRING;

    const SIDE: i32 = 1024;

    #[allow(unsafe_code)] // Only Windows can give this picture. The caller prepared the thread.
    pub unsafe fn ask(path: &HSTRING) -> Option<DynamicImage> {
        let size = SIZE { cx: SIDE, cy: SIDE };
        // Not its icon: it would say nothing about the content.
        let flags = SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK;
        unsafe {
            let item: IShellItemImageFactory = SHCreateItemFromParsingName(path, None).ok()?;
            let bitmap = item.GetImage(size, flags).ok()?;
            let picture = pixels(bitmap);
            let _ = DeleteObject(bitmap.into());
            picture
        }
    }

    #[allow(unsafe_code)] // The buffer has the size of the lines that are asked for.
    unsafe fn pixels(bitmap: HBITMAP) -> Option<DynamicImage> {
        let mut about = BITMAP::default();
        let length = size_of::<BITMAP>() as i32;
        unsafe { GetObjectW(bitmap.into(), length, Some((&raw mut about).cast())) };
        let width = u32::try_from(about.bmWidth).ok().filter(|n| *n > 0)?;
        let height = u32::try_from(about.bmHeight).ok().filter(|n| *n > 0)?;
        let mut format = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: about.bmWidth,
                biHeight: -about.bmHeight, // From top to bottom.
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..BITMAPINFOHEADER::default()
            },
            ..BITMAPINFO::default()
        };
        let mut pixels = vec![0_u8; width as usize * height as usize * 4];
        let lines = unsafe {
            let screen = GetDC(None);
            let buffer = Some(pixels.as_mut_ptr().cast());
            let lines = GetDIBits(
                screen,
                bitmap,
                0,
                height,
                buffer,
                &mut format,
                DIB_RGB_COLORS,
            );
            ReleaseDC(None, screen);
            lines
        };
        if lines != about.bmHeight {
            return None;
        }
        // Without transparency, Windows leaves zeros there.
        let (colors, _) = pixels.as_chunks_mut::<4>();
        let is_opaque = colors.iter().all(|pixel| pixel[3] == 0);
        for pixel in colors {
            pixel.swap(0, 2);
            if is_opaque {
                pixel[3] = u8::MAX;
            }
        }
        RgbaImage::from_raw(width, height, pixels).map(DynamicImage::from)
    }
}

/// Only those that the file explorer has already made: a Linux system has no common way to ask for a new one.
#[cfg(target_os = "linux")]
pub fn thumbnail(path: &Path) -> Option<DynamicImage> {
    use std::env::var_os;
    use std::path::PathBuf;

    let cache = var_os("XDG_CACHE_HOME").map(PathBuf::from);
    let cache = cache.filter(|cache| cache.is_absolute());
    let cache = cache.or_else(|| Some(PathBuf::from(var_os("HOME")?).join(".cache")))?;
    shared::find(&cache.join("thumbnails"), path)
}

/// <https://specifications.freedesktop.org/thumbnail-spec/latest/>
#[cfg(target_os = "linux")]
mod shared {
    use std::fs;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    use image::{DynamicImage, ImageFormat, load_from_memory_with_format};
    use md5::{Digest, Md5};

    pub fn find(folder: &Path, path: &Path) -> Option<DynamicImage> {
        let modified = fs::metadata(path).ok()?.mtime().to_string();
        let mut name = String::new();
        for byte in Md5::digest(address(path)) {
            name += &format!("{byte:02x}");
        }
        name += ".png";
        let sizes = ["xx-large", "x-large", "large", "normal"];
        sizes.into_iter().find_map(|size| {
            let picture = fs::read(folder.join(size).join(&name)).ok()?;
            // Another file may have had this name before.
            let made_for = text(&picture, b"Thumb::MTime")?;
            let made_for = made_for.split('.').next()?;
            if made_for != modified {
                return None;
            }
            load_from_memory_with_format(&picture, ImageFormat::Png).ok()
        })
    }

    /// The path as the file explorers write it: `file:///home/me/Ski%20trip`.
    pub fn address(path: &Path) -> String {
        let mut address = String::from("file://");
        for &byte in path.as_os_str().as_bytes() {
            match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => address.push(byte as char),
                byte if b"/-_.~!*'()&=+$,:@".contains(&byte) => address.push(byte as char),
                _ => address += &format!("%{byte:02X}"),
            }
        }
        address
    }

    /// One of the short texts in a PNG file.
    fn text(png: &[u8], key: &[u8]) -> Option<String> {
        let mut parts = png.get(8..)?;
        loop {
            let (length, rest) = parts.split_first_chunk::<4>()?;
            let (kind, rest) = rest.split_first_chunk::<4>()?;
            let length = u32::from_be_bytes(*length) as usize;
            let content = rest.get(..length)?;
            if kind == b"tEXt"
                && let Some(value) = content.strip_prefix(key)
                && let Some(value) = value.strip_prefix(b"\0")
            {
                return Some(String::from_utf8_lossy(value).into_owned());
            }
            parts = rest.get(length + 4..)?;
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn thumbnail(_: &Path) -> Option<DynamicImage> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn windows_gives_the_picture_of_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("green é.png");
        let green = image::RgbImage::from_pixel(300, 200, image::Rgb([20, 160, 80]));
        green.save(&path).unwrap();
        let picture = thumbnail(&path).unwrap().to_rgba8();
        assert_eq!(picture.dimensions(), (300, 200));
        assert_eq!(picture.get_pixel(150, 100).0, [20, 160, 80, 255]);

        let path = folder.path().join("notes.zip");
        std::fs::write(&path, "nothing to show").unwrap();
        assert!(thumbnail(&path).is_none());
        assert!(thumbnail(&folder.path().join("gone.png")).is_none());
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::fs::{self, File};
    use std::time::{Duration, UNIX_EPOCH};

    use super::shared::{address, find};
    use super::*;

    /// A thumbnail of 2 x 1, as GNOME makes them, for a file modified at 1,700,000,000.
    fn made_for(time: &str) -> Vec<u8> {
        let mut png = Vec::new();
        let picture = DynamicImage::new_rgb8(2, 1);
        let format = image::ImageFormat::Png;
        picture
            .write_to(&mut std::io::Cursor::new(&mut png), format)
            .unwrap();
        let text = [b"Thumb::MTime\0", time.as_bytes()].concat();
        let mut part = (text.len() as u32).to_be_bytes().to_vec();
        part.extend(b"tEXt");
        part.extend(&text);
        part.extend(checksum(&part[4..]).to_be_bytes());
        // After the header, which has 13 bytes.
        png.splice(33..33, part);
        png
    }

    /// The one of the PNG format.
    fn checksum(bytes: &[u8]) -> u32 {
        let next = |mut crc: u32, byte: &u8| {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xEDB8_8320 & 0_u32.wrapping_sub(crc & 1));
            }
            crc
        };
        !bytes.iter().fold(!0, next)
    }

    #[test]
    fn a_path_is_written_as_the_file_explorers_do() {
        let path = Path::new("/a b/é;x&y=+$,:@~!*()[]#%?.jpg");
        // Given by GLib.
        let expected = "file:///a%20b/%C3%A9%3Bx&y=+$,:@~!*()%5B%5D%23%25%3F.jpg";
        assert_eq!(address(path), expected);
    }

    #[test]
    fn a_thumbnail_is_used_only_if_the_file_has_not_changed() {
        let disk = tempfile::tempdir().unwrap();
        let video = disk.path().join("VID 1.mp4");
        let file = File::create(&video).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(1_700_000_000))
            .unwrap();
        assert!(find(disk.path(), &video).is_none());

        let name: String = {
            use md5::{Digest, Md5};
            let digest = Md5::digest(address(&video));
            digest.iter().map(|byte| format!("{byte:02x}")).collect()
        };
        let place = disk.path().join("large").join(name + ".png");
        fs::create_dir(place.parent().unwrap()).unwrap();
        fs::write(&place, made_for("1600000000")).unwrap();
        assert!(find(disk.path(), &video).is_none());
        fs::write(&place, made_for("1700000000")).unwrap();
        assert_eq!(find(disk.path(), &video).unwrap().width(), 2);
        // Cut in the middle.
        fs::write(&place, &made_for("1700000000")[..60]).unwrap();
        assert!(find(disk.path(), &video).is_none());
    }
}
