//! On Linux, when the processor draws the window because there is no graphics card for it, for example in a virtual
//! machine.

use std::os::unix::process::CommandExt;
use std::process::Command;

use gpui_kit::{App, Window};

/// The list of the Vulkan drivers to use, in place of the ones of the system.
const DRIVERS: &str = "VK_ICD_FILENAMES";

/// The app draws with Vulkan first. On X11, its driver for the processor leaves the window black on older systems, such
/// as Ubuntu 22.04 and Debian 12: it never sends the transparency that the window expects. OpenGL does it right
/// everywhere, so the app starts again without Vulkan, before its window shows anything.
pub fn draw_with_opengl(window: &Window, cx: &App) {
    let by_processor = window
        .gpu_specs()
        .is_some_and(|card| card.is_software_emulated);
    if !by_processor || cx.compositor_name() != "X11" || std::env::var_os(DRIVERS).is_some() {
        return;
    }
    let Ok(app) = std::env::current_exe() else {
        return;
    };
    let arguments = std::env::args_os().skip(1);
    // This only comes back when the app cannot start again. The window may still be right.
    let error = Command::new(app)
        .args(arguments)
        .env(DRIVERS, "/none")
        .exec();
    eprintln!("SleekTwin could not start again with OpenGL: {error}");
}
