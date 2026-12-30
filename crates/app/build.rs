//! Gives the program file its icon and its details in the Explorer.

use std::path::Path;

#[path = "src/mark.rs"]
mod mark;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/mark.rs");
    // Loads libraries only from the system folder of Windows, see `main`.
    println!("cargo::rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    // This one brings another library along, to which the flag does not apply.
    // Loaded when it is first used, it comes after `main` has set the rule.
    println!("cargo::rustc-link-arg-bins=/DELAYLOAD:opengl32.dll");
    println!("cargo::rustc-link-arg-bins=delayimp.lib");
    let folder = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let icon = Path::new(&folder).join("mousetwist.ico");
    std::fs::write(&icon, ico(&[16, 20, 24, 32, 40, 48, 64, 128, 256])).expect("the icon cannot be written");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(&icon.to_string_lossy());
    resource.set("ProductName", "MouseTwist").set("FileDescription", "MouseTwist");
    resource.compile().expect("the icon cannot be added to the program");
}

/// An icon file with one uncompressed picture per size.
fn ico(sides: &[usize]) -> Vec<u8> {
    const HEADER: usize = 6;
    const ENTRY: usize = 16;
    let mut file = Vec::new();
    for value in [0, 1, sides.len() as u16] {
        file.extend(value.to_le_bytes());
    }
    let pictures: Vec<_> = sides.iter().map(|&side| bitmap(side)).collect();
    let mut start = HEADER + ENTRY * sides.len();
    for (side, picture) in sides.iter().zip(&pictures) {
        // 256 is written as 0.
        file.extend([*side as u8, *side as u8, 0, 0, 1, 0, 32, 0]);
        file.extend((picture.len() as u32).to_le_bytes());
        file.extend((start as u32).to_le_bytes());
        start += picture.len();
    }
    file.extend(pictures.concat());
    file
}

fn bitmap(side: usize) -> Vec<u8> {
    let mut picture = Vec::new();
    // Twice the height, because the mask counts too.
    for value in [40, side as u32, side as u32 * 2, 32 << 16 | 1, 0, 0, 0, 0, 0, 0] {
        picture.extend(value.to_le_bytes());
    }
    // The lowest row comes first.
    for row in mark::pixels(side, mark::Ground::Tile).chunks(side * 4).rev() {
        picture.extend(row.as_chunks::<4>().0.iter().flat_map(|&[red, green, blue, alpha]| [blue, green, red, alpha]));
    }
    // An empty mask: the alpha channel decides.
    picture.resize(picture.len() + side.div_ceil(32) * 4 * side, 0);
    picture
}
