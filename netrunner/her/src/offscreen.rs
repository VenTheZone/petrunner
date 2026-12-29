use crate::{Error, Files, Her, Painter};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;
struct Sheet { width: u32, height: u32, view: wgpu::TextureView, texture: wgpu::Texture, buffer: wgpu::Buffer, row: u32 }
pub struct Offscreen { device: wgpu::Device, queue: wgpu::Queue, painter: Painter, sheet: Option<Sheet>, pixels: Vec<u8> }

impl Offscreen {
    pub fn new(files: Files) -> Result<Offscreen, Error> {
        let wrong = |e: &dyn std::fmt::Display| Error(format!("no graphics device for her: {e}"));
        let look = |backends| {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends, ..wgpu::InstanceDescriptor::new_without_display_handle() });
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::LowPower, ..Default::default() }))
        };
        let adapter = look(wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY)).or_else(|_| look(wgpu::Backends::GL)).map_err(|e| wrong(&e))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("her"), required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()).using_alignment(adapter.limits()), memory_hints: wgpu::MemoryHints::MemoryUsage, ..Default::default()
        })).map_err(|e| wrong(&e))?;
        device.on_uncaptured_error(std::sync::Arc::new(|e: wgpu::Error| eprintln!("her graphics device: {e}")));
        let painter = Painter::new(device.clone(), queue.clone(), FORMAT, files)?;
        Ok(Offscreen { device, queue, painter, sheet: None, pixels: vec![] })
    }
    pub fn picture(&mut self, her: &Her, width: u32, height: u32) -> &[u8] {
        let most = self.device.limits().max_texture_dimension_2d;
        let (width, height) = (width.clamp(1, most), height.clamp(1, most));
        if self.sheet.as_ref().is_none_or(|s| (s.width, s.height) != (width, height)) {
            let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
            let texture = self.device.create_texture(&wgpu::TextureDescriptor { label: Some("her"), size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: FORMAT, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[], texture_binding_view_dimension: None });
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("her picture"), size: row as u64 * height as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
            self.sheet = Some(Sheet { width, height, view: texture.create_view(&Default::default()), texture, buffer, row });
        }
        let s = self.sheet.as_ref().expect("made above");
        self.painter.draw(her, &s.view, width, height);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(s.texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &s.buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(s.row), rows_per_image: None } }, s.texture.size());
        self.queue.submit([encoder.finish()]);
        s.buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        self.pixels.clear();
        if self.device.poll(wgpu::PollType::wait_indefinitely()).is_ok() && let Ok(all) = s.buffer.get_mapped_range(..) {
            for row in all.chunks_exact(s.row as usize) { self.pixels.extend_from_slice(&row[..width as usize * 4]); }
        }
        s.buffer.unmap();
        for p in self.pixels.chunks_exact_mut(4) {
            let a = p[3] as u32;
            if a > 0 && a < 255 { for c in &mut p[..3] { *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8; } }
        }
        &self.pixels
    }
}
