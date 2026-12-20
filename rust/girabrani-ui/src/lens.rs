//! Liquid Rune's single-surface pass adapted to Rune's native GPU backends.
//! https://github.com/theatlasteam/liquidrune/tree/95878114fd456a53d727f09cd45b8d2efcfcadc6
//! MIT, see ../LiquidRune-LICENSE.txt.
use rune::compose::{CacheTrim, DeviceKey, EffectCompositor, PaintFrame};
use rune::gpu;
use rune::render::{CLIP_WGSL, EffectSite};

pub(super) const DOCK: u32 = 1;
pub(super) const SURFACE: u32 = 2;
const SEEK: u32 = 3;

pub(super) fn overlay(element: rune::El) -> rune::El {
    element
        .transition(rune::Transition::none())
        .effect(DOCK)
        .effect_backdrop(true)
        .effect_backdrop_bounded(true)
        .effect_bleed(6.)
        .effect_fallback(rune::Color::TRANSPARENT)
}

pub(super) fn surface(element: rune::El, dark: bool, radius: f32) -> rune::El {
    overlay(element)
        .effect(SURFACE)
        .effect_bleed(24.)
        .effect_data([if dark { -1. } else { 1. }, radius, 0., 0.])
        .effect_fallback(rune::Color::WHITE.alpha(0.12))
}

pub(super) fn thumb(element: rune::El) -> rune::El {
    overlay(element)
        .effect(SEEK)
        .effect_bleed(10.)
        .effect_fallback(rune::Color::WHITE)
}

// One uniform per simultaneous lens. Several surfaces share the SURFACE mark,
// so a buffer keyed by mark would make earlier draws use the last rectangle.
type Uniform = [[f32; 4]; 6];

struct Renderer {
    layout: gpu::BindGroupLayout,
    pipeline: gpu::RenderPipeline,
    sampler: gpu::Sampler,
    uniforms: Vec<gpu::Buffer>,
}

impl Renderer {
    fn new(device: &gpu::Device, format: gpu::TextureFormat) -> Self {
        gpu::register_wgsl_compiler();
        let shader = device.create_shader_module(gpu::ShaderModuleDescriptor {
            label: Some("Snell liquid glass"),
            source: gpu::ShaderSource::Wgsl(
                format!("{CLIP_WGSL}\n{}", include_str!("glass.wgsl")).into(),
            ),
        });
        let entry = |binding, visibility, ty| gpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let buffer = |ty| gpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let layout = device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
            label: Some("glass layout"),
            entries: &[
                entry(
                    0,
                    gpu::ShaderStages::VERTEX_FRAGMENT,
                    buffer(gpu::BufferBindingType::Uniform),
                ),
                entry(
                    1,
                    gpu::ShaderStages::FRAGMENT,
                    gpu::BindingType::Texture {
                        sample_type: gpu::TextureSampleType::Float { filterable: true },
                        view_dimension: gpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    gpu::ShaderStages::FRAGMENT,
                    gpu::BindingType::Sampler(gpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
            label: Some("glass pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let sampler = device.create_sampler(&gpu::SamplerDescriptor {
            label: Some("clamped glass backdrop"),
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            ..Default::default()
        });
        let pipeline = device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
            label: Some("refractive glass pass"),
            layout: Some(&pipeline_layout),
            vertex: gpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: gpu::PrimitiveState {
                topology: gpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(gpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(gpu::ColorTargetState {
                    format,
                    blend: Some(gpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: gpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            layout,
            pipeline,
            sampler,
            uniforms: Vec::new(),
        }
    }

    fn draw(
        &mut self,
        device: &gpu::Device,
        queue: &gpu::Queue,
        pass: &mut gpu::RenderPass<'_>,
        site: &EffectSite<'_>,
        index: usize,
    ) {
        let Some(backdrop) = site.backdrop else {
            return;
        };
        if index == self.uniforms.len() {
            self.uniforms
                .push(device.create_buffer(&gpu::BufferDescriptor {
                    label: Some("Girabrani glass geometry"),
                    size: size_of::<Uniform>() as u64,
                    usage: gpu::BufferUsages::UNIFORM | gpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
        }
        let buffer = &self.uniforms[index];
        let [_, _, w, h] = site.instance.rect;
        let radius = w.min(h) / 2.;
        // Radius, bezel width, optical thickness and specular intensity, in device space.
        let optics = match site.mark {
            SURFACE => [
                radius.min(site.data[1] * site.scale),
                radius.min(22. * site.scale),
                (radius * 1.25).min(40. * site.scale),
                0.20,
            ],
            DOCK => [radius, 9. * site.scale, 10. * site.scale, 0.58],
            _ => [radius, radius * 0.9, radius, 0.62],
        };
        let data: Uniform = [
            site.instance.rect,
            site.instance.clip,
            site.instance.fade.map(f32::from_bits),
            [
                site.size[0] as f32,
                site.size[1] as f32,
                site.scale,
                f32::from(site.srgb_blend),
            ],
            optics,
            [
                site.fade_stops[0],
                site.fade_stops[1],
                site.data[0],
                site.opacity,
            ],
        ];
        let bytes = data.map(|v| v.map(f32::to_ne_bytes));
        queue.write_buffer(buffer, 0, bytes.as_flattened().as_flattened());
        let group = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("Girabrani glass backdrop"),
            layout: &self.layout,
            entries: &[
                gpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                },
                gpu::BindGroupEntry {
                    binding: 1,
                    resource: gpu::BindingResource::TextureView(backdrop),
                },
                gpu::BindGroupEntry {
                    binding: 2,
                    resource: gpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..4, 0..1);
    }
}

#[derive(Default)]
pub(super) struct Glass {
    key: Option<(DeviceKey, gpu::TextureFormat)>,
    renderer: Option<Renderer>,
    active: bool,
}

impl EffectCompositor for Glass {
    fn render(&mut self, frame: &mut PaintFrame<'_>) {
        self.active = false;
        if !frame
            .effect_slots()
            .any(|slot| matches!(slot.mark, DOCK | SURFACE | SEEK))
        {
            frame.draw_ui();
            return;
        }
        let device = frame.device;
        let key = (frame.device_key(), frame.format);
        if self.key != Some(key) {
            self.key = Some(key);
            self.renderer = None;
            if frame.adapter().is_some()
                && device.limits().max_uniform_buffer_binding_size >= size_of::<Uniform>() as u64
            {
                let (renderer, errors) =
                    gpu::health::with_error_scopes(device, || Renderer::new(device, frame.format));
                if let Some(error) = errors.validation.or(errors.internal).or(errors.memory) {
                    eprintln!("Girabrani glass unavailable: {error}");
                } else {
                    self.renderer = Some(renderer);
                }
            }
        }
        let Some(renderer) = &mut self.renderer else {
            frame.draw_ui();
            return;
        };
        self.active = true;
        let clear = frame.clear_color();
        frame.prepare_ui();
        let mut index = 0;
        let queue = frame.queue;
        frame
            .ui
            .draw_with(frame.encoder, frame.target, clear, &mut |pass, site| {
                // Isolated layers have no access to the window backdrop.
                if !site.in_layer
                    && site.format == key.1
                    && matches!(site.mark, DOCK | SURFACE | SEEK)
                    && site.backdrop.is_some()
                {
                    renderer.draw(device, queue, pass, site, index);
                    index += 1;
                }
            });
    }

    fn supports_cpu(&self) -> bool {
        true
    }
    fn draws_own(&self) -> bool {
        self.active
    }
    fn partial_frames(&self) -> bool {
        true
    }

    fn release_gpu(&mut self) {
        self.key = None;
        self.renderer = None;
    }

    fn trim_caches(&mut self, trim: CacheTrim) -> bool {
        if matches!(trim, CacheTrim::Active) {
            return false;
        }
        self.key = None;
        self.renderer.take().is_some()
    }
}
