//! Gives the app the licenses of what it contains, and its icon on Windows.

use std::path::Path;

#[path = "build/licenses.rs"]
mod licenses;

fn main() {
    let folder = std::env::var("OUT_DIR").unwrap();
    let (root, folder) = (Path::new("../.."), Path::new(&folder));
    for file in ["build.rs", "build", "../../LICENSE", "../../NOTICE"] {
        println!("cargo:rerun-if-changed={file}");
    }
    licenses::write(root, &folder.join("licenses.txt"));
    #[cfg(windows)]
    add_icon(folder);
}

/// The `.ico` is made from the SVG files, so they stay the only source.
#[cfg(windows)]
fn add_icon(folder: &Path) {
    let brand = "../../assets/brand";
    println!("cargo:rerun-if-changed={brand}");
    let icon = folder.join("sleektwin.ico");
    icon::write(brand.as_ref(), &icon);
    winresource::WindowsResource::new()
        .set_icon(icon.to_str().unwrap()) // GPUI shows this one in the title bar and the taskbar too.
        .set("ProductName", "SleekTwin")
        .set("FileDescription", "SleekTwin") // The name shown by the Task Manager.
        .set("LegalCopyright", "Copyright © 2026 IcySun Studio")
        .compile()
        .expect("the Windows icon could not be added");
}

#[cfg(windows)]
#[path = "build/icon.rs"]
mod icon;
