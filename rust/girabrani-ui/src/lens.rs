//! Draws Girabrani's glass (`glass.wgsl`) into Rune's effect slots.
use crate::optics::{self, Material, Table};
use rune::compose::{CacheTrim, DeviceKey, EffectCompositor, PaintFrame};
use rune::render::{CLIP_WGSL, EffectPhase, EffectSite};
use rune::{Color, El, gpu};

pub(super) const DOCK: u32 = 1;
pub(super) const SURFACE: u32 = 2;
const SEEK: u32 = 3;
pub(super) const BUBBLE: u32 = 4;
pub(super) const TABS: u32 = 5;
pub(super) const TAB_LENS: u32 = 6;
pub(super) const FROST: u32 = 7;

/// Platforms using the inline Liquid Glass lens for touch controls.
pub(super) const INLINE_CONTROLS: bool = !cfg!(any(target_os = "ios", target_env = "ohos"));

/// Room around a surface for its shadow and for the light it picks up.
const BLEED: f32 = 48.;
const BUBBLE_BLEED: f32 = 20.;
// The tab lens reflects pixels inside its bounds. Only its shadow spills out.
const TAB_LENS_BLEED: f32 = 2.;

// Draw the tint and rim of inline controls without copying the backdrop.
pub(super) fn tinted(base: El, radius: f32, tone: Color) -> El {
    let dark = tone.luminance() < 0.35;
    let shine = if dark { 0.025 } else { 0.12 };
    base.radius(radius)
        .gradient(tone.mix(Color::WHITE, shine), tone)
        .border_gradient(
            1.,
            Color::WHITE.alpha(if dark { 0.34 } else { 0.76 }),
            Color::WHITE.alpha(0.07),
        )
}

pub(super) fn button(base: El, radius: f32, dark: bool) -> El {
    let fallback = if dark { 0x343434 } else { 0xf9f9f9 };
    joined(base.radius(radius), dark, 1, (0., 0.))
        .effect_fallback(Color::srgb(fallback).alpha(0.86))
}

pub(super) fn overlay(element: rune::El) -> rune::El {
    element
        .transition(rune::Transition::none())
        .effect(DOCK)
        .effect_backdrop(true)
        .effect_backdrop_bounded(true)
        .effect_bleed(12.)
        .effect_fallback(rune::Color::TRANSPARENT)
}

/// A fixed capture area keeps the texture stable as the two rows fold into one.
pub(super) fn dock_frost(dock: El, dark: bool, blur_scale: f32, reuse: bool, extra: f32) -> El {
    // Settings owns its dock so it remains reachable inside the modal.
    // On reparenting, a group fade would sample an empty offscreen layer.
    dock.mount_whole()
        .transition(rune::Transition::none())
        .effect(FROST)
        .effect_backdrop(!reuse)
        .effect_backdrop_bounded(true)
        .effect_bleed(12. + extra)
        .effect_data([if dark { -1. } else { 1. }, 0., 0., 1.25 * blur_scale])
        .effect_fallback(Color::TRANSPARENT)
}

/// The mini player has zero tab stops, detached buttons have one.
pub(super) fn strip(
    element: El,
    dark: bool,
    density: f32,
    blur_scale: f32,
    count: f32,
    shared_frost: bool,
) -> El {
    // Without refraction or blur, artwork and labels below the controls
    // remain sharp. Keep the software fallback legible even on busy covers.
    let ground = Color::srgb(if dark { 0x303036 } else { 0xffffff });
    // Keep a single surface. An animated backing fill would still cover
    // the page when the first live frame is captured after a long drag.
    overlay(element)
        .effect(TABS)
        .effect_backdrop(!shared_frost)
        .effect_data([if dark { -1. } else { 1. }, count, density, blur_scale])
        .effect_fallback(ground.alpha(0.90 + 0.10 * density))
}

pub(super) const TAB_SHELL_SCALE: f32 = 1.02;
pub(super) const TAB_LENS_SCALE: f32 = 1.24;
const TAB_LENS_WIDTH: f32 = 1.14;

// Rune includes both transforms in the effect's pixels per point.
// Dividing its rectangle by that scale would cancel the animation.
pub(super) fn tab_lift(effect_scale: f32, display_scale: f32) -> f32 {
    ((effect_scale / display_scale - 1.) / (TAB_SHELL_SCALE * TAB_LENS_SCALE - 1.)).clamp(0., 1.)
}

pub(super) enum TabColor {
    Ink(Color),
    Glass(Color),
}

pub(super) fn tab_lens(element: El, dark: bool, color: TabColor) -> El {
    // The sign selects the theme. The magnitude tells tab_glass which
    // side of the ink mask receives the accent.
    let (tone, accent) = match color {
        TabColor::Ink(color) => (1., color),
        TabColor::Glass(color) => (2., color),
    };
    let [r, g, b, _] = accent.premul_srgb(1.);
    overlay(element)
        .effect(TAB_LENS)
        .effect_bleed(TAB_LENS_BLEED)
        .effect_data([if dark { -tone } else { tone }, r, g, b])
}

impl crate::Layout {
    pub(crate) fn inline_lenses(self) -> bool {
        self.glass && self.inline_controls
    }

    pub(crate) fn inline_buttons(self) -> bool {
        self.inline_lenses() && !self.metal
    }

    pub(crate) fn button_face(self, base: El, radius: f32) -> El {
        // Over artwork the foreground can be light even in the light theme.
        button(base, radius, self.primary.luminance() > 0.4)
    }

    /// Dense glass hides more of the page below large text.
    pub(crate) fn glass_face(
        self,
        element: rune::El,
        dark: bool,
        radius: f32,
        dense: bool,
        blur_scale: f32,
    ) -> rune::El {
        let solid = if dark { 0x26262c } else { 0xffffff };
        if self.inline_glass {
            let opacity = if dense { 0.74 } else { 0.56 };
            return tinted(element, radius, Color::srgb(solid).alpha(opacity));
        }
        overlay(element.radius(radius))
            .effect(SURFACE)
            .effect_bleed(BLEED)
            .effect_data([
                if dark { -1. } else { 1. },
                radius,
                f32::from(u8::from(dense)),
                blur_scale,
            ])
            .effect_fallback(rune::Color::srgb(solid).alpha(0.94))
    }
}

/// Glass whose corners follow the element's own, also while they spring to another shape.
pub(super) fn shifting(element: rune::El, dark: bool, blur_scale: f32) -> rune::El {
    let solid = if dark { 0x26262c } else { 0xffffff };
    overlay(element)
        .effect(SURFACE)
        .effect_bleed(BLEED)
        .effect_data([if dark { -1. } else { 1. }, -1., 0., blur_scale])
        .effect_fallback(rune::Color::srgb(solid).alpha(0.94))
}

pub(super) fn thumb(element: rune::El) -> rune::El {
    overlay(element)
        .effect(SEEK)
        .effect_bleed(10.)
        .effect_fallback(rune::Color::WHITE)
}

/// The second component selects the switch/slider table pair.
pub(super) fn bubble(element: El, dark: bool, profile: f32, lift: f32, flex: f32) -> El {
    overlay(element)
        .effect(BUBBLE)
        .effect_bleed(BUBBLE_BLEED)
        .effect_data([if dark { -1. } else { 1. }, profile, lift, flex])
}

// Negative lift selects the shared lyrics capsule with a local press highlight.
pub(super) fn joined(element: El, dark: bool, count: usize, (index, lift): (f32, f32)) -> El {
    overlay(element)
        .effect(BUBBLE)
        .effect_bleed(BUBBLE_BLEED)
        .effect_data([if dark { -1. } else { 1. }, index, -(count as f32), lift])
}

// One uniform per simultaneous lens. Several surfaces share the SURFACE mark,
// so a buffer keyed by mark would make earlier draws use the last rectangle.
type Uniform = [[f32; 4]; 11];
type ScatterUniform = [[f32; 4]; 3];

const SCATTERED: gpu::TextureFormat = gpu::TextureFormat::Rgba16Float;

/// Small blurred copies of the page behind one surface: a close frost, then the light from afar.
/// Each keeps a second texture for the first half of its blur.
struct Scattered {
    // Window pixels, so child slots can sample the same copy from their own targets.
    dock_region: Option<[f32; 4]>,
    dock_input: Option<(gpu::TextureView, gpu::BindGroup)>,
    dock_uniform: Option<ScatterUniform>,
    strip_draws: [Option<(Uniform, gpu::BindGroup)>; 3],
    sizes: [[u32; 2]; 2],
    views: [[gpu::TextureView; 2]; 2],
    uniforms: [gpu::Buffer; 5],
}

struct Pipelines {
    glass: gpu::RenderPipeline,
    bubble: gpu::RenderPipeline,
    strip: gpu::RenderPipeline,
    lens: gpu::RenderPipeline,
}

struct Renderer {
    // Row origin and pitch in pixels, plus the unscaled tab width in
    // points to distinguish a changing aspect ratio from a uniform lift.
    tab_grid: [f32; 3],
    empty: Option<gpu::TextureView>,
    layout: gpu::BindGroupLayout,
    modules: [gpu::ShaderModule; 2],
    pipelines: Vec<(gpu::TextureFormat, Pipelines)>,
    scatter_layout: gpu::BindGroupLayout,
    shrink: gpu::RenderPipeline,
    blur: gpu::RenderPipeline,
    sampler: gpu::Sampler,
    tables: [gpu::Buffer; 7],
    uniforms: Vec<gpu::Buffer>,
    /// Bubbles bend the page without blurring it, so their places stay empty.
    scattered: Vec<Option<Scattered>>,
    // The dock alternates between its resting height and the full lift area.
    spare_frost: Option<Scattered>,
}

fn entry(binding: u32, ty: gpu::BindingType) -> gpu::BindGroupLayoutEntry {
    gpu::BindGroupLayoutEntry {
        binding,
        visibility: gpu::ShaderStages::VERTEX_FRAGMENT,
        ty,
        count: None,
    }
}

const UNIFORM: gpu::BindingType = gpu::BindingType::Buffer {
    ty: gpu::BufferBindingType::Uniform,
    has_dynamic_offset: false,
    min_binding_size: None,
};
const TEXTURE: gpu::BindingType = gpu::BindingType::Texture {
    sample_type: gpu::TextureSampleType::Float { filterable: true },
    view_dimension: gpu::TextureViewDimension::D2,
    multisampled: false,
};
const SAMPLER: gpu::BindingType = gpu::BindingType::Sampler(gpu::SamplerBindingType::Filtering);

fn pipeline(
    device: &gpu::Device,
    layout: &gpu::BindGroupLayout,
    module: &gpu::ShaderModule,
    fragment: &str,
    format: gpu::TextureFormat,
    blend: Option<gpu::BlendState>,
) -> gpu::RenderPipeline {
    let pipeline_layout = device.create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
        label: Some("glass pipeline layout"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    let topology = if blend.is_some() {
        gpu::PrimitiveTopology::TriangleStrip
    } else {
        gpu::PrimitiveTopology::TriangleList
    };
    device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
        label: Some("Girabrani glass"),
        layout: Some(&pipeline_layout),
        vertex: gpu::VertexState {
            module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: gpu::PrimitiveState {
            topology,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(gpu::FragmentState {
            module,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &[Some(gpu::ColorTargetState {
                format,
                blend,
                write_mask: gpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn uniform_buffer(device: &gpu::Device, size: usize) -> gpu::Buffer {
    device.create_buffer(&gpu::BufferDescriptor {
        label: Some("Girabrani glass uniform"),
        size: size as u64,
        usage: gpu::BufferUsages::UNIFORM | gpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Backdrop pixels a slot may read, as `[left, top, right, bottom]` in its target.
/// Rune copies only the clipped slot and its bleed, so anything outside is stale.
fn region(site: &EffectSite<'_>) -> [f32; 4] {
    let [x, y, w, h] = site.instance.rect;
    let clip = site.instance.clip;
    let bleed = bleed(site) * site.scale;
    let [ox, oy] = site.origin;
    let [width, height] = site.size.map(|v| v as f32);
    [
        (x.max(clip[0]) - bleed - ox).ceil().clamp(0., width),
        (y.max(clip[1]) - bleed - oy).ceil().clamp(0., height),
        ((x + w).min(clip[2]) + bleed - ox).floor().clamp(0., width),
        ((y + h).min(clip[3]) + bleed - oy)
            .floor()
            .clamp(0., height),
    ]
}

fn write<const N: usize>(queue: &gpu::Queue, buffer: &gpu::Buffer, data: &[[f32; 4]; N]) {
    let bytes = data.map(|v| v.map(f32::to_ne_bytes));
    queue.write_buffer(buffer, 0, bytes.as_flattened().as_flattened());
}

fn material(site: &EffectSite<'_>) -> Material {
    match site.mark {
        SURFACE => Material::of(site.data[0]),
        _ => Material::Clear,
    }
}

/// The shorter side of a surface, in points.
fn side(site: &EffectSite<'_>) -> f32 {
    let [_, _, w, h] = site.instance.rect;
    w.min(h) / site.scale
}

/// How many pixels share a texel of a copy blurred this wide.
fn shrunk(sigma: f32) -> f32 {
    (sigma / 2.2).max(1.).log2().floor().exp2()
}

fn bleed(site: &EffectSite<'_>) -> f32 {
    match site.mark {
        SURFACE => BLEED,
        FROST => site.instance.params[2] / site.scale,
        DOCK | TABS => 12.,
        TAB_LENS => TAB_LENS_BLEED,
        BUBBLE => BUBBLE_BLEED,
        _ => 10.,
    }
}

impl Renderer {
    fn new(device: &gpu::Device, queue: &gpu::Queue, format: gpu::TextureFormat) -> Self {
        gpu::register_wgsl_compiler();
        let modules = [include_str!("glass.wgsl"), include_str!("bubble.wgsl")].map(|source| {
            device.create_shader_module(gpu::ShaderModuleDescriptor {
                label: Some("Girabrani glass"),
                source: gpu::ShaderSource::Wgsl(format!("{CLIP_WGSL}\n{source}").into()),
            })
        });
        let scatter = device.create_shader_module(gpu::ShaderModuleDescriptor {
            label: Some("Girabrani glass scatter"),
            source: gpu::ShaderSource::Wgsl(include_str!("scatter.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
            label: Some("glass layout"),
            entries: &[
                entry(0, UNIFORM),
                entry(1, TEXTURE),
                entry(2, TEXTURE),
                entry(3, SAMPLER),
                entry(4, TEXTURE),
                entry(5, UNIFORM),
            ],
        });
        let scatter_layout = device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
            label: Some("glass scatter layout"),
            entries: &[entry(0, UNIFORM), entry(1, TEXTURE), entry(2, SAMPLER)],
        });
        let sampler = device.create_sampler(&gpu::SamplerDescriptor {
            label: Some("clamped glass backdrop"),
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            ..Default::default()
        });
        let [clear, light, dark] = Material::ALL.map(Material::table);
        let tables = [
            clear,
            light,
            dark,
            optics::bubble(false, true),
            optics::bubble(true, true),
            optics::bubble(false, false),
            optics::bubble(true, false),
        ];
        let mut renderer = Self {
            shrink: pipeline(device, &scatter_layout, &scatter, "shrink", SCATTERED, None),
            blur: pipeline(device, &scatter_layout, &scatter, "blur", SCATTERED, None),
            layout,
            modules,
            pipelines: Vec::new(),
            scatter_layout,
            sampler,
            tables: tables.map(|table| {
                let buffer = uniform_buffer(device, size_of::<Table>());
                write(queue, &buffer, &table);
                buffer
            }),
            uniforms: Vec::new(),
            scattered: Vec::new(),
            spare_frost: None,
            tab_grid: [0.; 3],
            empty: None,
        };
        renderer.prepare_format(device, format);
        renderer
    }

    /// Isolated layers can use another format than the window.
    fn prepare_format(&mut self, device: &gpu::Device, format: gpu::TextureFormat) {
        if self.pipelines.iter().any(|(known, _)| *known == format) {
            return;
        }
        let blend = Some(gpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        // Specialize the strip and lens so neither has to execute the
        // general glass shader's branches during a drag.
        let [glass, bubble] = &self.modules;
        let make = |module, entry| pipeline(device, &self.layout, module, entry, format, blend);
        let pipelines = Pipelines {
            glass: make(glass, "fs"),
            bubble: make(bubble, "fs"),
            strip: make(glass, "strip"),
            lens: make(glass, "lens"),
        };
        self.pipelines.push((format, pipelines));
    }

    /// Runs between render passes, right after Rune copied the backdrop.
    fn scatter(
        &mut self,
        device: &gpu::Device,
        queue: &gpu::Queue,
        encoder: &mut gpu::CommandEncoder,
        site: &EffectSite<'_>,
        index: usize,
    ) {
        let Some(backdrop) = site.backdrop else {
            return;
        };
        self.prepare_format(device, site.format);
        if self.scattered.len() <= index {
            self.scattered.resize_with(index + 1, || None);
        }
        if matches!(site.mark, BUBBLE | TAB_LENS) {
            self.scattered[index] = None;
            return;
        }
        let [left, top, right, bottom] = region(site);
        let extent = [(right - left).max(1.), (bottom - top).max(1.)];
        let material = material(site);
        let measures = material.measures(side(site));
        let blur = if site.mark == SURFACE {
            site.data[3]
        } else {
            1.
        };
        let [close, far] = [measures.close, measures.far].map(|v| v * blur * site.scale);
        // The far light is blurred from the frost, which already carries part of its width.
        let rest = (far * far - close * close).max(0.).sqrt();
        // The blurs are wide, so smaller copies lose nothing and cost far less.
        // Spread the downsample taps over a larger area for the strip.
        // The cached frost then needs just one bilinear read per pixel.
        let strip = matches!(site.mark, TABS | FROST);
        let factors = if strip {
            [
                (3. * site.scale * site.data[3]).max(1.),
                extent[0].max(extent[1]),
            ]
        } else {
            [close, rest].map(shrunk)
        };
        let sizes = factors.map(|factor| extent.map(|v| (v / factor).ceil().max(1.) as u32));
        let target = &mut self.scattered[index];
        if site.mark == FROST && target.as_ref().is_some_and(|t| t.sizes != sizes) {
            std::mem::swap(target, &mut self.spare_frost);
            if let Some(spare) = &mut self.spare_frost {
                // Release the full-window input. The strips share uniform
                // buffers with the other size, so their cached data expires.
                spare.dock_input = None;
                spare.strip_draws.fill(None);
            }
        }
        if target.as_ref().is_some_and(|target| target.sizes != sizes) {
            *target = None;
        }
        let target = target.get_or_insert_with(|| Scattered::new(device, sizes));
        if site.mark == FROST {
            let [x, y] = site.origin;
            target.dock_region = Some([left + x, top + y, right + x, bottom + y]);
        }
        // Shrinking and reading back between texels each soften the copy a little already.
        let sigma = |sigma: f32, factor: f32| ((sigma / factor).powi(2) - 0.25).max(0.01).sqrt();
        let [frost, light] = [sigma(close, factors[0]), sigma(rest, factors[1])];
        let source = [left, top, extent[0], extent[1]];
        let texel = |size: [u32; 2]| size.map(|v| 1. / v as f32);
        let ([w, h], [far_w, far_h]) = (texel(sizes[0]), texel(sizes[1]));
        let ground = f32::from(u8::from(site.data[0] > 0.));
        let mode = [f32::from(site.srgb_blend), 0., 0., 0.];
        let [frosted, lit] = &target.views;
        let step = factors[0] * if strip { 0.78 } else { 0.25 };
        type Pass<'a> = (
            &'a gpu::RenderPipeline,
            &'a gpu::TextureView,
            &'a gpu::TextureView,
            [f32; 4],
        );
        let passes: [Pass<'_>; 5] = [
            (
                &self.shrink,
                backdrop,
                &frosted[0],
                [step, step, 0., ground],
            ),
            (&self.blur, &frosted[0], &frosted[1], [w, 0., frost, 0.]),
            (&self.blur, &frosted[1], &frosted[0], [0., h, frost, 0.]),
            (&self.blur, &frosted[0], &lit[1], [far_w, 0., light, 0.]),
            (&self.blur, &lit[1], &lit[0], [0., far_h, light, 0.]),
        ];
        // Clear glass never looks at the far light.
        let count = match site.mark {
            TABS | FROST => 1,
            _ if material == Material::Clear => 3,
            _ => 5,
        };
        for ((pipeline, input, output, step), buffer) in
            passes.into_iter().zip(&target.uniforms).take(count)
        {
            let data: ScatterUniform = [source, step, mode];
            // The dock only runs the shrink pass. Rune reuses its backdrop
            // texture, even though the pixels inside change on every scroll.
            if site.mark != FROST || target.dock_uniform != Some(data) {
                write(queue, buffer, &data);
                if site.mark == FROST {
                    target.dock_uniform = Some(data);
                }
            }
            let group = if let Some((view, group)) = &target.dock_input
                && view == input
            {
                group.clone()
            } else {
                let group = device.create_bind_group(&gpu::BindGroupDescriptor {
                    label: Some("glass scatter"),
                    layout: &self.scatter_layout,
                    entries: &[
                        gpu::BindGroupEntry {
                            binding: 0,
                            resource: buffer.as_entire_binding(),
                        },
                        gpu::BindGroupEntry {
                            binding: 1,
                            resource: gpu::BindingResource::TextureView(input),
                        },
                        gpu::BindGroupEntry {
                            binding: 2,
                            resource: gpu::BindingResource::Sampler(&self.sampler),
                        },
                    ],
                });
                if site.mark == FROST {
                    target.dock_input = Some((input.clone(), group.clone()));
                }
                group
            };
            let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("glass scatter"),
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view: output,
                    depth_slice: None,
                    resolve_target: None,
                    ops: gpu::Operations {
                        load: gpu::LoadOp::Clear(gpu::Color::TRANSPARENT),
                        store: gpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    fn draw(
        &mut self,
        device: &gpu::Device,
        queue: &gpu::Queue,
        pass: &mut gpu::RenderPass<'_>,
        site: &EffectSite<'_>,
        index: usize,
        display_scale: f32,
    ) {
        let shared = site.mark == TABS && site.backdrop.is_none();
        let source = if shared { 0 } else { index };
        let scattered = self.scattered.get_mut(source).and_then(Option::as_mut);
        let mut bounds = region(site);
        let mut cache = None;
        let mut detail = site.data[3];
        let [backdrop, close, far] = match (site.backdrop, scattered) {
            (Some(view), Some(s)) => [view, &s.views[0][0], &s.views[1][0]],
            (Some(view), None) => [view; 3],
            (None, Some(dock)) if let Some([l, t, r, b]) = dock.dock_region => {
                let [x, y] = site.origin;
                bounds = [l - x, t - y, r - x, b - y];
                cache = dock.strip_draws.get_mut(index - 1);
                [&dock.views[0][0]; 3]
            }
            (None, _) => {
                // The dock can lose its texture under memory pressure.
                detail = -1.;
                let empty = self
                    .empty
                    .get_or_insert_with(|| Scattered::view(device, [1, 1]));
                [&*empty; 3]
            }
        };
        let Some((_, pipelines)) = self.pipelines.iter().find(|(f, _)| *f == site.format) else {
            return;
        };
        while index >= self.uniforms.len() {
            self.uniforms
                .push(uniform_buffer(device, size_of::<Uniform>()));
        }
        let buffer = &self.uniforms[index];
        let material = material(site);
        let side = side(site);
        let half = side / 2.;
        let mut measures = material.measures(side);
        if site.mark == DOCK {
            // A full bend would hide the symbols the lens passes over.
            measures.push *= 0.3;
        }
        let radius = match site.mark {
            // `shifting` leaves the radius to the element.
            SURFACE if site.data[1] < 0. => half.min(site.instance.radii[0] / site.scale),
            SURFACE => half.min(site.data[1]),
            // Only the player strip has no tabs. Keep its continuous corners
            // in sync with the expanding sheet and the software fallback.
            TABS if site.data[1] == 0. => half.min(site.instance.radii[0].abs() / site.scale),
            _ => half,
        };
        // Corners turn wide where they have the room. Pills and circles have none.
        let room = ((half / radius.max(1.) - 1.) / 0.528665).clamp(0., 1.);
        let [_, _, w, h] = site.instance.rect;
        let pill = if (w - h).abs() < 0.5 { 0. } else { 1. - room };
        let wide = if material == Material::Clear {
            1.528665
        } else {
            2.5
        };
        let points = |v: f32| v * site.scale;
        let [softness, shadow] = measures.shadow;
        // Keep the captured region stable while the pressed lens changes aspect.
        let mut rect = site.instance.rect;
        let mut opacity = site.opacity;
        let lift = tab_lift(site.scale, display_scale);
        if site.mark == TAB_LENS {
            // Adjust the optical width around the centre. A nonuniform
            // transform would isolate the lens from the icons it refracts.
            let trim = w * (1. - TAB_LENS_WIDTH / TAB_LENS_SCALE) * lift;
            rect[0] += trim * 0.5;
            rect[2] -= trim;
        }
        if site.mark == BUBBLE && site.data[2] > 0. {
            let [_, _, lift, flex] = site.data;
            let size = w.min(h) * (0.68 + 0.34 * lift);
            let width = size * (1. + 0.18 * flex);
            let height = size * (1. - 0.16 * flex);
            rect = [
                rect[0] + (w - width) * 0.5,
                rect[1] + (h - height) * 0.5,
                width,
                height,
            ];
            opacity *= lift.min(1.);
        }
        let data: Uniform = [
            rect,
            site.instance.clip,
            site.instance.fade.map(f32::from_bits),
            [
                site.size[0] as f32,
                site.size[1] as f32,
                site.scale,
                f32::from(site.srgb_blend),
            ],
            bounds,
            [
                points(if radius < half - 0.01 {
                    -radius
                } else {
                    radius
                }),
                points((radius * wide).min(half)),
                points(bleed(site)),
                if site.mark == BUBBLE && site.data[2] < 0. {
                    site.data[1]
                } else {
                    side
                },
            ],
            [
                site.fade_stops[0],
                site.fade_stops[1],
                site.data[0],
                opacity,
            ],
            [site.origin[0], site.origin[1], site.data[2], detail],
            if site.mark == TAB_LENS {
                [site.data[1], site.data[2], site.data[3], lift]
            } else {
                [measures.push, measures.reach, room, pill]
            },
            if site.mark == TAB_LENS {
                let [origin, pitch, width] = self.tab_grid;
                let flex = if width > 0. {
                    (1. - points(width) / w.max(1.)).clamp(-0.2, 0.2)
                } else {
                    0.
                };
                [origin, pitch, flex, 0.]
            } else {
                [measures.share, 0., measures.shade, measures.sharp]
            },
            [softness, shadow, measures.outline, measures.deepen],
        ];
        pass.set_pipeline(match site.mark {
            TABS => &pipelines.strip,
            TAB_LENS => &pipelines.lens,
            BUBBLE => &pipelines.bubble,
            _ => &pipelines.glass,
        });
        // A held strip binds only its own textures. Reuse those bindings
        // and leave the uniform buffer alone once the shell stops growing.
        if let Some(Some((previous, group))) = cache.as_deref_mut() {
            if previous != &data {
                write(queue, buffer, &data);
                *previous = data;
            }
            pass.set_bind_group(0, &*group, &[]);
            pass.draw(0..4, 0..1);
            return;
        }
        write(queue, buffer, &data);
        let table = match site.mark {
            BUBBLE if site.data[2] < 0. => 3,
            BUBBLE => 3 + site.data[1].clamp(0., 3.) as usize,
            _ => material as usize,
        };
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
                    resource: gpu::BindingResource::TextureView(close),
                },
                gpu::BindGroupEntry {
                    binding: 3,
                    resource: gpu::BindingResource::Sampler(&self.sampler),
                },
                gpu::BindGroupEntry {
                    binding: 4,
                    resource: gpu::BindingResource::TextureView(far),
                },
                gpu::BindGroupEntry {
                    binding: 5,
                    resource: self.tables[table].as_entire_binding(),
                },
            ],
        });
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..4, 0..1);
        if let Some(slot) = cache {
            *slot = Some((data, group));
        }
    }
}

impl Scattered {
    fn view(device: &gpu::Device, size: [u32; 2]) -> gpu::TextureView {
        device
            .create_texture(&gpu::TextureDescriptor {
                label: Some("scattered glass backdrop"),
                size: gpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: gpu::TextureDimension::D2,
                format: SCATTERED,
                usage: gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default())
    }

    fn new(device: &gpu::Device, sizes: [[u32; 2]; 2]) -> Self {
        Self {
            dock_region: None,
            dock_input: None,
            dock_uniform: None,
            strip_draws: [None, None, None],
            sizes,
            views: sizes.map(|size| [Self::view(device, size), Self::view(device, size)]),
            uniforms: [0; 5].map(|_| uniform_buffer(device, size_of::<ScatterUniform>())),
        }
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
        let strip = frame
            .effect_slots()
            .find(|s| s.mark == TABS && s.data[1] > 1.);
        if !frame.effect_slots().any(|slot| slot.mark == FROST)
            && let Some(renderer) = &mut self.renderer
            && let Some(Some(dock)) = renderer.scattered.first_mut()
        {
            dock.dock_region = None;
            dock.dock_input = None;
        }
        if !frame
            .effect_slots()
            .any(|slot| matches!(slot.mark, DOCK | SURFACE | SEEK | BUBBLE | TABS | TAB_LENS))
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
                && device.limits().max_uniform_buffer_binding_size >= size_of::<Table>() as u64
            {
                let (renderer, errors) = gpu::health::with_error_scopes(device, || {
                    Renderer::new(device, frame.queue, frame.format)
                });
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
        renderer.tab_grid = strip.map_or([0.; 3], |s| {
            let inset = 4. * s.scale;
            let pitch = (s.rect[2] - 2. * inset) / s.data[1];
            [s.rect[0] + inset, pitch, pitch / s.scale]
        });
        let clear = frame.clear_color();
        let display_scale = frame.scale();
        frame.prepare_ui();
        // Slot zero holds the shared image. Keep the three strip uniform
        // buffers independent of any intervening press or tab lens.
        let mut next = 4;
        let mut strips = 1..=3;
        let mut pending = None;
        let queue = frame.queue;
        frame
            .ui
            .draw_with_backdrop(frame.encoder, frame.target, clear, &mut |phase, site| {
                if site.mark == FROST {
                    if let EffectPhase::Backdrop(encoder) = phase {
                        renderer.scatter(device, queue, encoder, site, 0);
                    }
                    return;
                }
                if !matches!(site.mark, DOCK | SURFACE | SEEK | BUBBLE | TABS | TAB_LENS)
                    || (site.backdrop.is_none() && site.mark != TABS)
                {
                    return;
                }
                let index = *pending.get_or_insert_with(|| {
                    if site.mark == TABS
                        && site.backdrop.is_none()
                        && let Some(index) = strips.next()
                    {
                        return index;
                    }
                    let index = next;
                    next += 1;
                    index
                });
                match phase {
                    EffectPhase::Backdrop(encoder) => {
                        renderer.scatter(device, queue, encoder, site, index);
                    }
                    EffectPhase::Draw(pass) => {
                        renderer.draw(device, queue, pass, site, index, display_scale);
                        pending = None;
                    }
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
        match trim {
            CacheTrim::Active => false,
            CacheTrim::MemoryWarning { all: true } => {
                self.key = None;
                self.renderer.take().is_some()
            }
            // Compiling the shaders again would stall the tap that ends the rest,
            // so only the page copies go.
            _ => self.renderer.as_mut().is_some_and(|renderer| {
                let held = !renderer.scattered.is_empty();
                renderer.scattered.clear();
                held
            }),
        }
    }
}
