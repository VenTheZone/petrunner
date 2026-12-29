use nr_her::{Frame, Her, Painter, PartsList, Place, WHALE};
use std::{sync::Arc, time::Instant};

fn status(name: &str) -> f64 {
    let all = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    all.lines().find_map(|l| l.strip_prefix(name)?.split_whitespace().next()?.parse::<f64>().ok()).unwrap_or(0.) / 1024.
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let get = |i: usize, or: &'static str| a.get(i).map_or(or, |s| s.as_str());
    let (width, height): (u32, u32) = (get(0, "420").parse()?, get(1, "900").parse()?);
    let frame = match get(3, "side") { "stage" => Frame::Stage, "full" => Frame::Full, "small" => Frame::Small, _ => Frame::Side };
    let web = concat!(env!("CARGO_MANIFEST_DIR"), "/../art");
    let files: nr_her::Files = Arc::new(move |n| std::fs::read(format!("{web}/{n}")).ok());

    let begin = status("VmRSS:");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY), ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::LowPower, ..Default::default() }))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features: wgpu::Features::TIMESTAMP_QUERY, memory_hints: wgpu::MemoryHints::MemoryUsage, ..Default::default() }))?;
    let device_only = status("VmRSS:");
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    let sheet = device.create_texture(&wgpu::TextureDescriptor { label: None, size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[], texture_binding_view_dimension: None }).create_view(&Default::default());

    let list = PartsList::read(&*files, WHALE)?;
    let mut her = Her::new(&list, false, 7);
    drop(list);
    her.stand(Place { frame, width: width as f32, height: height as f32, lift: 0., k: 1. });
    her.may_be_tiny(false);
    her.show(get(2, "wave"), "work");
    let mut painter = Painter::new(device.clone(), queue.clone(), format, files.clone())?;
    let t = Instant::now();
    painter.prepare(&her, width, height)?;
    let load = t.elapsed().as_secs_f64() * 1e3;

    let marks = device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 2 });
    let buffer = |usage| device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage, mapped_at_creation: false });
    let (raw, out) = (buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC), buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ));
    painter.marks = Some(marks.clone());
    let (mut moves, mut draws, mut card) = (vec![], vec![], vec![]);
    for _ in 0..150 {
        let t = Instant::now();
        her.step(1. / 30.);
        moves.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        painter.draw(&her, &sheet, width, height);
        draws.push(t.elapsed().as_secs_f64() * 1e3);
        let mut e = device.create_command_encoder(&Default::default());
        e.resolve_query_set(&marks, 0..2, &raw, 0);
        e.copy_buffer_to_buffer(&raw, 0, &out, 0, 16);
        queue.submit([e.finish()]);
        out.map_async(wgpu::MapMode::Read, .., |_| {});
        device.poll(wgpu::PollType::wait_indefinitely())?;
        let [from, to] = { let v = out.get_mapped_range(..)?; [0, 8].map(|i| u64::from_le_bytes(v[i..i + 8].try_into().expect("8 bytes"))) };
        out.unmap();
        card.push(to.saturating_sub(from) as f64 * queue.get_timestamp_period() as f64 / 1e6);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let say = |name: &str, mut v: Vec<f64>| { v.sort_by(f64::total_cmp); println!("{name}: middle {:.2} ms, slowest {:.2} ms", v[v.len() / 2], v[v.len() - 1]); };
    println!("{} ({:?}), {width}x{height} {frame:?} {}", adapter.get_info().name, adapter.get_info().backend, get(2, "wave"));
    println!("loading her pictures: {load:.0} ms");
    say("moving her, processor", moves);
    say("drawing her, processor", draws);
    say("drawing her, graphics card", card);
    println!("memory of the program: {begin:.0} MB at the start, {device_only:.0} MB with a graphics device");
    let memory = |when: &str| {
        let card = device.generate_allocator_report().map_or("unknown".into(), |r| format!("{:.0} MB used, {:.0} MB set aside", r.total_allocated_bytes as f64 / 1048576., r.total_reserved_bytes as f64 / 1048576.));
        println!("{when}: program {:.0} MB, of that {:.0} MB of its own and the rest files of the driver; graphics card {card}", status("VmRSS:"), status("RssAnon:"));
    };
    memory("after this gesture");
    for g in nr_her::gestures().chain(["none"]) {
        her.show(g, "work");
        for _ in 0..40 { her.step(1. / 30.); painter.draw(&her, &sheet, width, height); device.poll(wgpu::PollType::wait_indefinitely())?; }
    }
    memory("after all gestures");
    drop((painter, sheet, device, queue));

    let mut offscreen = nr_her::Offscreen::new(files)?;
    offscreen.picture(&her, width, height);
    let whole = (0..60).map(|_| { her.step(1. / 30.); let t = Instant::now(); offscreen.picture(&her, width, height); t.elapsed().as_secs_f64() * 1e3 }).collect();
    say("a finished picture in memory, all in all", whole);
    Ok(())
}
