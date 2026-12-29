use crate::effects::{self, EFFECTS, ROOM, Rgb};
use crate::her::{Behind, Card, Her, Scene, Sky};
use crate::list::{Error, Info, PartsList};
use crate::parts::*;
use crate::poses::{mix, smooth};
use crate::puppet::{Bound, Puppet};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

pub type Files = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

const MAGENTA: Rgb = [0.66, 0.34, 0.66];
const PUSH: [f32; 2] = [7., 12.];
const END: f64 = 1280.;
const TRUE: f32 = 110.;
const STENCIL: wgpu::TextureFormat = wgpu::TextureFormat::Stencil8;
const CARD: usize = 6;

fn look_of(p: &Part) -> Option<(f32, f32)> {
    let (hair, cloth, pin) = (9., 13., Some((6., 0.5)));
    if p.wisp.is_some() { return None; }
    if p.arm.is_some() { return Some((12., 0.5)); }
    if let Some(eye) = p.eye { return (eye == Eye::Lash).then_some((0., 0.3)); }
    match p.n.as_str() {
        "head" => Some((15., 0.62)), "neck" => Some((0., 0.)),
        "front" => Some((hair, 0.75)), "backC" => Some((hair, 0.)), "backL" | "backR" | "sideL" | "sideR" => Some((hair, 0.5)), "ahoge" => Some((6., 0.)),
        "body" | "jacket" | "restL" | "restR" | "band" => Some((cloth, 0.5)), "tail" => Some((24., 0.5)),
        "laptop" => Some((0., 0.5)), "laptopDeck" => Some((0., 0.4)),
        _ if matches!(p.g, Some(Group::Fin | Group::Bow)) => pin,
        _ => None,
    }
}
fn depth(p: &Part, x: f64, y: f64) -> f64 {
    let head = |z: f64, dome: f64| { let (u, v) = ((x - 522.) / 270., (y - 560.) / 340.); 270. * dome / (1. + u * u + 0.5 * v * v) - 90. + z * 120. };
    let body = || { let t = (x - 522.) / 430.; 55. * (1. - t * t) - 25. };
    if p.n == "tail" { return -130.; }
    match p.on {
        On::Body => return body() + if p.n == "jacket" { 14. } else if p.rest.is_some() { 8. } else { 0. },
        On::Neck => return mix(head(p.z, 1.) - 30., body(), smooth((y - 800.) / 120.)),
        On::Laptop => return if p.n == "laptop" { 230. } else { 165. },
        On::Head => {}
    }
    if p.arm.is_some() {
        return if p.n.starts_with("armOops") { 10. } else if p.n.starts_with("armType") { 175. } else if p.half.is_some() { mix(45., 160., smooth((1110. - y) / 260.)) } else { mix(130., 200., smooth((1300. - y) / 400.)) };
    }
    if p.sym.is_some() { return 150.; }
    if let Some(eye) = p.eye { return head(p.z, 1.) + match eye { Eye::Iris | Eye::Low => -22., Eye::Star => -12., Eye::White => -10., Eye::Lash => 10., Eye::Shine => 2., _ => 0. }; }
    if p.z < -0.5 { let k = smooth((y - 480.) / 270.); return mix(head(mix(-0.1, p.z, k), mix(1., p.dome, k)), -120., smooth((y - 760.) / 220.)); }
    if p.long { mix(head(p.z, 1.), body() + 34., smooth((y - 760.) / 220.)) } else { head(p.z, 1.) }
}

#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct One { view: [f32; 4], cut: [f32; 4], cam: [f32; 4], push: [f32; 4], area: [f32; 4], lid: [f32; 4], look: [f32; 4], neon: [f32; 4], eye: [f32; 4], foot: [f32; 4], status: [f32; 4], more: [f32; 4] }
const ONE: u64 = size_of::<One>() as u64;
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct EffectOne { colours: [[f32; 4]; 3], size: [f32; 2], at: [f32; 2], unit: f32, t: f32, alpha: f32, soft: f32, low: f32, kind: f32, rest: [f32; 26] }
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct RoomOne { size: [f32; 2], pan: [f32; 2], screens: [f32; 4], sign: [f32; 4], t: f32, light: f32, low: f32, bars: f32, rest: [f32; 32] }
fn four([r, g, b]: Rgb, a: f32) -> [f32; 4] { [r, g, b, a] }

#[derive(Clone, Copy, PartialEq)]
enum Ink { Paint, Shadow, Over, Under, Effect, Den }
struct Draw { ink: Ink, group: Group1, now: Range<u32>, fixed: u32,
    index: Range<u32>, stencil: u32, one: usize }
#[derive(Clone, Copy)]
enum Group1 { Mesh(usize), Card(usize), Room, Nothing }

struct Pic { info: Info, tex: Option<wgpu::TextureView>, shape: Option<wgpu::TextureView>, tried: bool }
struct Mesh {
    n: usize, pic: usize, mask: Option<usize>, look: Option<(f32, f32)>, kind: f32, on_skin: bool, own: f64, clip: f32, cut: [f32; 4], points: Vec<P>, bound: Vec<Bound>,
    first: u32, index: u32, painted: u32, shade: u32, rim: u32, group: Option<wgpu::BindGroup>,
}
struct Wardrobe { outfit: Outfit, skip: u32, pics: Vec<Pic>, meshes: Vec<Mesh>, fixed: wgpu::Buffer, index: wgpu::Buffer, points: usize }

pub struct Painter {
    device: wgpu::Device, queue: wgpu::Queue, files: Files,
    pipes: [wgpu::RenderPipeline; 6], ones: wgpu::BindGroupLayout, pictures: wgpu::BindGroupLayout, sampler: wgpu::Sampler, blank: wgpu::TextureView,
    stride: u64, one: (wgpu::Buffer, wgpu::BindGroup), moving: Option<wgpu::Buffer>, stencil: Option<(u32, u32, wgpu::TextureView)>,
    wardrobe: Option<Wardrobe>, cards: HashMap<(String, usize), Option<wgpu::BindGroup>>, room: Option<wgpu::BindGroup>,
    pub soon: bool,
    #[doc(hidden)] pub marks: Option<wgpu::QuerySet>,
}

impl Painter {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat, files: Files) -> Result<Painter, Error> {
        if format.has_srgb_suffix() { return Err(Error(format!("{format:?} would change her colours: take the one without sRGB"))); }
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: both, ty, count: None };
        let picture = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let ones = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("one draw of her"), entries: &[entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: wgpu::BufferSize::new(ONE) })],
        });
        let pictures = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("a picture of her"), entries: &[entry(0, picture), entry(1, picture), entry(2, picture), entry(3, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering))],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("her"), bind_group_layouts: &[Some(&ones), Some(&pictures)], immediate_size: 0 });
        let module = |label, code: String| device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(code.into()) });
        let (light, behind) = (module("light", include_str!("light.wgsl").into()), module("behind", effects::shader()));
        let (now, fixed) = (wgpu::vertex_attr_array![0 => Float32x4], wgpu::vertex_attr_array![1 => Float32x2, 2 => Float32x2]);
        let buffers = [&now[..], &fixed].map(|attributes| Some(wgpu::VertexBufferLayout { array_stride: 16, step_mode: wgpu::VertexStepMode::Vertex, attributes }));
        let pipes = [Ink::Paint, Ink::Shadow, Ink::Over, Ink::Under, Ink::Effect, Ink::Den].map(|ink| {
            use wgpu::{BlendComponent, BlendFactor as F, BlendOperation::Add, StencilFaceState, StencilOperation as Op};
            let whole = matches!(ink, Ink::Effect | Ink::Den);
            let same = |src_factor, dst_factor| { let c = BlendComponent { src_factor, dst_factor, operation: Add }; wgpu::BlendState { color: c, alpha: c } };
            let blend = match ink {
                Ink::Paint | Ink::Over => same(F::One, F::OneMinusSrcAlpha),
                Ink::Shadow => wgpu::BlendState { color: BlendComponent { src_factor: F::Dst, dst_factor: F::Zero, operation: Add }, alpha: BlendComponent { src_factor: F::Zero, dst_factor: F::One, operation: Add } },
                _ => same(F::OneMinusDstAlpha, F::One),
            };
            let face = StencilFaceState { compare: if ink == Ink::Shadow { wgpu::CompareFunction::Equal } else { wgpu::CompareFunction::Always }, pass_op: if ink == Ink::Paint { Op::Replace } else { Op::Keep }, ..StencilFaceState::IGNORE };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("her"), layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: if whole { &behind } else { &light }, entry_point: Some(if whole { "all" } else { "point" }), compilation_options: Default::default(),
                    buffers: if whole { &[] } else { &buffers },
                },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState { format: STENCIL, depth_write_enabled: None, depth_compare: None, stencil: wgpu::StencilState { front: face, back: face, read_mask: 1, write_mask: 1 }, bias: Default::default() }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: if whole { &behind } else { &light }, entry_point: Some(match ink { Ink::Effect => "effect", Ink::Den => "den", _ => "paint" }), compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None, cache: None,
            })
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let blank = upload(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, &[(1, 1, vec![255; 4])]);
        let stride = ONE.next_multiple_of(device.limits().min_uniform_buffer_offset_alignment as u64);
        let one = one_buffer(&device, &ones, stride * 256);
        Ok(Painter { device, queue, files, pipes, ones, pictures, sampler, blank, stride, one, moving: None, stencil: None, wardrobe: None, cards: HashMap::new(), room: None, soon: false, marks: None })
    }

    pub fn prepare(&mut self, her: &Her, width: u32, height: u32) -> Result<(), Error> {
        self.furnish(her);
        let skip = her.finest(width as f64, height as f64);
        let outfit = her.outfit();
        if self.wardrobe.as_ref().is_some_and(|w| w.outfit == outfit && w.skip <= skip) { return Ok(()); }
        self.wardrobe = None;
        let list = PartsList::read(&*self.files, outfit)?;
        let puppet = &her.puppet;
        let (mut pics, mut names, mut meshes, mut fixed, mut index) = (Vec::<Pic>::new(), HashMap::<String, usize>::new(), vec![], Vec::<[f32; 4]>::new(), Vec::<u16>::new());
        let mut pic = |n: &str| -> Option<usize> {
            if let Some(&i) = names.get(n) { return Some(i); }
            pics.push(Pic { info: list.parts.get(n)?.clone(), tex: None, shape: None, tried: false });
            names.insert(n.into(), pics.len() - 1);
            Some(pics.len() - 1)
        };
        for (n, p) in puppet.parts.iter().enumerate() {
            let Some(at) = pic(&p.n) else { continue };
            let info = &list.parts[&p.n];
            let look = if info.shape > 0 { look_of(p) } else { None };
            let ([ax, ay, bx, by], [x0, y0, x1, y1]) = (info.area, info.room);
            let (w, h, off) = (x1 - x0, y1 - y0, if p.on == On::Laptop { 212. } else { 0. });
            let (points, cells) = info.grid(p);
            let bound: Vec<Bound> = points.iter().map(|&[x, y]| puppet.bind(p, x, y)).collect();
            let casts = |t: &[u16]| !p.casts || t.iter().map(|&i| match bound[i as usize] { Bound::Arm([at, ..]) => at, _ => 0. }).fold(0., f64::max) > 8. * 1.45;
            let shadow = look.is_some_and(|l| l.1 > 0.);
            let only = |bit: u8| cells.iter().filter(move |c| c.1 & bit > 0).flat_map(|c| c.0.chunks_exact(3));
            let start = index.len() as u32;
            index.extend(only(1).flatten());
            let painted = index.len() as u32 - start;
            if shadow { index.extend(only(2).filter(|t| casts(t)).flatten()); }
            let shade = index.len() as u32 - start - painted;
            index.extend(only(4).flatten());
            let rim = index.len() as u32 - start - painted - shade;
            let first = fixed.len() as u32;
            fixed.extend(points.iter().map(|&[x, y]| {
                let drawn = if p.flip { FLIP - x } else { x } - p.dx;
                [((drawn - x0) / w) as f32, ((y - y0) / h) as f32, depth(p, x + off, y) as f32, if by == END { smooth((y - 900.) / (END - 900.)) as f32 } else { 0. }]
            }));
            let inside = matches!(p.eye, Some(Eye::Iris | Eye::Star | Eye::Shine));
            meshes.push(Mesh {
                n, pic: at, look, first, index: start, painted, shade, rim, bound, group: None,
                mask: if inside { pic(if p.side == Some(Side::L) { "whiteL" } else { "whiteR" }) } else if p.skin { pic("head") } else { None },
                kind: if p.n == "laptop" { 3. } else if p.arm.is_some() { 2. } else if look.is_some() && p.eye.is_none() { 1. } else { 0. },
                on_skin: p.skin || p.eye.is_some() || p.mouth || p.brow || ["head", "neck", "nose"].contains(&p.n.as_str()),
                own: if p.on == On::Laptop { 0. } else if p.on != On::Head || p.arm.is_some() || p.n == "head" { 0.25 } else { 1. },
                clip: if inside { 2. } else if matches!(p.eye, Some(Eye::White | Eye::Low)) { 1. } else { 0. },
                cut: [(ax - x0) / w, (ay - y0) / h, w / (bx - ax), h / (by - ay)].map(|v| v as f32), points,
            });
        }
        let all = |label, data: &[u8], usage| { let b = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: (data.len() as u64).next_multiple_of(4), usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }); self.queue.write_buffer(&b, 0, data); b };
        if index.len() % 2 > 0 { index.push(0); }
        let (points, fixed, index) = (fixed.len(), all("her points", bytemuck::cast_slice(&fixed), wgpu::BufferUsages::VERTEX), all("her meshes", bytemuck::cast_slice(&index), wgpu::BufferUsages::INDEX));
        let late = |f: &str| { let n = f.rsplit('/').next().unwrap_or(f); n.starts_with("arm") && !["armType", "armThink", "armOpenR"].iter().any(|a| n.starts_with(a)) };
        let first: Vec<usize> = (0..pics.len()).filter(|&i| !late(&pics[i].info.file)).collect();
        let mut w = Wardrobe { outfit, skip, pics, meshes, fixed, index, points };
        self.fetch(&mut w, &first);
        if first.iter().all(|&i| w.pics[i].tex.is_none()) { return Err(Error("her pictures are not there".into())); }
        self.wardrobe = Some(w);
        Ok(())
    }
    fn furnish(&mut self, her: &Her) {
        if her.in_her_room() && self.room.is_none() {
            let room = upload(&self.device, &self.queue, wgpu::TextureFormat::Rgba8Unorm, &[(ROOM[0], ROOM[1] * 2, effects::room())]);
            self.room = Some(self.bind(&room, &self.blank, &self.blank));
        }
    }
    fn fetch(&self, w: &mut Wardrobe, which: &[usize]) {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let (files, skip) = (&self.files, w.skip);
        for &i in which { w.pics[i].tried = true; }
        let pics = &w.pics;
        let (send, got) = std::sync::mpsc::sync_channel(2);
        let mut done = vec![];
        std::thread::scope(|s| {
            for _ in 0..which.len().min(4) {
                let (send, next) = (send.clone(), &next);
                s.spawn(move || while let Some(&i) = which.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let info = &pics[i].info;
                    let picture = files(&format!("{}.webp", info.file)).and_then(|b| unpack(&b));
                    let shape = if info.shape > 0 { files(&format!("{}.shape.webp", info.file)).and_then(|b| unpack(&b)) } else { None };
                    let shape = shape.map(|(w, h, p)| (w, h, p.chunks_exact(4).map(|p| p[2]).collect()));
                    if send.send((i, picture.map(|p| smaller(p, skip)), shape)).is_err() { break; }
                });
            }
            drop(send);
            for (i, picture, shape) in got {
                let shape = shape.map(|s| upload(&self.device, &self.queue, wgpu::TextureFormat::R8Unorm, &[s]));
                done.push((i, picture.map(|p| upload(&self.device, &self.queue, wgpu::TextureFormat::Rgba8Unorm, &p)), shape));
                self.queue.submit([]);
            }
        });
        for (i, tex, shape) in done { (w.pics[i].tex, w.pics[i].shape) = (tex, shape); }
        for m in &mut w.meshes { if m.group.is_none() { m.group = self.group(&w.pics, m); } }
    }
    fn group(&self, pics: &[Pic], m: &Mesh) -> Option<wgpu::BindGroup> {
        let mask = match m.mask { Some(i) => pics[i].tex.as_ref()?, None => &self.blank };
        Some(self.bind(pics[m.pic].tex.as_ref()?, mask, pics[m.pic].shape.as_ref().unwrap_or(&self.blank)))
    }
    fn bind(&self, tex: &wgpu::TextureView, mask: &wgpu::TextureView, shape: &wgpu::TextureView) -> wgpu::BindGroup {
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        use wgpu::BindingResource::*;
        self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("a picture of her"), layout: &self.pictures, entries: &[entry(0, TextureView(tex)), entry(1, TextureView(mask)), entry(2, TextureView(shape)), entry(3, Sampler(&self.sampler))] })
    }

    pub fn draw(&mut self, her: &Her, view: &wgpu::TextureView, width: u32, height: u32) {
        if width == 0 || height == 0 { return; }
        if std::mem::take(&mut self.soon) && self.wardrobe.as_ref().is_some_and(|w| w.outfit == her.outfit()) { self.furnish(her); }
        else if self.prepare(her, width, height).is_err() { return; }
        let mut scene = her.scene(width as f64, height as f64);
        self.fetch_cards(her, &scene);
        if scene.cards.iter().any(|c| self.cards.get(&(c.0.clone(), c.1)).is_none_or(|c| c.is_none())) { scene.cards.clear(); scene.her = true; }
        let mut w = self.wardrobe.take().expect("prepared above");
        let puppet = &her.puppet;
        let late: Vec<usize> = if scene.her { w.meshes.iter().filter(|m| !w.pics[m.pic].tried && puppet.visible(&puppet.parts[m.n])).map(|m| m.pic).collect() } else { vec![] };
        if !late.is_empty() { self.fetch(&mut w, &late); }
        let (points, ones, draws) = plan(&w, puppet, &scene, width as f32, height as f32);
        self.submit(&w, view, width, height, &points, &ones, &draws, &scene.cards);
        self.wardrobe = Some(w);
    }
    fn fetch_cards(&mut self, her: &Her, scene: &Scene) {
        let soon: Vec<(String, usize)> = her.soon().into_iter().flat_map(|(n, count)| (1..=count).map(move |i| (n.clone(), i))).collect();
        self.cards.retain(|k, _| soon.contains(k));
        let now = scene.cards.iter().map(|c| (c.0.clone(), c.1)).filter(|k| !self.cards.contains_key(k)).collect::<Vec<_>>();
        let next = soon.into_iter().find(|k| !self.cards.contains_key(k)).filter(|_| now.is_empty());
        for (n, i) in now.into_iter().chain(next) {
            let picture = (self.files)(&format!("{n}-{i}.webp")).and_then(|b| unpack(&b)).map(|p| upload(&self.device, &self.queue, wgpu::TextureFormat::Rgba8Unorm, &smaller(p, 0)));
            let group = picture.map(|p| self.bind(&p, &self.blank, &self.blank));
            self.cards.insert((n, i), group);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn submit(&mut self, w: &Wardrobe, view: &wgpu::TextureView, width: u32, height: u32, points: &[[f32; 4]], ones: &[One], draws: &[Draw], cards: &[Card]) {
        let (d, q) = (&self.device, &self.queue);
        let need = self.stride * ones.len() as u64;
        if self.one.0.size() < need { self.one = one_buffer(d, &self.ones, need.next_power_of_two()); }
        let mut bytes = vec![0; need as usize];
        for (to, one) in bytes.chunks_exact_mut(self.stride as usize).zip(ones) { to[..ONE as usize].copy_from_slice(bytemuck::bytes_of(one)); }
        q.write_buffer(&self.one.0, 0, &bytes);
        let size = ((w.points + 2 * 4 * CARD) * 16) as u64;
        if self.moving.as_ref().is_none_or(|b| b.size() < size) { self.moving = Some(d.create_buffer(&wgpu::BufferDescriptor { label: Some("her points now"), size, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })); }
        let moving = self.moving.as_ref().expect("made above");
        q.write_buffer(moving, 0, bytemuck::cast_slice(points));
        if self.stencil.as_ref().is_none_or(|s| (s.0, s.1) != (width, height)) {
            let t = d.create_texture(&wgpu::TextureDescriptor { label: Some("where her skin shows"), size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: STENCIL, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[], texture_binding_view_dimension: None });
            self.stencil = Some((width, height, t.create_view(&Default::default())));
        }
        let mut encoder = d.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("her"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: self.stencil.as_ref().map(|s| wgpu::RenderPassDepthStencilAttachment { view: &s.2, depth_ops: None, stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }) }),
                timestamp_writes: self.marks.as_ref().map(|query_set| wgpu::RenderPassTimestampWrites { query_set, beginning_of_pass_write_index: Some(0), end_of_pass_write_index: Some(1) }),
                ..Default::default()
            });
            pass.set_index_buffer(w.index.slice(..), wgpu::IndexFormat::Uint16);
            let nothing = w.meshes.iter().find_map(|m| m.group.as_ref());
            for r in draws {
                let group = match r.group { Group1::Mesh(i) => w.meshes[i].group.as_ref(), Group1::Card(i) => self.cards.get(&(cards[i].0.clone(), cards[i].1)).and_then(|c| c.as_ref()), Group1::Room => self.room.as_ref(), Group1::Nothing => nothing };
                let Some(group) = group else { continue };
                pass.set_pipeline(&self.pipes[r.ink as usize]);
                pass.set_bind_group(0, &self.one.1, &[(r.one as u64 * self.stride) as u32]);
                pass.set_bind_group(1, group, &[]);
                pass.set_stencil_reference(r.stencil);
                let part = |from: u32| from as u64 * 16..(from as u64 + r.now.len() as u64) * 16;
                match r.group {
                    Group1::Mesh(_) => { pass.set_vertex_buffer(0, moving.slice(part(r.now.start))); pass.set_vertex_buffer(1, w.fixed.slice(part(r.fixed))); pass.draw_indexed(r.index.clone(), 0, 0..1); }
                    Group1::Card(_) => { pass.set_vertex_buffer(0, moving.slice(part(r.now.start))); pass.set_vertex_buffer(1, moving.slice(part(r.fixed))); pass.draw(0..CARD as u32, 0..1); }
                    _ => pass.draw(0..3, 0..1),
                }
            }
        }
        q.submit([encoder.finish()]);
    }
}
fn one_buffer(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, size: u64) -> (wgpu::Buffer, wgpu::BindGroup) {
    let b = device.create_buffer(&wgpu::BufferDescriptor { label: Some("her draws"), size, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("her draws"), layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &b, offset: 0, size: wgpu::BufferSize::new(ONE) }) }] });
    (b, group)
}

fn plan(w: &Wardrobe, puppet: &Puppet, scene: &Scene, width: f32, height: f32) -> (Vec<[f32; 4]>, Vec<One>, Vec<Draw>) {
    let (s, light) = (scene.scale as f32, 1.);
    let [ax, ay] = scene.cam;
    let view = [2. * s / width, -2. * s / height, 2. * scene.x as f32 / width - 1., 1. - 2. * scene.y as f32 / height];
    let cam = [ax.cos(), ax.sin(), ay.cos(), ay.sin()].map(|v| v as f32);
    let up = smooth((puppet.laptop.x - 0.2) / 0.8) as f32;
    let turned = |own: f64| [(ax + puppet.warp.yaw * 0.24 * own).sin() * 0.9, (ay + puppet.warp.pitch * 0.2 * own).sin() * 0.9].map(|v| v as f32);
    let (mut points, mut ones, mut draws) = (Vec::<[f32; 4]>::with_capacity(w.points / 2), Vec::<One>::new(), Vec::<Draw>::new());
    let mut seen: Vec<(usize, &Mesh, Range<u32>)> = w.meshes.iter().enumerate().filter(|(_, m)| scene.her && m.group.is_some() && puppet.visible(&puppet.parts[m.n])).map(|(i, m)| (i, m, 0..0)).collect();
    let base = One { view, cut: [0., 0., 1., 1.], cam, push: [0., 0., light, 0.], area: [0.; 4], lid: [0.; 4], look: [0.; 4], neon: [0.; 4], eye: [0., 1., 0., 0.], foot: [0.; 4], status: four(scene.line, 1.), more: [1., light, up, 0.] };
    for (i, m, now) in &mut seen {
        let i = *i;
        let p = &puppet.parts[m.n];
        let from = points.len() as u32;
        points.extend(m.points.iter().zip(&m.bound).map(|(&[x, y], bound)| puppet.place(m.n, x, y, bound)));
        *now = from..points.len() as u32;
        let (from, side) = (m.index, m.look.map_or(0., |l| l.0));
        if m.shade > 0 {
            let far = if p.eye.is_some() { 1. / 3. } else { 1. };
            for skin in [0, 1] {
                ones.push(One { push: [PUSH[0] * far, PUSH[1] * far, light, 0.], look: [0., m.look.map_or(0., |l| l.1), skin as f32, 0.], ..base });
                draws.push(Draw { ink: Ink::Shadow, group: Group1::Mesh(i), now: now.clone(), fixed: m.first, index: from + m.painted..from + m.painted + m.shade, stencil: skin, one: ones.len() - 1 });
            }
        }
        let [tx, ty] = turned(m.own);
        let mut one = One { cut: m.cut, look: [side, 0., 0., 0.], foot: [0., 0., tx, ty], more: [puppet.alpha(p) as f32, light, up, m.kind], ..base };
        if let Some(mask) = m.mask { let [x0, y0, x1, y1] = w.pics[mask].info.area; one.area = [x0, y0, x1 - x0, y1 - y0].map(|v| v as f32); }
        if let (true, Some(side)) = (m.clip > 0., p.side) {
            let e = puppet.eye(side);
            one.lid = e.lid.map(|v| v as f32);
            one.eye = [e.cx as f32, e.hw as f32, m.clip, 0.];
            (one.foot[0], one.foot[1]) = (e.foot[0] as f32, e.foot[1] as f32);
        }
        ones.push(one);
        draws.push(Draw { ink: Ink::Paint, group: Group1::Mesh(i), now: now.clone(), fixed: m.first, index: from..from + m.painted, stencil: m.on_skin as u32, one: ones.len() - 1 });
    }
    for (i, (_, _, [x0, y0, x1, y1])) in scene.cards.iter().enumerate() {
        let (at, n) = (points.len() as u32, CARD as u32);
        let corners = [[0., 0.], [1., 0.], [0., 1.], [1., 0.], [1., 1.], [0., 1.]];
        points.extend(corners.map(|[u, v]| { let (x, y) = (mix(*x0, *x1, u) as f32, mix(*y0, *y1, v) as f32); [x, y, x, y] }));
        points.extend(corners.map(|[u, v]| [u as f32, v as f32, TRUE, 0.]));
        ones.push(One { cam: [1., 0., 1., 0.], ..base });
        draws.push(Draw { ink: Ink::Over, group: Group1::Card(i), now: at..at + n, fixed: at + n, index: 0..0, stencil: 0, one: ones.len() - 1 });
    }
    let dim = 1. - scene.behind.as_ref().map_or(0., |b| b.alpha);
    if let Some(sky) = scene.sky.as_ref().filter(|_| dim > 0.) {
        for (x, colour) in [(2.6, sky.edge), (-2.2, MAGENTA)] {
            for (i, m, now) in seen.iter().filter(|(_, m, _)| m.rim > 0) {
                ones.push(One { cut: m.cut, push: [x, -1., light, 0.], look: [dim, 0., 0., 0.], neon: four(colour, 1.), ..base });
                let from = m.index + m.painted + m.shade;
                draws.push(Draw { ink: Ink::Under, group: Group1::Mesh(*i), now: now.clone(), fixed: m.first, index: from..from + m.rim, stencil: 0, one: ones.len() - 1 });
            }
        }
    }
    let whole = |ink, group, one| Draw { ink, group, now: 0..0, fixed: 0, index: 0..0, stencil: 0, one };
    if let Some(Behind { number, alpha, t, at, unit, soft, low }) = scene.behind {
        let (_, kind, colours) = EFFECTS[number];
        ones.push(bytemuck::cast(EffectOne { colours: colours.map(|c| four(effects::rgb(c), 1.)), size: [width, height], at, unit, t, alpha, soft, low, kind, rest: [0.; 26] }));
        draws.push(whole(Ink::Effect, Group1::Nothing, ones.len() - 1));
    }
    if let Some(Sky { t, low, screens, sign, bars, .. }) = scene.sky {
        let pan = [0.03 * (puppet.warp.yaw + ax) as f32, -0.02 * (puppet.warp.pitch + ay) as f32];
        ones.push(bytemuck::cast(RoomOne { size: [width, height], pan, screens: four(screens, 1.), sign: four(sign, 0.), t, light, low, bars, rest: [0.; 32] }));
        draws.push(whole(Ink::Den, Group1::Room, ones.len() - 1));
    }
    (points, ones, draws)
}

type Pixels = (u32, u32, Vec<u8>);
fn unpack(file: &[u8]) -> Option<Pixels> {
    let mut d = image_webp::WebPDecoder::new(std::io::Cursor::new(file)).ok()?;
    let ((w, h), mut pixels) = (d.dimensions(), vec![0; d.output_buffer_size()?]);
    d.read_image(&mut pixels).ok()?;
    if !d.has_alpha() { pixels = pixels.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(); }
    Some((w, h, pixels))
}
fn smaller((w, h, mut pixels): Pixels, skip: u32) -> Vec<Pixels> {
    for p in pixels.chunks_exact_mut(4) { let a = p[3] as u32; for c in &mut p[..3] { *c = ((*c as u32 * a + 127) / 255) as u8; } }
    let mut all = vec![(w, h, pixels)];
    while let Some((w, h, from)) = all.last().filter(|l| l.0 > 1 || l.1 > 1) {
        let (w, h) = (*w as usize, *h as usize);
        let (w2, h2) = ((w / 2).max(1), (h / 2).max(1));
        let under = |n: usize, n2: usize| (0..n2).map(|i| {
            let long = n as f32 / n2 as f32;
            let (from, to) = (i as f32 * long, (i + 1) as f32 * long);
            let at = [0, 1, 2].map(|k| (from as usize + k).min(n - 1));
            let part = |k: usize| ((to.min((from as usize + k + 1) as f32) - from.max((from as usize + k) as f32)).max(0.) / long * 128. + 0.5) as u32;
            let (first, last) = (part(0), if n % 2 > 0 { part(2) } else { 0 });
            (at, [first, 128 - first - last, last])
        }).collect::<Vec<_>>();
        let (xs, ys) = (under(w, w2), under(h, h2));
        let mut to = Vec::with_capacity(w2 * h2 * 4);
        let mut row = vec![0u32; w * 4];
        for (y, v) in &ys {
            for (i, sum) in row.iter_mut().enumerate() { *sum = (0..3).map(|k| from[y[k] * w * 4 + i] as u32 * v[k]).sum(); }
            for (x, u) in &xs { for c in 0..4 { to.push((((0..3).map(|k| row[x[k] * 4 + c] * u[k]).sum::<u32>() + 8192) >> 14) as u8); } }
        }
        all.push((w2 as u32, h2 as u32, to));
    }
    let skip = (skip as usize).min(all.len() - 1);
    all.drain(..skip);
    all
}
fn upload(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat, levels: &[Pixels]) -> wgpu::TextureView {
    let size = |l: &Pixels| wgpu::Extent3d { width: l.0, height: l.1, depth_or_array_layers: 1 };
    let t = device.create_texture(&wgpu::TextureDescriptor { label: Some("a picture of her"), size: size(&levels[0]), mip_level_count: levels.len() as u32, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[], texture_binding_view_dimension: None });
    for (i, l) in levels.iter().enumerate() {
        let to = wgpu::TexelCopyTextureInfo { texture: &t, mip_level: i as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All };
        queue.write_texture(to, &l.2, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(l.2.len() as u32 / l.1), rows_per_image: None }, size(l));
    }
    t.create_view(&Default::default())
}
