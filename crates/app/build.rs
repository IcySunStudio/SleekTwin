//! Gives the Windows app its icon. The `.ico` is made from the SVG files, so they stay the only source.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    let brand = "../../assets/brand";
    println!("cargo:rerun-if-changed={brand}");
    let icon = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("sleektwin.ico");
    icon::write(brand.as_ref(), &icon);
    winresource::WindowsResource::new()
        .set_icon(icon.to_str().unwrap()) // GPUI shows this one in the title bar and the taskbar too.
        .set("ProductName", "SleekTwin")
        .set("FileDescription", "SleekTwin") // The name shown by the Task Manager.
        .compile()
        .expect("the Windows icon could not be added");
}

#[cfg(windows)]
#[path = "build/icon.rs"]
mod icon;
