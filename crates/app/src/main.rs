// No console window behind the app on Windows. Debug builds keep it, for error messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod colors;
mod panels;
mod results;
mod session;
mod store;
mod time_left;
mod views;
mod window;

#[cfg(test)]
mod tests;

fn main() {
    gpui_kit::application()
        .with_assets(colors::Icons)
        .run(|cx| {
            gpui_kit::init(cx);
            window::open(cx);
        });
}
