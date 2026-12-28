use crate::{Huey, Pose};
use rune::{
    compose::{Compositor, DeviceKey, Frame},
    wgpu as gpu,
};

struct Resources {
    key: DeviceKey,
    format: gpu::TextureFormat,
    pipe: gpu::RenderPipeline,
    group: gpu::BindGroup,
    uniforms: gpu::Buffer,
}

#[cfg(target_arch = "wasm32")]
fn web_asset(name: &str) -> Option<Vec<u8>> {
    use wasm_bindgen::JsCast;
    let assets = js_sys::Reflect::get(&js_sys::global(), &"__hueyAssets".into()).ok()?;
    let value = js_sys::Reflect::get(&assets, &name.into()).ok()?;
    let array = value.dyn_into::<js_sys::Uint8Array>().ok()?;
    Some(array.to_vec())
}

fn fallback_texture(f: &Frame<'_, Huey>, label: &str) -> gpu::TextureView {
    upload(f, label, (1, 1), 1, &[0, 0, 0, 0])
}

fn mip_chain_bytes(mut w: u32, mut h: u32, levels: u32) -> usize {
    let mut total = 0usize;
    for _ in 0..levels {
        total = total.saturating_add((w as usize).saturating_mul(h as usize).saturating_mul(4));
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    total
}

// Premultiply before filtering so the transparent texels never bleed onto the skin.
// Build the small mip chain once per device to keep scales stable in motion.
fn surface(f: &Frame<'_, Huey>) -> gpu::TextureView {
    #[cfg(not(target_arch = "wasm32"))]
    let decoded = rune::image::png_rgba8(include_bytes!("../assets/huey.png"));
    #[cfg(target_arch = "wasm32")]
    let decoded = web_asset("huey")
        .ok_or_else(|| rune::image::ImageError("missing preloaded huey.png".into()))
        .and_then(|raw| rune::image::png_rgba8(&raw));
    let img = match decoded {
        Ok(img) => img,
        Err(e) => {
            eprintln!("Could not decode Huey texture: {e:?}");
            return fallback_texture(f, "Huey pigment fallback");
        }
    };
    let size = img.dimensions();
    let (mut w, mut h) = size;
    let mut bytes = img.into_raw();
    for px in bytes.as_chunks_mut::<4>().0 {
        let a = px[3] as u16;
        for c in &mut px[..3] {
            *c = ((*c as u16 * a + 127) / 255) as u8;
        }
    }
    const LEVELS: u32 = 5;
    let total = mip_chain_bytes(w, h, LEVELS);
    bytes.reserve(total.saturating_sub(bytes.len()));
    for _ in 1..LEVELS {
        let start = bytes.len() - (w * h * 4) as usize;
        let stride = w as usize * 4;
        for y in 0..h / 2 {
            for x in 0..w / 2 {
                let at = start + ((2 * y * w + 2 * x) * 4) as usize;
                for k in 0..4 {
                    let v = |d: usize| bytes[at + k + d] as u16;
                    bytes.push(((v(0) + v(4) + v(stride) + v(stride + 4) + 2) / 4) as u8);
                }
            }
        }
        w /= 2;
        h /= 2;
    }
    upload(f, "Huey pigment", size, LEVELS, &bytes)
}

fn glasshouse(f: &Frame<'_, Huey>) -> gpu::TextureView {
    #[cfg(not(target_arch = "wasm32"))]
    let decoded = rune::image::png_rgba8(include_bytes!("../web/glasshouse.png"));
    #[cfg(target_arch = "wasm32")]
    let decoded = web_asset("glasshouse")
        .ok_or_else(|| rune::image::ImageError("missing preloaded glasshouse.png".into()))
        .and_then(|raw| rune::image::png_rgba8(&raw));
    match decoded {
        Ok(image) => upload(f, "Glasshouse", image.dimensions(), 1, image.as_raw()),
        Err(e) => {
            eprintln!("Could not decode Glasshouse plate: {e:?}");
            fallback_texture(f, "Glasshouse fallback")
        }
    }
}

fn upload(
    f: &Frame<'_, Huey>,
    label: &str,
    (width, height): (u32, u32),
    levels: u32,
    mut pixels: &[u8],
) -> gpu::TextureView {
    let mut size = gpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = f.device.create_texture(&gpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: levels,
        sample_count: 1,
        dimension: gpu::TextureDimension::D2,
        format: gpu::TextureFormat::Rgba8Unorm,
        usage: gpu::TextureUsages::TEXTURE_BINDING | gpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for mip_level in 0..levels {
        let stride = size.width * 4;
        let (level, rest) = pixels.split_at((stride * size.height) as usize);
        f.queue.write_texture(
            gpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level,
                origin: gpu::Origin3d::ZERO,
                aspect: gpu::TextureAspect::All,
            },
            level,
            gpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: Some(size.height),
            },
            size,
        );
        pixels = rest;
        size.width /= 2;
        size.height /= 2;
    }
    debug_assert!(pixels.is_empty());
    texture.create_view(&Default::default())
}

impl Resources {
    fn new(f: &Frame<'_, Huey>) -> Self {
        let uniforms = f.device.create_buffer(&gpu::BufferDescriptor {
            label: Some("Pose"),
            size: std::mem::size_of::<crate::motion::Uniforms>() as u64,
            usage: gpu::BufferUsages::UNIFORM | gpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shader = f.device.create_shader_module(gpu::ShaderModuleDescriptor {
            label: Some("Chameleon"),
            source: gpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("rig.wgsl"),
                    include_str!("skin.wgsl"),
                    include_str!("glass.wgsl"),
                    include_str!("studio.wgsl")
                )
                .into(),
            ),
        });
        // Metal needs an explicit layout for both the rig and fragment shaders.
        let texture = |binding| gpu::BindGroupLayoutEntry {
            binding,
            visibility: gpu::ShaderStages::FRAGMENT,
            ty: gpu::BindingType::Texture {
                sample_type: gpu::TextureSampleType::Float { filterable: true },
                view_dimension: gpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let bindings = f
            .device
            .create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
                label: Some("Skin"),
                entries: &[
                    gpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: gpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: gpu::BindingType::Buffer {
                            ty: gpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    texture(1),
                    gpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: gpu::ShaderStages::FRAGMENT,
                        ty: gpu::BindingType::Sampler(gpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    texture(3),
                ],
            });
        let layout = f
            .device
            .create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
                label: Some("Chameleon"),
                bind_group_layouts: &[Some(&bindings)],
                immediate_size: 0,
            });
        let pipe = f
            .device
            .create_render_pipeline(&gpu::RenderPipelineDescriptor {
                label: Some("Huey"),
                layout: Some(&layout),
                vertex: gpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(gpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs"),
                    targets: &[Some(gpu::ColorTargetState {
                        format: f.format,
                        blend: Some(gpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: gpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });
        let tex = surface(f);
        // Keep the Mac overlay free of extra texture allocations.
        let plate = (f.rt.state.mode == crate::Mode::Glass).then(|| glasshouse(f));
        let sampler = f.device.create_sampler(&gpu::SamplerDescriptor {
            min_filter: gpu::FilterMode::Linear,
            mag_filter: gpu::FilterMode::Linear,
            mipmap_filter: gpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let group = f.device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("Skin"),
            layout: &bindings,
            entries: &[
                gpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                gpu::BindGroupEntry {
                    binding: 1,
                    resource: gpu::BindingResource::TextureView(&tex),
                },
                gpu::BindGroupEntry {
                    binding: 2,
                    resource: gpu::BindingResource::Sampler(&sampler),
                },
                gpu::BindGroupEntry {
                    binding: 3,
                    resource: gpu::BindingResource::TextureView(plate.as_ref().unwrap_or(&tex)),
                },
            ],
        });
        Self {
            key: f.device_key(),
            format: f.format,
            pipe,
            group,
            uniforms,
        }
    }
}
#[derive(Default)]
pub struct Scene {
    gpu: Option<Resources>,
    pose: Pose,
    moving: bool,
}
impl Compositor<Huey> for Scene {
    fn animating(&self) -> bool {
        self.moving
    }
    fn release_gpu(&mut self) {
        self.gpu = None;
    }
    fn render(&mut self, f: &mut Frame<'_, Huey>) {
        if self
            .gpu
            .as_ref()
            .is_some_and(|r| r.key != f.device_key() || r.format != f.format)
        {
            self.gpu = None;
        }
        if self.gpu.is_none() {
            // Exercise the real copy callback in an isolated recording.
            #[cfg(not(target_arch = "wasm32"))]
            if f.rt.state.mode == crate::Mode::Glass && rune::is_headless() {
                f.rt.use_clipboard(&rune::clipboard::memory());
            }
        }
        let r = self.gpu.get_or_insert_with(|| Resources::new(f));
        let (w, h) = f.rt.window_viewport();
        let linear = f.format.is_srgb()
            || matches!(
                f.format,
                gpu::TextureFormat::Rgba16Float | gpu::TextureFormat::Rgba32Float
            );
        let s = &f.rt.state;
        let params = self.pose.frame(
            s,
            w,
            h,
            (f.dt as f32).clamp(0.001, 0.1),
            linear,
            f.rt.system_reduced_motion(),
        );
        self.moving = self.pose.animating(s);
        f.queue
            .write_buffer(&r.uniforms, 0, bytemuck::bytes_of(&params));
        let ui = f.ui.prepare_lists(
            f.device,
            f.queue,
            &mut f.rt.text.atlas,
            &[&f.rt.instances],
            f.size,
        );
        f.ui.encode_layers(f.encoder);
        let mut pass = f.encoder.begin_render_pass(&gpu::RenderPassDescriptor {
            label: Some("Huey"),
            color_attachments: &[Some(gpu::RenderPassColorAttachment {
                view: f.target,
                depth_slice: None,
                resolve_target: None,
                ops: gpu::Operations {
                    load: gpu::LoadOp::Clear(gpu::Color::TRANSPARENT),
                    store: gpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&r.pipe);
        pass.set_bind_group(0, &r.group, &[]);
        if s.mode != crate::Mode::Desktop {
            pass.draw(0..6, 0..1);
        }
        pass.draw(0..6, 1..2); // contact shadows
        if params[4][1] > 0. {
            pass.draw(0..6 * 48 * 12, 2..3);
        } // inside the mouth
        pass.draw(0..6 * 128 * 32, 3..5); // skin above / below jawline
        if params[5][2] > 0. || params[15][3] > 0. {
            pass.draw(0..6 * 144 * 12, 5..6);
        }
        f.ui.draw_range(&mut pass, f.format, ui[0].clone());
    }
}
