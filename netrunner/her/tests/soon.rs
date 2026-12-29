use nr_her::{Frame, Her, Painter, PartsList, Place, WHALE};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn a_bigger_place_does_not_wait_for_finer_pictures() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else { return eprintln!("no graphics here: not tested") };
    let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()).using_alignment(adapter.limits());
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() })).unwrap();
    let (read, web) = (Arc::new(AtomicUsize::new(0)), concat!(env!("CARGO_MANIFEST_DIR"), "/../art"));
    let count = read.clone();
    let files: nr_her::Files = Arc::new(move |n| {
        count.fetch_add(1, Ordering::Relaxed);
        std::fs::read(format!("{web}/{n}")).ok()
    });
    let list = PartsList::read(&*files, WHALE).unwrap();
    let mut her = Her::new(&list, true, 7);
    her.may_be_tiny(false);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut painter = Painter::new(device.clone(), queue, format, files).unwrap();
    let mut draw = |frame, width: u32, height: u32, soon| {
        her.stand(Place { frame, width: width as f32, height: height as f32, lift: 0., k: 1. });
        her.step(0.03);
        let sheet = device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[], texture_binding_view_dimension: None });
        painter.soon = soon;
        read.store(0, Ordering::Relaxed);
        painter.draw(&her, &sheet.create_view(&Default::default()), width, height);
        read.load(Ordering::Relaxed)
    };
    assert!(draw(Frame::Small, 96, 84, true) > 0, "nothing is there yet, so it waits all the same");
    assert_eq!(draw(Frame::Full, 720, 1600, true), 0, "the bigger place waited for pictures");
    assert!(draw(Frame::Full, 720, 1600, false) > 0, "the finer pictures never came");
    assert_eq!(draw(Frame::Full, 720, 1600, false), 0);
}
