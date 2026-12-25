use resvg::{tiny_skia, usvg};
use std::{fs, path::Path};

const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

pub fn write(brand: &Path, output: &Path) {
    let mut icon = ico::IconDir::new(ico::ResourceType::Icon);
    for size in SIZES {
        // 16 px has its own drawing, aligned on the pixels.
        let name = if size == 16 {
            "sleektwin-16.svg"
        } else {
            "sleektwin.svg"
        };
        let image = ico::IconImage::from_rgba_data(size, size, render(&brand.join(name), size));
        icon.add_entry(ico::IconDirEntry::encode(&image).unwrap());
    }
    icon.write(fs::File::create(output).unwrap()).unwrap();
}

fn render(svg: &Path, size: u32) -> Vec<u8> {
    let tree = usvg::Tree::from_data(&fs::read(svg).unwrap(), &usvg::Options::default()).unwrap();
    let mut pixels = tiny_skia::Pixmap::new(size, size).unwrap();
    let scale = size as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    pixels.take_demultiplied()
}
