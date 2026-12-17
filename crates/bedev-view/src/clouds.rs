//! The clouds behind the panes: a soft pattern in the theme's colours,
//! worked out on the graphics card for each pixel, through which the glass
//! still shows where the pattern is thin.

use iced::wgpu;
use iced::widget::shader::{self, Viewport};
use iced::{mouse, Rectangle};

/// Which clouds are behind the panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clouds {
    None,
    /// Clouds that billow, in the theme's colours.
    Billows,
    /// A few wide soft lights, one of each of the theme's colours.
    Glows,
}

impl Clouds {
    pub const ALL: [Clouds; 3] = [Clouds::None, Clouds::Billows, Clouds::Glows];

    pub fn word(self) -> &'static str {
        match self {
            Clouds::None => "none",
            Clouds::Billows => "billows",
            Clouds::Glows => "glows",
        }
    }

    pub fn named(word: &str) -> Option<Clouds> {
        Clouds::ALL.into_iter().find(|clouds| clouds.word() == word)
    }
}

/// Bytes of the clouds' uniforms: the picture's size, the time and the
/// kind, then three colours.
const UNIFORMS: usize = (4 + 3 * 4) * 4;

const SKY: &str = "
struct Sky {
    size: vec2<f32>,
    seconds: f32,
    kind: f32,
    // The first colour's fourth number is how much the thickest cloud
    // covers of what is behind it.
    first: vec4<f32>,
    second: vec4<f32>,
    third: vec4<f32>,
}
@group(0) @binding(0) var<uniform> sky: Sky;

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

// A number from nought to one that is the same for the same whole place
// and has nothing to do with its neighbours'. It is worked out in whole
// numbers, so that a place gets the same number however it was arrived at.
fn scatter(p: vec2<f32>) -> f32 {
    let place = bitcast<vec2<u32>>(vec2<i32>(floor(p)));
    var n = place.x * 1597334677u ^ place.y * 3812015801u;
    n = (n ^ (n >> 16u)) * 2146121005u;
    n = (n ^ (n >> 15u)) * 2221713035u;
    n = n ^ (n >> 16u);
    return f32(n >> 8u) / 16777216.0;
}

// The same, smooth from each whole place to the next.
fn smooth_scatter(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let low = mix(scatter(i), scatter(i + vec2<f32>(1.0, 0.0)), u.x);
    let high = mix(scatter(i + vec2<f32>(0.0, 1.0)), scatter(i + vec2<f32>(1.0, 1.0)), u.x);
    return mix(low, high, u.y);
}

// Three sizes of it laid over each other, each half as strong as the last.
fn billow(p: vec2<f32>) -> f32 {
    let a = smooth_scatter(p);
    let b = smooth_scatter(p * 2.03 + vec2<f32>(17.1, 9.2));
    let c = smooth_scatter(p * 4.01 + vec2<f32>(3.7, 41.3));
    return (a * 4.0 + b * 2.0 + c) / 7.0;
}

fn glow(at: vec2<f32>, middle: vec2<f32>, wide: f32, stretch: f32) -> f32 {
    let away = (at - middle) * vec2<f32>(stretch, 1.0);
    return exp(-dot(away, away) / (wide * wide));
}

// The picture holds colour multiplied by its cover.
@fragment
fn fragment(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let most = sky.first.a;
    var colour: vec3<f32>;
    var cover: f32;
    if sky.kind < 1.5 {
        let p = at.xy / sky.size.y * 2.4;
        let t = sky.seconds * 0.015;
        let pushed = vec2<f32>(
            billow(p + vec2<f32>(t, 0.0)),
            billow(p + vec2<f32>(5.2, 1.3) - vec2<f32>(0.0, t)),
        );
        let thick = billow(p + 1.6 * pushed + vec2<f32>(t * 0.6, 0.0));
        cover = smoothstep(0.28, 0.78, thick) * most;
        colour = mix(sky.first.rgb, sky.second.rgb, smoothstep(0.25, 0.75, pushed.x));
        colour = mix(colour, sky.third.rgb, smoothstep(0.5, 0.9, pushed.y) * 0.7);
    } else {
        let p = at.xy / sky.size;
        let stretch = sky.size.x / sky.size.y;
        let t = sky.seconds * 0.05;
        let a = glow(p, vec2<f32>(0.18, 0.22) + 0.07 * vec2<f32>(cos(t), sin(t * 1.3)), 0.42, stretch);
        let b = glow(p, vec2<f32>(0.82, 0.20) + 0.07 * vec2<f32>(sin(t * 0.8), cos(t)), 0.45, stretch);
        let c = glow(p, vec2<f32>(0.64, 0.84) + 0.07 * vec2<f32>(cos(t * 1.1), sin(t * 0.7)), 0.46, stretch);
        colour = (sky.first.rgb * a + sky.second.rgb * b + sky.third.rgb * c) / (a + b + c + 0.0001);
        cover = (1.0 - (1.0 - a) * (1.0 - b) * (1.0 - c)) * most;
    }
    // A cover that changes this slowly shows in steps unless it is
    // scattered a little.
    cover = clamp(cover + (scatter(at.xy) - 0.5) / 510.0, 0.0, 1.0);
    return vec4<f32>(colour * cover, cover);
}
";

/// The shader program of the clouds.
pub struct Sky {
    /// Which clouds: billows or glows.
    pub clouds: Clouds,
    /// Seconds the clouds have drifted for.
    pub seconds: f32,
    /// What they are tinted with, as light adds up.
    pub colours: [[f32; 4]; 3],
    /// How much the thickest cloud covers of what is behind it.
    pub most: f32,
}

impl<Message> shader::Program<Message> for Sky {
    type State = ();
    type Primitive = Drawn;

    fn draw(&self, _state: &(), _cursor: mouse::Cursor, _bounds: Rectangle) -> Drawn {
        let [mut first, second, third] = self.colours;
        first[3] = self.most;
        Drawn {
            seconds: self.seconds,
            kind: match self.clouds {
                Clouds::Glows => 2.0,
                Clouds::None | Clouds::Billows => 1.0,
            },
            colours: [first, second, third],
        }
    }
}

/// One frame of the clouds.
#[derive(Debug)]
pub struct Drawn {
    seconds: f32,
    kind: f32,
    colours: [[f32; 4]; 3],
}

/// What the clouds keep on the graphics card between frames.
pub struct Kept {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bound: wgpu::BindGroup,
    /// Where in the window the clouds stand, in physical pixels.
    place: [f32; 4],
}

impl shader::Pipeline for Kept {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bedev clouds"),
            source: wgpu::ShaderSource::Wgsl(SKY.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bedev clouds"),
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
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bedev clouds"),
            size: UNIFORMS as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bedev clouds"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bedev clouds"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bedev clouds"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fragment"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        Self {
            pipeline,
            uniforms,
            bound,
            place: [0.0; 4],
        }
    }
}

impl shader::Primitive for Drawn {
    type Pipeline = Kept;

    fn prepare(
        &self,
        kept: &mut Kept,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let scale = viewport.scale_factor();
        kept.place = [
            bounds.x * scale,
            bounds.y * scale,
            bounds.width * scale,
            bounds.height * scale,
        ];
        let floats = [kept.place[2], kept.place[3], self.seconds, self.kind]
            .into_iter()
            .chain(self.colours.into_iter().flatten());
        let mut bytes = [0; UNIFORMS];
        for (slot, float) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(floats) {
            *slot = float.to_ne_bytes();
        }
        queue.write_buffer(&kept.uniforms, 0, &bytes);
    }

    fn render(
        &self,
        kept: &Kept,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip: &Rectangle<u32>,
    ) {
        let [x, y, width, height] = kept.place;
        if width < 1.0 || height < 1.0 {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("bedev clouds"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_viewport(x, y, width, height, 0.0, 1.0);
        pass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
        pass.set_pipeline(&kept.pipeline);
        pass.set_bind_group(0, &kept.bound, &[]);
        pass.draw(0..3, 0..1);
    }
}
