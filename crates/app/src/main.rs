// No console window behind the app on Windows. Debug builds keep it, for error messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod colors;
mod copy;
mod duplicates;
mod export;
mod kind;
mod panels;
mod preview;
mod results;
mod rules;
mod session;
mod store;
mod thumbnail;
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
