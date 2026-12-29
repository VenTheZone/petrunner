use nr_her::{Frame, Her, Offscreen, PartsList, Place, WHALE};
use std::sync::Arc;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let get = |i: usize, or: &'static str| a.get(i).map_or(or, |s| s.as_str());
    let (width, height): (u32, u32) = (get(3, "420").parse()?, get(4, "900").parse()?);
    let frame = match get(5, "side") { "stage" => Frame::Stage, "full" => Frame::Full, "small" => Frame::Small, _ => Frame::Side };
    let web = concat!(env!("CARGO_MANIFEST_DIR"), "/../art");
    let files: nr_her::Files = Arc::new(move |n| std::fs::read(format!("{web}/{n}")).ok());
    let list = PartsList::read(&*files, WHALE)?;
    let mut her = Her::new(&list, false, 7);
    her.stand(Place { frame, width: width as f32, height: height as f32, lift: if frame == Frame::Full { width as f32 * 0.1 } else { 0. }, k: 1. });
    her.may_be_tiny(false);
    her.show(get(1, "none"), get(6, "work"));
    if let Some(scene) = a.get(7) { her.be_tiny(scene); }
    let seconds: f32 = get(2, "2").parse()?;
    for _ in 0..(seconds * 30.).round() as u32 { her.step(1. / 30.); }
    let mut pixels = Offscreen::new(files)?.picture(&her, width, height).to_vec();
    for p in pixels.chunks_exact_mut(4) { p.swap(0, 2); }
    let mut png = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(get(0, "her.png"))?), width, height);
    png.set_color(png::ColorType::Rgba);
    png.write_header()?.write_image_data(&pixels)?;
    Ok(())
}
