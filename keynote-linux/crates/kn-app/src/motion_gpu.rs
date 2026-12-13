//! GPU-accelerated dynamic backgrounds (WGSL via `egui_wgpu::CallbackTrait`) with safe CPU fallback.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use eframe::egui_wgpu;
use eframe::wgpu;
use kn_model::motionbg::MotionBg;

static PIPELINE_READY: AtomicBool = AtomicBool::new(false);
static GPU_DISPATCH_COUNT: AtomicU64 = AtomicU64::new(0);

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MotionUniforms {
    pub meta0: [f32; 4],
    pub meta1: [f32; 4],
    pub shared0: [f32; 4],
    pub shared1: [f32; 4],
    pub shared2: [f32; 4],
    pub noise0: [f32; 4],
    pub noise1: [f32; 4],
    pub wave0: [f32; 4],
    pub wave1: [f32; 4],
    pub bg_color: [f32; 4],
    pub stops: [[f32; 4]; 16],
}

const CALIBRATION: &[(&str, f32)] = &[
    ("Rainbow", 2.833),
    ("Ocean Floor", 1.06),
    ("Neptune", 0.263),
    ("Snow Day", 0.224),
    ("Neon Splash", 0.432),
    ("Jade Cliffs", 0.843),
    ("Stormy Seas", 0.63),
    ("Poolside", 0.269),
    ("Nebula", 0.75),
    ("Black Smoke", 0.89),
    ("Lime Juice", 0.213),
    ("Solar Flare", 0.084),
    ("Sunset Dunes", 1.82),
    ("Morning Surf", 0.12),
    ("Lava Lamp", 0.563),
    ("Flamingo", 0.449),
    ("Cool Breeze", 0.09),
    ("Purple Vista", 0.561),
];

fn time_factor(bg: &MotionBg) -> f32 {
    if let Some((_, f)) = CALIBRATION.iter().find(|(n, _)| *n == bg.name) {
        return *f;
    }
    match bg.family.as_str() {
        "KNGradientTerrainBase" => 0.97,
        "KNGradientTerrainFlyover" => 0.63,
        "KNGradientDiffusionBase" => 0.3,
        "KNWavesBase" | "KNWavesSymmetrical" => 0.11,
        "KNGraphicSpheresBase" => 0.43,
        _ => 0.28,
    }
}

fn family_id(family: &str) -> f32 {
    match family {
        "KNGradientTerrainBase" => 1.0,
        "KNGradientTerrainFlyover" => 2.0,
        "KNGradientDiffusionBase" => 3.0,
        "KNWavesBase" => 4.0,
        "KNWavesSymmetrical" => 5.0,
        "KNGraphicSpheresBase" => 6.0,
        _ => 0.0,
    }
}

impl MotionUniforms {
    pub fn from_motion_bg(bg: &MotionBg, t: f32, w: u32, h: u32, is_srgb_target: bool) -> Self {
        let (w, h) = (w.max(2), h.max(2));
        let n = |k: &str, d: f64| bg.num(k, d) as f32;
        let mut stops_vec: Vec<(f32, [f32; 3])> = bg.colors.iter().map(|(f, c)| (*f, [c.r, c.g, c.b])).collect();
        if stops_vec.is_empty() {
            stops_vec = vec![(0.0, [0.2, 0.3, 0.8]), (1.0, [0.9, 0.3, 0.6])];
        }
        stops_vec.sort_by(|a, b| a.0.total_cmp(&b.0));
        let stop_count = stops_vec.len().min(16);
        let mut stops = [[0.0f32; 4]; 16];
        for (i, (frac, rgb)) in stops_vec.into_iter().take(16).enumerate() {
            stops[i] = [rgb[0], rgb[1], rgb[2], frac];
        }
        let bg_c = bg.background_color.map(|c| [c.r, c.g, c.b, 1.0]).unwrap_or([0.0, 0.0, 0.0, 1.0]);
        let sat = n("saturation", 1.0) * n("color_saturation", 1.0).max(0.0).sqrt();
        let gamma = n("gamma", 1.0) * n("color_gamma", 1.0);
        let noise_scale = n("noise_scale_horizontal", n("noise_scale", 1.0) as f64);
        MotionUniforms {
            meta0: [family_id(&bg.family), t * time_factor(bg), t, w as f32 / h as f32],
            meta1: [w as f32, h as f32, stop_count as f32, if is_srgb_target { 1.0 } else { 0.0 }],
            shared0: [n("speed", 50.0), n("scale", 1.0), n("angle", 45.0).to_radians(), n("contrast", 1.0)],
            shared1: [n("brightness", 0.0), sat, gamma, n("grain_intensity", 0.3)],
            shared2: [n("grain_speed", 1.0), n("color_palette_offset", 0.0), n("noise_amplitude", 2.0), n("noise_octaves", 3.0).clamp(1.0, 6.0)],
            noise0: [noise_scale, n("noise_speed", 1.0), n("noise_movement", 0.0), n("fog_distance", 1.0)],
            noise1: [n("fog_power", 6.0), n("zoom", 50.0), n("density", 3.0), n("amplitude", 1.0)],
            wave0: [n("envelope", 0.5), n("y_offset", 0.0), n("blur", 0.5), n("motion_background_opacity", 0.3)],
            wave1: [n("offset", 1.0), if bg.blend_mode.as_deref() == Some("Multiply") { 1.0 } else { 0.0 }, 0.0, 0.0],
            bg_color: bg_c,
            stops,
        }
    }
}

struct MotionGpuPipeline {
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    is_srgb_target: bool,
}

impl MotionGpuPipeline {
    fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("keydeck-motion-bg-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/motion_bg.wgsl").into()),
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("keydeck-motion-bg-uniforms"),
            size: std::mem::size_of::<MotionUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("keydeck-motion-bg-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("keydeck-motion-bg-bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("keydeck-motion-bg-layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("keydeck-motion-bg-pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        MotionGpuPipeline {
            pipeline,
            uniform_buf,
            bind_group,
            is_srgb_target: target_format.is_srgb(),
        }
    }
}

pub fn init(rs: &egui_wgpu::RenderState) {
    let pipe = MotionGpuPipeline::new(&rs.device, rs.target_format);
    rs.renderer.write().callback_resources.insert(pipe);
    PIPELINE_READY.store(true, Ordering::Relaxed);
}

pub fn is_ready() -> bool {
    PIPELINE_READY.load(Ordering::Relaxed)
}

pub fn should_use_gpu(setting_enabled: bool, is_lite: bool, pipeline_ready: bool) -> bool {
    setting_enabled && !is_lite && pipeline_ready
}

#[allow(dead_code)]
pub fn gpu_dispatch_count() -> u64 {
    GPU_DISPATCH_COUNT.load(Ordering::Relaxed)
}

struct MotionBgCallback {
    bg: MotionBg,
    t: f32,
    w: u32,
    h: u32,
}

impl egui_wgpu::CallbackTrait for MotionBgCallback {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &egui_wgpu::ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(pipe) = callback_resources.get::<MotionGpuPipeline>() {
            let uniforms = MotionUniforms::from_motion_bg(&self.bg, self.t, self.w, self.h, pipe.is_srgb_target);
            queue.write_buffer(&pipe.uniform_buf, 0, bytemuck::bytes_of(&uniforms));
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(pipe) = callback_resources.get::<MotionGpuPipeline>() {
            render_pass.set_pipeline(&pipe.pipeline);
            render_pass.set_bind_group(0, &pipe.bind_group, &[]);
            render_pass.draw(0..3, 0..1);
        }
    }
}

pub fn paint(painter: &egui::Painter, rect: egui::Rect, bg: &MotionBg, t: f32, w: u32, h: u32, enabled: bool) -> bool {
    if !should_use_gpu(enabled, kn_ui::lite::on(), is_ready()) {
        return false;
    }
    GPU_DISPATCH_COUNT.fetch_add(1, Ordering::Relaxed);
    painter.add(egui_wgpu::Callback::new_paint_callback(rect, MotionBgCallback { bg: bg.clone(), t, w, h }));
    true
}

#[cfg(test)]
fn render_headless_for_test(bg: &MotionBg, t: f32, w: u32, h: u32) -> Result<Vec<u8>, String> {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .or_else(|_| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: true,
            apply_limit_buckets: false,
        }))
    })
    .map_err(|e| format!("no wgpu adapter: {e}"))?;

    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        .map_err(|e| format!("request_device: {e}"))?;

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let pipe = MotionGpuPipeline::new(&device, format);
    let uniforms = MotionUniforms::from_motion_bg(bg, t, w, h, false);
    queue.write_buffer(&pipe.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("headless-motion-tex"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());

    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let unpadded_bpr = w * 4;
    let padded_bpr = unpadded_bpr.div_ceil(align) * align;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("headless-staging"),
        size: (padded_bpr * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("headless-rpass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rpass.set_pipeline(&pipe.pipeline);
        rpass.set_bind_group(0, &pipe.bind_group, &[]);
        rpass.draw(0..3, 0..1);
    }
    encoder.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded_bpr), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit(Some(encoder.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| format!("map_async: {e}"))?;

    let data = slice.get_mapped_range().map_err(|e| format!("mapped_range: {e}"))?;
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h as usize {
        let start = row * padded_bpr as usize;
        out.extend_from_slice(&data[start..start + unpadded_bpr as usize]);
    }
    drop(data);
    staging.unmap();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kn_model::Color;
    use std::collections::BTreeMap;

    pub(super) fn make_bg(family: &str, name: &str) -> MotionBg {
        let mut nums = BTreeMap::new();
        nums.insert("grain_intensity", 0.0);
        MotionBg {
            style: 1,
            name: name.into(),
            family: family.into(),
            colors: vec![
                (0.0, Color { r: 0.1, g: 0.2, b: 0.7, a: 1.0 }),
                (0.5, Color { r: 0.2, g: 0.8, b: 0.6, a: 1.0 }),
                (1.0, Color { r: 0.9, g: 0.3, b: 0.4, a: 1.0 }),
            ],
            nums,
            flags: BTreeMap::new(),
            background_color: Some(Color { r: 0.05, g: 0.07, b: 0.12, a: 1.0 }),
            blend_mode: None,
            poster: None,
        }
    }

    pub(super) fn assert_parity(bg: &MotionBg, label: &str) {
        let (w, h) = (160, 90);
        for t in [0.0f32, 2.5f32] {
            let cpu = kn_render::motion::render(bg, t, w, h);
            let gpu = render_headless_for_test(bg, t, w, h).expect("headless wgpu render");
            assert_eq!(cpu.len(), gpu.len());
            let mut sum_abs = 0u64;
            let mut diffs = Vec::with_capacity(cpu.len() / 4 * 3);
            for (c, g) in cpu.chunks_exact(4).zip(gpu.chunks_exact(4)) {
                for ch in 0..3 {
                    let d = c[ch].abs_diff(g[ch]);
                    sum_abs += d as u64;
                    diffs.push(d);
                }
            }
            diffs.sort_unstable();
            let mae = sum_abs as f64 / diffs.len() as f64;
            let p99 = diffs[(diffs.len() * 99) / 100];
            println!("[PARITY] {label} t={t}: MAE={mae:.3}/255, p99={p99}/255");
            assert!(mae <= 2.0, "{label} t={t} MAE {mae:.3} > 2.0");
            assert!(p99 <= 5, "{label} t={t} p99 {p99} > 5");
        }
    }

    #[test]
    fn motion_uniforms_size_is_16_byte_aligned() {
        assert_eq!(std::mem::size_of::<MotionUniforms>() % 16, 0);
    }

    #[test]
    fn motion_gpu_parity_basic() {
        assert_parity(&make_bg("KNGradientLinearBase", "Rainbow"), "Linear");
        assert_parity(&make_bg("KNGradientDiffusionBase", "Neon Splash"), "Diffusion");
        assert_parity(&make_bg("KNGraphicSpheresBase", "Lava Lamp"), "Spheres");
    }

    #[test]
    fn motion_gpu_parity_columns() {
        let mut terrain_broad = make_bg("KNGradientTerrainBase", "Nebula");
        terrain_broad.nums.insert("noise_scale", 0.3);
        assert_parity(&terrain_broad, "TerrainBroad");

        let mut terrain_ridges = make_bg("KNGradientTerrainBase", "Jade Cliffs");
        terrain_ridges.nums.insert("noise_scale", 4.0);
        assert_parity(&terrain_ridges, "TerrainRidges");

        assert_parity(&make_bg("KNGradientTerrainFlyover", "Stormy Seas"), "Flyover");
        assert_parity(&make_bg("KNWavesBase", "Ocean Floor"), "Waves");
        assert_parity(&make_bg("KNWavesSymmetrical", "Cool Breeze"), "WavesSym");
    }

    #[test]
    fn motion_gpu_fallback_policy() {
        assert!(should_use_gpu(true, false, true));
        assert!(!should_use_gpu(false, false, true));
        assert!(!should_use_gpu(true, true, true));
        assert!(!should_use_gpu(true, false, false));
    }
}
