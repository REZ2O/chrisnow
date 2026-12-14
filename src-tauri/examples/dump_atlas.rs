//! Dump the procedural sprite atlas as raw RGBA for visual inspection.

use chrisnow_lib::overlay::renderer::atlas::{Atlas, ATLAS_H, ATLAS_W};

fn main() {
    let atlas = Atlas::build();
    let path = std::env::args().nth(1).unwrap_or_else(|| "target/atlas.rgba".into());
    std::fs::write(&path, &atlas.pixels).expect("write atlas");
    println!("{path}: {ATLAS_W}x{ATLAS_H} ({} bytes)", atlas.pixels.len());
}
