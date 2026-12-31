//! The colors of the window, in light and in dark, and its own icons.

use std::borrow::Cow;

use gpui_kit::component::{ActiveTheme, Theme, ThemeMode};
use gpui_kit::*;

use crate::results::Tone;
use crate::session::Side;

#[derive(Clone, Copy)]
pub struct Colors {
    /// Around the results.
    pub chrome: Hsla,
    pub card: Hsla,
    pub soft: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub line: Hsla,
    pub faint_line: Hsla,
    pub control_line: Hsla,
    pub selected: Hsla,
    pub ring: Hsla,
    pub orange: Hsla,
    pub orange_ink: Hsla,
    pub orange_soft: Hsla,
    pub blue: Hsla,
    pub blue_ink: Hsla,
    pub blue_soft: Hsla,
    pub green: Hsla,
    pub green_ink: Hsla,
    pub green_soft: Hsla,
    pub red: Hsla,
    pub red_ink: Hsla,
    pub red_soft: Hsla,
    pub gray_ink: Hsla,
    pub gray_soft: Hsla,
    pub strong: Hsla,
    pub strong_ink: Hsla,
}

impl Colors {
    pub fn of(cx: &App) -> Colors {
        let dark = cx.theme().is_dark();
        let pick = |light: u32, night: u32| Hsla::from(rgb(if dark { night } else { light }));
        Colors {
            chrome: pick(0xE9ECF0, 0x14171A),
            card: pick(0xFFFFFF, 0x1D2125),
            soft: pick(0xF4F6F8, 0x262B30),
            ink: pick(0x1B1F24, 0xE8EBEE),
            muted: pick(0x59626E, 0xA2ABB5),
            line: pick(0xDFE4E9, 0x31373D),
            faint_line: pick(0xEEF1F4, 0x282D33),
            control_line: pick(0xC9D0D8, 0x474F58),
            selected: pick(0xEDF2F9, 0x28323F),
            ring: pick(0x2F7BDE, 0x6AA5F0),
            orange: pick(0xD97706, 0xEF9F4A),
            orange_ink: pick(0x9A4A05, 0xF2AE66),
            orange_soft: pick(0xFBEBD8, 0x46331F),
            blue: pick(0x2F7BDE, 0x6AA5F0),
            blue_ink: pick(0x1D5FBF, 0x8DBCF6),
            blue_soft: pick(0xE1ECFB, 0x1F3450),
            green: pick(0x1B7F4B, 0x4FBF84),
            green_ink: pick(0x135C36, 0x8EDDB0),
            green_soft: pick(0xDDF3E6, 0x1B3A2A),
            red: pick(0xA3201A, 0xC2352D),
            red_ink: pick(0x98201A, 0xF6ACA6),
            red_soft: pick(0xFBE3E1, 0x47211F),
            gray_ink: pick(0x3D4550, 0xC8CFD7),
            gray_soft: pick(0xE4E8ED, 0x343B43),
            strong: pick(0x1B1F24, 0xE8EBEE),
            strong_ink: pick(0xFFFFFF, 0x14171A),
        }
    }

    /// The icon, the text and the background of a side.
    pub fn side(&self, side: Side) -> (Hsla, Hsla, Hsla) {
        match side {
            Side::Cleanup => (self.orange, self.orange_ink, self.orange_soft),
            Side::Reference => (self.blue, self.blue_ink, self.blue_soft),
        }
    }

    /// The text and the background of an answer.
    pub fn tone(&self, tone: Tone) -> (Hsla, Hsla) {
        match tone {
            Tone::Safe => (self.green_ink, self.green_soft),
            Tone::Partly => (self.orange_ink, self.orange_soft),
            Tone::Missing => (self.red_ink, self.red_soft),
            Tone::Unknown => (self.gray_ink, self.gray_soft),
            Tone::Quiet => (self.muted, self.soft),
            Tone::Kept => (self.blue_ink, self.blue_soft),
        }
    }
}

/// Changes to light or dark, or follows the system.
pub fn apply(dark: Option<bool>, window: &mut Window, cx: &mut App) {
    match dark {
        Some(true) => Theme::change(ThemeMode::Dark, Some(window), cx),
        Some(false) => Theme::change(ThemeMode::Light, Some(window), cx),
        None => Theme::sync_system_appearance(Some(window), cx),
    }
    // The buttons, the menus and the text fields take the colors of the window too.
    let colors = Colors::of(cx);
    let font = font(cx);
    Theme::update(cx, |theme| {
        if let Some(font) = font {
            theme.font_family = font;
        }
        // The text of the buttons and of the menus has the same size as ours.
        theme.font_size = px(15.);
        theme.background = colors.card;
        theme.foreground = colors.ink;
        theme.muted = colors.soft;
        theme.muted_foreground = colors.muted;
        theme.border = colors.line;
        theme.input = colors.control_line;
        theme.ring = colors.ring;
        theme.caret = colors.ink;
        theme.accent = colors.soft;
        theme.accent_foreground = colors.ink;
        theme.popover = colors.card;
        theme.popover_foreground = colors.ink;
        theme.title_bar = colors.chrome;
        theme.title_bar_border = colors.chrome;
        theme.button = colors.card;
        theme.button_foreground = colors.ink;
        theme.button_hover = colors.soft;
        theme.button_active = colors.line;
        theme.primary = colors.strong;
        theme.primary_foreground = colors.strong_ink;
        theme.button_primary = colors.strong;
        theme.button_primary_foreground = colors.strong_ink;
        theme.button_primary_hover = colors.gray_ink;
        theme.button_primary_active = colors.gray_ink;
        theme.button_danger = colors.red;
        theme.button_danger_foreground = white();
        theme.button_danger_hover = colors.red.opacity(0.85);
        theme.button_danger_active = colors.red.opacity(0.85);
        theme.secondary = colors.card;
        theme.secondary_foreground = colors.ink;
        theme.secondary_hover = colors.line;
        theme.secondary_active = colors.control_line;
    });
}

/// GPUI does not know the font of a Linux desktop. These are the usual ones, from GNOME, Ubuntu and KDE.
fn font(cx: &App) -> Option<SharedString> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let there = cx.text_system().all_font_names();
    let usual = [
        "Adwaita Sans",
        "Inter",
        "Ubuntu Sans",
        "Ubuntu",
        "Cantarell",
        "Noto Sans",
        "Open Sans",
    ];
    let font = usual
        .into_iter()
        .find(|font| there.iter().any(|f| f == font));
    font.map(SharedString::from)
}

/// The icons of the components, and a few of our own.
pub struct Icons;

// These are not used by the components.
gpui_kit::assets::icon_assets!(
    MoreIcons,
    [
        Archive,
        Cloud,
        Film,
        FolderInput,
        FolderSearch,
        Image,
        Lock,
        Music,
        Pause,
        Play,
        Trash
    ]
);

/// The folder behind, then the one in front.
pub const LOGO: [&str; 2] = ["app/logo-back.svg", "app/logo-front.svg"];
/// Its own drawing for 16 px, aligned on the pixels.
pub const SMALL_LOGO: [&str; 2] = ["app/small-logo-back.svg", "app/small-logo-front.svg"];
pub const FOLDER: &str = "app/folder.svg";
pub const START_OVER: &str = "app/start-over.svg";
pub const TREE: &str = "app/tree.svg";

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let logo = include_str!("../../../assets/brand/sleektwin.svg");
        let small = include_str!("../../../assets/brand/sleektwin-16.svg");
        match path {
            _ if path == LOGO[0] => Ok(Some(folder_of(logo, 0))),
            _ if path == LOGO[1] => Ok(Some(folder_of(logo, 1))),
            _ if path == SMALL_LOGO[0] => Ok(Some(folder_of(small, 0))),
            _ if path == SMALL_LOGO[1] => Ok(Some(folder_of(small, 1))),
            FOLDER => Ok(Some(include_bytes!("../assets/folder.svg").into())),
            START_OVER => Ok(Some(include_bytes!("../assets/start-over.svg").into())),
            TREE => Ok(Some(include_bytes!("../assets/tree.svg").into())),
            _ => match MoreIcons.load(path)? {
                Some(icon) => Ok(Some(icon)),
                None => gpui_kit::assets::Assets.load(path),
            },
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

/// A part of the logo has a single color, like all the icons here. Each folder has its own line in the file.
fn folder_of(logo: &str, folder: usize) -> Cow<'static, [u8]> {
    let mut place = 0;
    let lines = logo.lines().filter(|line| {
        let is_folder = line.starts_with("<path");
        place += usize::from(is_folder);
        !is_folder || place == folder + 1
    });
    lines.collect::<String>().into_bytes().into()
}

#[cfg(test)]
mod tests {
    use super::{AssetSource, Icons, LOGO, SMALL_LOGO};

    #[test]
    fn the_logo_has_two_folders() {
        for [back, front] in [LOGO, SMALL_LOGO] {
            let load = |file| String::from_utf8(Icons.load(file).unwrap().unwrap().into()).unwrap();
            let (back, front) = (load(back), load(front));
            for (file, color) in [(back, "#D97706"), (front, "#2F7BDE")] {
                assert!(file.contains(color) && file.matches("<path").count() == 1);
                assert!(file.starts_with("<svg") && file.ends_with("</svg>"));
            }
        }
    }

    /// An icon that is not in the app leaves an empty place, without any error.
    #[test]
    fn every_icon_is_in_the_app() {
        let mut folders = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut missing = std::collections::BTreeSet::new();
        let mut count = 0;
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let code = std::fs::read_to_string(&path).unwrap_or_default();
                for start in ["IconName", "IconPath"].map(|name| format!("{name}::")) {
                    for after in code.split(&start).skip(1) {
                        let end = after.find(|c: char| !c.is_alphanumeric());
                        let name = &after[..end.unwrap_or(after.len())];
                        // `FolderOpen` is in `folder-open.svg`, and `Undo2` in `undo-2.svg`.
                        let mut file = String::new();
                        for c in name.chars() {
                            if !file.is_empty() && !c.is_lowercase() {
                                file.push('-');
                            }
                            file.extend(c.to_lowercase());
                        }
                        count += 1;
                        let is_there = Icons.load(&format!("icons/{file}.svg"));
                        if !matches!(is_there, Ok(Some(_))) {
                            missing.insert(name.to_string());
                        }
                    }
                }
            }
        }
        assert!(count > 20, "{count}");
        assert!(missing.is_empty(), "{missing:?}");
    }
}
