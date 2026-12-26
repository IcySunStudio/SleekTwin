//! The type of a file, only to choose its icon. It comes from the extension: opening every file of a long
//! list would take too much time.

use std::path::Path;

use gpui_kit::SharedString;
use gpui_kit::assets::IconName;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Photo,
    Video,
    Audio,
    Document,
    Archive,
    Other,
}

impl Kind {
    pub fn of(path: &Path) -> Kind {
        let extension = path.extension().unwrap_or_default().to_string_lossy();
        match &extension.to_ascii_lowercase()[..] {
            "jpg" | "jpeg" | "jfif" | "png" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "heic"
            | "heif" | "avif" | "svg" | "psd" | "dng" | "cr2" | "cr3" | "nef" | "arw" | "raf"
            | "orf" | "rw2" => Kind::Photo,
            "mp4" | "m4v" | "mov" | "mkv" | "avi" | "webm" | "3gp" | "wmv" | "flv" | "mpg"
            | "mpeg" | "mts" | "m2ts" => Kind::Video,
            "mp3" | "m4a" | "aac" | "wav" | "flac" | "ogg" | "opus" | "wma" | "amr" => Kind::Audio,
            "pdf" | "txt" | "md" | "rtf" | "doc" | "docx" | "odt" | "xls" | "xlsx" | "ods"
            | "csv" | "ppt" | "pptx" | "odp" | "epub" => Kind::Document,
            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "iso" => {
                Kind::Archive
            }
            _ => Kind::Other,
        }
    }

    pub fn icon(self) -> SharedString {
        let icon = match self {
            Kind::Photo => IconName::Image,
            Kind::Video => IconName::Film,
            Kind::Audio => IconName::Music,
            Kind::Document => IconName::FileText,
            Kind::Archive => IconName::Archive,
            Kind::Other => IconName::File,
        };
        icon.path()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extension_gives_the_kind() {
        let kinds = [
            ("IMG_0301.JPG", Kind::Photo),
            ("VID_0303.mp4", Kind::Video),
            ("Voice 012.m4a", Kind::Audio),
            ("Ticket.pdf", Kind::Document),
            ("maps.tar.gz", Kind::Archive),
            ("settings.dat", Kind::Other),
            ("README", Kind::Other),
            (".jpg", Kind::Other),
        ];
        for (name, kind) in kinds {
            assert_eq!(Kind::of(Path::new(name)), kind, "{name}");
        }
    }
}
