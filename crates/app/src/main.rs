// No console window behind the app on Windows. Debug builds keep it, for error messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod window;

fn main() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        window::open(cx);
    });
}
