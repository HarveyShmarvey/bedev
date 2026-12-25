//! The 3D view inside the window: drawn into a multisampled, depth-tested
//! picture of its own, which is then laid over what the window has drawn.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use iced::wgpu;
use iced::widget::shader::{self, Viewport};
use iced::{mouse, Rectangle};

use crate::pool::{rounded, For, Pool};
use crate::scene::{Blocks, Drawn, Eye, Matrix, Shape, Shapes, FLOATS};

/// Samples to a pixel of the 3D view.
const SAMPLES: u32 = 4;

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Bytes of one drawn shape's uniforms: two matrices, a colour, and how
/// wide its lines are with the picture's width and height.
const UNIFORMS: usize = (16 + 16 + 4 + 4) * 4;

/// Floats to a line segment as the graphics card reads it: where it
/// begins, then where it ends.
const SEGMENT: usize = 6;

const SOLID: &str = "
struct Scene {
    clip: mat4x4<f32>,
    turn: mat4x4<f32>,
    colour: vec4<f32>,
    lines: vec4<f32>,
}
@group(0) @binding(0) var<uniform> scene: Scene;

struct Lit {
    @builtin(position) at: vec4<f32>,
    @location(0) normal: vec3<f32>,
}

@vertex
fn vertex(@location(0) at: vec3<f32>, @location(1) normal: vec3<f32>) -> Lit {
    var lit: Lit;
    lit.at = scene.clip * vec4<f32>(at, 1.0);
    lit.normal = (scene.turn * vec4<f32>(normal, 0.0)).xyz;
    // A line has no normal, nor has a triangle in one flat colour. It is
    // drawn a little nearer than it is, so a surface it lies on does not
    // hide it, and less so when it is seen through, so a line that lies on
    // it too is not hidden by it.
    if dot(normal, normal) < 0.25 {
        lit.at.z -= select(0.002, 0.004, scene.colour.a >= 1.0) * lit.at.w;
    }
    return lit;
}

// The picture holds colour multiplied by its cover.
@fragment
fn fragment(lit: Lit) -> @location(0) vec4<f32> {
    let cover = scene.colour.a;
    if dot(lit.normal, lit.normal) < 0.0625 {
        return vec4<f32>(scene.colour.rgb * cover, cover);
    }
    let n = normalize(lit.normal);
    let key = normalize(vec3<f32>(0.42, 0.68, 0.60));
    let fill = normalize(vec3<f32>(-0.65, -0.35, 0.45));
    let view = vec3<f32>(0.0, 0.0, 1.0);
    let half_v = normalize(key + view);
    let diff_key = max(dot(n, key), 0.0);
    let diff_fill = max(dot(n, fill), 0.0);
    let rim = pow(1.0 - max(dot(n, view), 0.0), 2.5);
    let spec = pow(max(dot(n, half_v), 0.0), 32.0);
    let shade = 0.16 + 0.72 * diff_key + 0.24 * diff_fill + 0.08 * rim;
    let lit_rgb = clamp(scene.colour.rgb * shade + vec3<f32>(0.16 * spec), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(lit_rgb * cover, cover);
}
";

/// A line segment is drawn as a strip of two triangles that faces the eye
/// and is as many pixels wide however far away it is.
const LINE: &str = "
struct Scene {
    clip: mat4x4<f32>,
    turn: mat4x4<f32>,
    colour: vec4<f32>,
    // How wide a line is in pixels, then the picture's width and height.
    lines: vec4<f32>,
}
@group(0) @binding(0) var<uniform> scene: Scene;

@vertex
fn vertex(
    @builtin(vertex_index) index: u32,
    @location(0) begins: vec3<f32>,
    @location(1) ends: vec3<f32>,
) -> @builtin(position) vec4<f32> {
    var a = scene.clip * vec4<f32>(begins, 1.0);
    var b = scene.clip * vec4<f32>(ends, 1.0);
    // What of the segment is nearer than the nearest the eye draws is cut
    // off, so no end of it is behind the eye.
    if a.z < 0.0 && b.z < 0.0 {
        return vec4<f32>(0.0, 0.0, 2.0, 1.0);
    }
    if a.z < 0.0 {
        a = mix(a, b, a.z / (a.z - b.z));
    } else if b.z < 0.0 {
        b = mix(b, a, b.z / (b.z - a.z));
    }
    let size = scene.lines.yz;
    var along = (b.xy / b.w - a.xy / a.w) * size;
    let span = length(along);
    if span > 0.000001 {
        along = along / span;
    } else {
        along = vec2<f32>(1.0, 0.0);
    }
    let across = vec2<f32>(-along.y, along.x);
    // The strip's corners: which end each is at, and which side of it.
    var which = array<f32, 6>(0.0, 1.0, 0.0, 0.0, 1.0, 1.0);
    var side = array<f32, 6>(-1.0, -1.0, 1.0, 1.0, -1.0, 1.0);
    var at = a;
    if which[index] > 0.5 {
        at = b;
    }
    // Each end reaches half the width past itself, so segments that meet
    // at a corner leave no notch.
    let reach = across * side[index] + along * (which[index] * 2.0 - 1.0);
    at = vec4<f32>(at.xy + reach * scene.lines.x / size * at.w, at.z, at.w);
    // A line is drawn a little nearer than it is, so a surface it lies on
    // does not hide it, and less so when it is seen through, so a line
    // that lies on it too is not hidden by it.
    at.z -= select(0.002, 0.004, scene.colour.a >= 1.0) * at.w;
    return at;
}

// The picture holds colour multiplied by its cover.
@fragment
fn fragment() -> @location(0) vec4<f32> {
    let cover = scene.colour.a;
    return vec4<f32>(scene.colour.rgb * cover, cover);
}
";

const OVER: &str = "
@group(0) @binding(0) var picture: texture_2d<f32>;
// How much of the picture is drawn in, in pixels across and down.
@group(0) @binding(1) var<uniform> used: vec4<f32>;

struct Across {
    @builtin(position) at: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> Across {
    var across: Across;
    across.uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    across.at = vec4<f32>(across.uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    return across;
}

@fragment
fn fragment(across: Across) -> @location(0) vec4<f32> {
    let size = used.xy;
    let at = min(floor(across.uv * size), size - 1.0);
    return textureLoad(picture, vec2<i32>(at), 0);
}
";

/// The shader program of a view with nothing to show: two solids turning
/// through each other.
pub struct Turning {
    /// One shape, the solid.
    pub shapes: Arc<Shapes>,
    /// Seconds the solids have turned for.
    pub seconds: f32,
    /// The colour of the large solid, then of the small.
    pub colours: [[f32; 4]; 2],
    /// MSAA sample count (1 or 4).
    pub samples: u32,
}

impl<Message> shader::Program<Message> for Turning {
    type State = ();
    type Primitive = Frame;

    fn draw(&self, _state: &(), _cursor: mouse::Cursor, _bounds: Rectangle) -> Frame {
        let large = turn([0.3, 1.0, 0.2], self.seconds * 0.6);
        let small = multiply(
            translation([1.1, 0.6, 0.4]),
            multiply(turn([1.0, 0.2, -0.5], self.seconds * 1.1), scaling(0.75)),
        );
        let drawn = |placed, colour| Drawn {
            shape: 0,
            placed,
            colour,
            through: false,
            width: 1.0,
            some: None,
        };
        Frame {
            shapes: self.shapes.clone(),
            blocks: None,
            drawn: vec![drawn(large, self.colours[0]), drawn(small, self.colours[1])],
            eye: Eye {
                seen: translation([0.0, 0.0, -7.0]),
                fov: 0.7,
                near: 0.1,
                far: 50.0,
            },
            samples: self.samples,
        }
    }
}

/// One frame of the view.
#[derive(Debug)]
pub struct Frame {
    pub shapes: Arc<Shapes>,
    /// A stock shown in blocks, drawn before everything else.
    pub blocks: Option<Blocks>,
    /// What of the shapes is shown, and where.
    pub drawn: Vec<Drawn>,
    pub eye: Eye,
    /// MSAA sample count for this frame (1 or 4).
    pub samples: u32,
}

/// The pictures one frame is drawn through, all of one size. They are
/// made larger than the view, so that a view that changes its size a little
/// is drawn in the part of them it covers, and does not wait for them to be
/// made again.
struct Pictures {
    width: u32,
    height: u32,
    samples: u32,
    /// How much of them the view covers, across and down, in pixels.
    used: [u32; 2],
    /// The same, as the picture is laid over the window with it.
    used_buffer: wgpu::Buffer,
    /// Multisampled colour target when `samples > 1`; `None` when single-sampled.
    sampled: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
    /// The samples of `sampled` brought to one colour a pixel, with how
    /// much of them is used.
    resolved: wgpu::BindGroup,
    resolved_view: wgpu::TextureView,
    /// True once a frame all of whose shapes were on the card is drawn in
    /// them.
    stands: bool,
}

/// Pictures are made as many pixels wide and high as the next multiple of
/// this past the view.
const SLACK: u32 = 256;

/// The most bytes of shapes sent to the graphics card in one frame.
const SENT: usize = 1 << 20;

/// True when a view drawn since this was last asked has shapes the
/// graphics card has yet to be sent: a frame more sends more of them.
static UNSENT: AtomicBool = AtomicBool::new(false);

/// Whether a view drawn since this was last asked has shapes the graphics
/// card has yet to be sent.
pub(crate) fn take_unsent() -> bool {
    UNSENT.swap(false, Ordering::Relaxed)
}

/// How many bytes making room for a shape counts as, so that a frame does
/// not make room for many small ones.
const ROOM: usize = SENT / 16;

/// A shape on the graphics card, or as much of it as has been sent.
struct Held {
    /// The shape's vertices, or for lines its segments, each whole.
    vertices: wgpu::Buffer,
    /// What names the corners of the shape's triangles. Lines have none.
    indices: Option<wgpu::Buffer>,
    /// How many indices there are, or how many segments.
    count: u32,
    /// How many bytes of the shape have been sent, its vertices and then
    /// its indices.
    sent: usize,
    /// True when the shape is triangles lit by their normals.
    lit: bool,
}

/// The shapes last handed over, each paired with its buffers on the card.
struct Uploaded {
    shapes: Arc<Shapes>,
    /// A shape no byte of which has been sent has no room on the card yet.
    entries: Vec<(Arc<Shape>, Option<Held>)>,
    /// True once every shape is sent whole.
    whole: bool,
}

impl Uploaded {
    /// Sends what is left of a shape, as far as `most` bytes go, and takes
    /// what was sent off them. True when the shape is sent whole.
    fn send(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pool: &mut Pool<wgpu::Buffer>,
        shape: usize,
        most: &mut usize,
    ) -> bool {
        let Some((shape, held)) = self.entries.get_mut(shape) else {
            return true;
        };
        if held.is_none() && *most == 0 {
            return false;
        }
        let held = held.get_or_insert_with(|| {
            *most = most.saturating_sub(ROOM);
            room(device, pool, shape)
        });
        held.send(queue, shape, most)
    }

    /// A shape, once it is sent whole.
    fn whole(&self, shape: usize) -> Option<&Held> {
        let (shape, held) = self.entries.get(shape)?;
        held.as_ref().filter(|held| held.sent == bytes(shape))
    }
}

/// The 3D render pipelines for one MSAA sample count (1 or 4).
struct Pipelines {
    solid: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    /// Triangles that are seen through, behind what hides them and then
    /// whatever stands before them.
    faces: wgpu::RenderPipeline,
    faces_through: wgpu::RenderPipeline,
    /// Lines drawn whatever stands before them.
    lines_through: wgpu::RenderPipeline,
    /// Lit triangles that are seen through, behind what hides them and
    /// from outside only.
    glass: wgpu::RenderPipeline,
}

/// What the view keeps on the graphics card between frames.
pub struct Kept {
    format: wgpu::TextureFormat,
    single: Pipelines,
    multi: Pipelines,
    solid_layout: wgpu::BindGroupLayout,
    over: wgpu::RenderPipeline,
    over_layout: wgpu::BindGroupLayout,
    /// The shapes last handed over, as the card holds them.
    held: Option<Uploaded>,
    /// The room on the card of shapes no longer shown, kept for the
    /// shapes to come.
    pool: Pool<wgpu::Buffer>,
    /// The uniforms of every shape a frame draws, one after another in one
    /// buffer, with room for as many as the fullest frame so far drew.
    uniforms: Option<Uniforms>,
    /// How far apart one shape's uniforms are from the next in that buffer:
    /// as far as the card lets a group be bound from.
    stride: usize,
    /// The bytes of a frame's uniforms, as they are written to the buffer.
    written: Vec<u8>,
    pictures: Option<Pictures>,
    /// True when the frame is to be drawn anew. While a shape it shows is
    /// still being sent, the picture before it stays.
    drawn: bool,
    /// Where in the window the view stands, in physical pixels.
    place: [f32; 4],
}

impl Kept {
    fn pipelines(&self, samples: u32) -> &Pipelines {
        if samples > 1 {
            &self.multi
        } else {
            &self.single
        }
    }
}

impl shader::Pipeline for Kept {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = |label, source: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };

        let solid_layout = layout(
            "bedev solid",
            &[entry(
                0,
                wgpu::ShaderStages::VERTEX_FRAGMENT,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(UNIFORMS as u64),
                },
            )],
        );
        let over_layout = layout(
            "bedev over",
            &[
                entry(
                    0,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    1,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(USED),
                    },
                ),
            ],
        );

        let pipeline = |label,
                        layout: &wgpu::BindGroupLayout,
                        module: &wgpu::ShaderModule,
                        buffers: &[wgpu::VertexBufferLayout],
                        topology,
                        blend,
                        depth_stencil,
                        cull_mode,
                        count| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[layout],
                push_constant_ranges: &[],
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vertex"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    cull_mode,
                    ..wgpu::PrimitiveState::default()
                },
                depth_stencil,
                multisample: wgpu::MultisampleState {
                    count,
                    ..wgpu::MultisampleState::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some("fragment"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        };

        let shaded = module("bedev solid", SOLID);
        let strips = module("bedev lines", LINE);
        let vertex = [wgpu::VertexBufferLayout {
            array_stride: (FLOATS * 4) as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
        }];
        let segment = [wgpu::VertexBufferLayout {
            array_stride: (SEGMENT * 4) as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
        }];
        let depth = |depth_write_enabled, depth_compare| {
            Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled,
                depth_compare,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            })
        };
        let hides = || depth(true, wgpu::CompareFunction::Less);
        let build_set = |count| {
            let solid = pipeline(
                "bedev solid",
                &solid_layout,
                &shaded,
                &vertex,
                wgpu::PrimitiveTopology::TriangleList,
                None,
                hides(),
                Some(wgpu::Face::Back),
                count,
            );
            let lines = pipeline(
                "bedev lines",
                &solid_layout,
                &strips,
                &segment,
                wgpu::PrimitiveTopology::TriangleList,
                None,
                hides(),
                None,
                count,
            );
            // What is seen through is drawn over the picture and hides nothing
            // that comes after it.
            let seen_through = |label, module, buffers, compare, cull_mode| {
                pipeline(
                    label,
                    &solid_layout,
                    module,
                    buffers,
                    wgpu::PrimitiveTopology::TriangleList,
                    Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    depth(false, compare),
                    cull_mode,
                    count,
                )
            };
            let behind = wgpu::CompareFunction::Less;
            let always = wgpu::CompareFunction::Always;
            let faces = seen_through("bedev faces", &shaded, &vertex, behind, None);
            let faces_through = seen_through("bedev faces through", &shaded, &vertex, always, None);
            let lines_through =
                seen_through("bedev lines through", &strips, &segment, always, None);
            let glass = seen_through(
                "bedev glass",
                &shaded,
                &vertex,
                behind,
                Some(wgpu::Face::Back),
            );
            Pipelines {
                solid,
                lines,
                faces,
                faces_through,
                lines_through,
                glass,
            }
        };
        let single = build_set(1);
        let multi = build_set(SAMPLES);
        // The picture holds colour already multiplied by its cover, so it is
        // laid over the window without multiplying again.
        let over = pipeline(
            "bedev over",
            &over_layout,
            &module("bedev over", OVER),
            &[],
            wgpu::PrimitiveTopology::TriangleList,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            None,
            None,
            1,
        );

        Self {
            format,
            single,
            multi,
            solid_layout,
            over,
            over_layout,
            held: None,
            pool: Pool::default(),
            uniforms: None,
            stride: UNIFORMS
                .next_multiple_of(device.limits().min_uniform_buffer_offset_alignment as usize),
            written: Vec::new(),
            pictures: None,
            drawn: false,
            place: [0.0; 4],
        }
    }
}

/// The bytes of how much of a picture is used, as the card reads them.
const USED: u64 = 16;

/// The bytes of a segment, of a vertex and of an index on the card.
const SEGMENT_BYTES: usize = SEGMENT * 4;
const VERTEX_BYTES: usize = FLOATS * 4;
const INDEX_BYTES: usize = 4;

/// How many bytes a shape's segments or vertices are on the card, and how
/// many its indices. Lines have no indices there, for each segment is sent
/// with both its ends, so that the card can draw it as a strip.
fn sizes(shape: &Shape) -> (usize, usize) {
    if shape.lines {
        (shape.indices.len() / 2 * SEGMENT_BYTES, 0)
    } else {
        (
            shape.vertices.len() * VERTEX_BYTES,
            shape.indices.len() * INDEX_BYTES,
        )
    }
}

fn bytes(shape: &Shape) -> usize {
    let (vertices, indices) = sizes(shape);
    vertices + indices
}

/// Room on the card for a shape, with nothing of it sent: room kept from
/// a shape let go of where some is large enough, and otherwise made. It
/// may be larger than the shape, which is drawn by its count.
fn room(device: &wgpu::Device, pool: &mut Pool<wgpu::Buffer>, shape: &Shape) -> Held {
    let mut buffer = |label, of, size: usize| {
        let size = size as u64;
        pool.take(of, size).unwrap_or_else(|| {
            let usage = match of {
                For::Vertices => wgpu::BufferUsages::VERTEX,
                For::Indices => wgpu::BufferUsages::INDEX,
            };
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: rounded(size),
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        })
    };
    let (vertices, indices) = sizes(shape);
    Held {
        vertices: buffer("bedev vertices", For::Vertices, vertices),
        indices: (!shape.lines).then(|| buffer("bedev indices", For::Indices, indices)),
        count: if shape.lines {
            shape.indices.len() / 2
        } else {
            shape.indices.len()
        } as u32,
        sent: 0,
        lit: shape
            .vertices
            .first()
            .is_some_and(|v| v[3..].iter().any(|n| *n != 0.0)),
    }
}

/// Writes numbers to a buffer from `offset` bytes on, each as its own
/// four bytes. `size` is how many bytes they are together.
fn put(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    offset: usize,
    size: usize,
    numbers: impl Iterator<Item = [u8; 4]>,
) {
    let Some(size) = wgpu::BufferSize::new(size as u64) else {
        return;
    };
    if let Some(mut out) = queue.write_buffer_with(buffer, offset as u64, size) {
        for (slot, number) in out.as_chunks_mut::<4>().0.iter_mut().zip(numbers) {
            *slot = number;
        }
    }
}

impl Held {
    /// Sends what is left of `shape`, as far as `most` bytes go, and takes
    /// what was sent off them. True when the shape is sent whole.
    fn send(&mut self, queue: &wgpu::Queue, shape: &Shape, most: &mut usize) -> bool {
        let (first, second) = sizes(shape);
        // Whole segments, vertices and indices are sent.
        let each = if shape.lines {
            SEGMENT_BYTES
        } else {
            VERTEX_BYTES
        };
        if self.sent < first {
            let size = (first - self.sent).min(*most / each * each);
            let (from, count) = (self.sent / each, size / each);
            if shape.lines {
                let pairs = &shape.indices.as_chunks::<2>().0[from..from + count];
                let floats = pairs.iter().flatten().flat_map(|end| {
                    // An index that names no vertex is drawn at the origin.
                    let vertex = shape.vertices.get(*end as usize);
                    vertex.map_or([0.0; 3], |v| [v[0], v[1], v[2]])
                });
                let floats = floats.map(f32::to_ne_bytes);
                put(queue, &self.vertices, self.sent, size, floats);
            } else {
                let floats = shape.vertices[from..from + count].iter().flatten();
                let floats = floats.map(|float| float.to_ne_bytes());
                put(queue, &self.vertices, self.sent, size, floats);
            }
            self.sent += size;
            *most -= size;
        }
        if let Some(indices) = self.indices.as_ref().filter(|_| self.sent >= first) {
            let offset = self.sent - first;
            let size = (second - offset).min(*most / INDEX_BYTES * INDEX_BYTES);
            let from = offset / INDEX_BYTES;
            let numbers = shape.indices[from..from + size / INDEX_BYTES].iter();
            let numbers = numbers.map(|index| index.to_ne_bytes());
            put(queue, indices, offset, size, numbers);
            self.sent += size;
            *most -= size;
        }
        self.sent == first + second
    }
}

/// The uniforms of the shapes a frame draws, and the group that binds one
/// shape's of them at a time.
struct Uniforms {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
    /// How many shapes' uniforms the buffer has room for.
    room: usize,
}

impl Kept {
    /// Room for the uniforms of at least `shapes` shapes.
    fn uniforms(&self, device: &wgpu::Device, shapes: usize) -> Uniforms {
        // Twice what is asked, so that a list that grows a little at a time
        // seldom makes the buffer again.
        let room = (shapes * 2).max(64);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bedev uniforms"),
            size: (room * self.stride) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bedev solid"),
            layout: &self.solid_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(UNIFORMS as u64),
                }),
            }],
        });
        Uniforms {
            buffer,
            group,
            room,
        }
    }

    /// Where the uniforms of the `index`th shape a frame draws begin.
    fn offset(&self, index: usize) -> u32 {
        (index * self.stride) as u32
    }

    /// Pictures the view, `width` by `height` pixels, can be drawn in at `samples` MSAA.
    fn pictures(&self, device: &wgpu::Device, width: u32, height: u32, samples: u32) -> Pictures {
        let samples = if samples > 1 { SAMPLES } else { 1 };
        let (width, height) = (
            width.next_multiple_of(SLACK),
            height.next_multiple_of(SLACK),
        );
        let picture = |label, format, sample_count, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let resolved_view = picture(
            "bedev resolved",
            self.format,
            1,
            drawn | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let sampled = (samples > 1).then(|| picture("bedev sampled", self.format, samples, drawn));
        let used_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bedev used"),
            size: USED,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Pictures {
            width,
            height,
            samples,
            used: [0; 2],
            sampled,
            depth: picture("bedev depth", DEPTH, samples, drawn),
            resolved: device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bedev over"),
                layout: &self.over_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&resolved_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: used_buffer.as_entire_binding(),
                    },
                ],
            }),
            used_buffer,
            resolved_view,
            stands: false,
        }
    }
}

impl shader::Primitive for Frame {
    type Pipeline = Kept;

    fn prepare(
        &self,
        kept: &mut Kept,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let _timed = crate::timing::Shapes::begin();
        let scale = viewport.scale_factor();
        let x = (bounds.x * scale).round();
        let y = (bounds.y * scale).round();
        let width = (bounds.width * scale).round().max(0.0) as u32;
        let height = (bounds.height * scale).round().max(0.0) as u32;
        kept.place = [x, y, width as f32, height as f32];
        if width == 0 || height == 0 {
            kept.pictures = None;
            return;
        }
        let samples = if self.samples > 1 { SAMPLES } else { 1 };
        // Pictures that would cover the view twice over are made again, so
        // that a view made small does not keep the room it had.
        let fits = |p: &Pictures| {
            p.samples == samples
                && (width..width * 2 + SLACK).contains(&p.width)
                && (height..height * 2 + SLACK).contains(&p.height)
        };
        if !kept.pictures.as_ref().is_some_and(fits) {
            kept.pictures = Some(kept.pictures(device, width, height, samples));
        }

        let mut most = SENT;
        let same = |uploaded: &Uploaded| Arc::ptr_eq(&uploaded.shapes, &self.shapes);
        if !kept.held.as_ref().is_some_and(same) {
            // A shape the card holds already is found by where it is kept,
            // so a long list that grows by a few costs no more than its
            // length.
            let prior = kept.held.take().map_or_else(Vec::new, |uploaded| {
                crate::away::away(uploaded.shapes);
                uploaded.entries
            });
            let mut prior: HashMap<*const Shape, (Arc<Shape>, Option<Held>)> = prior
                .into_iter()
                .map(|entry| (Arc::as_ptr(&entry.0), entry))
                .collect();
            let mut entries = Vec::with_capacity(self.shapes.0.len());
            for shape in &self.shapes.0 {
                let entry = match prior.remove(&Arc::as_ptr(shape)) {
                    Some(entry) => entry,
                    None => (shape.clone(), None),
                };
                entries.push(entry);
            }
            // The room the card gave the shapes no longer shown is kept
            // for the shapes to come. The shapes themselves, and the room
            // past what is kept, are let go of off this thread, for
            // freeing them takes longer than a frame may.
            let mut gone = Vec::new();
            let mut shapes = Vec::with_capacity(prior.len());
            for (shape, held) in prior.into_values() {
                shapes.push(shape);
                let Some(held) = held else { continue };
                let size = held.vertices.size();
                gone.extend(kept.pool.give(For::Vertices, size, held.vertices));
                if let Some(indices) = held.indices {
                    let size = indices.size();
                    gone.extend(kept.pool.give(For::Indices, size, indices));
                }
            }
            crate::away::away((shapes, gone));
            kept.held = Some(Uploaded {
                shapes: self.shapes.clone(),
                entries,
                whole: false,
            });
            // The words that change with the shapes are laid out in this
            // frame, and nothing is sent until the next.
            most = 0;
        }
        // What the frame shows is sent first, and then the rest, so that
        // it is there when it is shown.
        let mut ready = true;
        let pool = &mut kept.pool;
        if let Some(uploaded) = kept.held.as_mut().filter(|uploaded| !uploaded.whole) {
            let shown = self.drawn.iter().map(|drawn| drawn.shape);
            let blocks = self.blocks.iter().flat_map(|blocks| {
                let shown = blocks.shown.iter();
                shown.map(|block| blocks.first + *block as usize)
            });
            for shape in shown.chain(blocks) {
                ready &= uploaded.send(device, queue, pool, shape, &mut most);
            }
            uploaded.whole = ready
                && (0..uploaded.entries.len())
                    .all(|shape| uploaded.send(device, queue, pool, shape, &mut most));
        }
        if kept.held.as_ref().is_some_and(|uploaded| !uploaded.whole) {
            UNSENT.store(true, Ordering::Relaxed);
        }
        if let Some(pictures) = &mut kept.pictures {
            // A view of another size is drawn anew, whether or not all it
            // shows is on the card.
            if pictures.used != [width, height] {
                pictures.used = [width, height];
                pictures.stands = false;
                let used = [width as f32, height as f32, 0.0, 0.0];
                let bytes: Vec<u8> = used.into_iter().flat_map(f32::to_ne_bytes).collect();
                queue.write_buffer(&pictures.used_buffer, 0, &bytes);
            }
            kept.drawn = ready || !pictures.stands;
            pictures.stands |= ready;
        }
        // The blocks have one set of uniforms between them, after the rest.
        let blocks = self.blocks.as_ref().map(|blocks| Drawn {
            shape: blocks.first,
            placed: scaling(1.0),
            colour: blocks.colour,
            through: false,
            width: 1.0,
            some: None,
        });
        let count = self.drawn.len() + 1;
        if !kept.uniforms.as_ref().is_some_and(|u| u.room >= count) {
            kept.uniforms = Some(kept.uniforms(device, count));
        }

        let Eye {
            seen,
            fov,
            near,
            far,
        } = self.eye;
        let clip = multiply(
            perspective(fov, width as f32 / height as f32, near, far),
            seen,
        );
        // Every shape's uniforms are written in one go, each where its group
        // is bound from.
        let stride = kept.stride;
        let mut written = std::mem::take(&mut kept.written);
        written.clear();
        for drawn in self.drawn.iter().chain(&blocks) {
            let lines = [drawn.width * scale, width as f32, height as f32, 0.0];
            let floats = multiply(clip, drawn.placed)
                .into_iter()
                .chain(multiply(seen, drawn.placed))
                .flatten()
                .chain(drawn.colour)
                .chain(lines);
            let begins = written.len();
            written.extend(floats.flat_map(f32::to_ne_bytes));
            written.resize(begins + stride, 0);
        }
        if let Some(uniforms) = &kept.uniforms {
            queue.write_buffer(&uniforms.buffer, 0, &written);
        }
        kept.written = written;
    }

    fn render(
        &self,
        kept: &Kept,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip: &Rectangle<u32>,
    ) {
        let (Some(pictures), Some(uploaded), Some(uniforms)) =
            (&kept.pictures, &kept.held, &kept.uniforms)
        else {
            return;
        };
        if kept.drawn {
            let pipelines = kept.pipelines(pictures.samples);
            let (color_view, resolve_target, store) = match &pictures.sampled {
                Some(sampled) => (
                    sampled,
                    Some(&pictures.resolved_view),
                    wgpu::StoreOp::Discard,
                ),
                None => (&pictures.resolved_view, None, wgpu::StoreOp::Store),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bedev solids"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_view,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &pictures.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            let [width, height] = pictures.used;
            pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
            let blocks = |pass: &mut wgpu::RenderPass<'_>, blocks: &Blocks| {
                pass.set_pipeline(if blocks.colour[3] < 1.0 {
                    &pipelines.glass
                } else {
                    &pipelines.solid
                });
                let offset = kept.offset(self.drawn.len());
                pass.set_bind_group(0, &uniforms.group, &[offset]);
                for block in blocks.shown.iter() {
                    let Some(Held {
                        vertices,
                        indices: Some(indices),
                        count,
                        ..
                    }) = uploaded.whole(blocks.first + *block as usize)
                    else {
                        continue;
                    };
                    pass.set_vertex_buffer(0, vertices.slice(..));
                    pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..*count, 0, 0..1);
                }
            };
            for (index, drawn) in self.drawn.iter().enumerate() {
                if let Some(shown) = self.blocks.as_ref().filter(|b| b.after == index) {
                    blocks(&mut pass, shown);
                }
                let Some(shape) = uploaded.whole(drawn.shape).filter(|s| s.count > 0) else {
                    continue;
                };
                pass.set_pipeline(match (drawn.through, shape.indices.is_none()) {
                    (true, true) => &pipelines.lines_through,
                    (true, false) => &pipelines.faces_through,
                    (false, true) => &pipelines.lines,
                    (false, false) if drawn.colour[3] < 1.0 && shape.lit => &pipelines.glass,
                    (false, false) if drawn.colour[3] < 1.0 => &pipelines.faces,
                    (false, false) => &pipelines.solid,
                });
                pass.set_bind_group(0, &uniforms.group, &[kept.offset(index)]);
                pass.set_vertex_buffer(0, shape.vertices.slice(..));
                let [from, to] = drawn.some.unwrap_or([0, shape.count]);
                let to = to.min(shape.count);
                match &shape.indices {
                    Some(indices) => {
                        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(from.min(to)..to, 0, 0..1);
                    }
                    // A segment is two triangles, drawn once for each.
                    None => pass.draw(0..6, from.min(to)..to),
                }
            }
            if let Some(shown) = self.blocks.as_ref().filter(|b| b.after >= self.drawn.len()) {
                blocks(&mut pass, shown);
            }
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("bedev over"),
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
        let [x, y, width, height] = kept.place;
        pass.set_viewport(x, y, width, height, 0.0, 1.0);
        pass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
        pass.set_pipeline(&kept.over);
        pass.set_bind_group(0, &pictures.resolved, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// `a` after `b`: the matrix that does `b` to a point, then `a`.
pub fn multiply(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|column| {
        std::array::from_fn(|row| (0..4).map(|k| a[k][row] * b[column][k]).sum())
    })
}

pub fn translation(by: [f32; 3]) -> Matrix {
    let mut matrix = scaling(1.0);
    matrix[3] = [by[0], by[1], by[2], 1.0];
    matrix
}

fn scaling(by: f32) -> Matrix {
    std::array::from_fn(|column| {
        std::array::from_fn(|row| match (column == row, row) {
            (true, 3) => 1.0,
            (true, _) => by,
            _ => 0.0,
        })
    })
}

/// A turn of `angle` radians about `axis`, which need not be of length one.
pub fn turn(axis: [f32; 3], angle: f32) -> Matrix {
    let length = axis.iter().map(|a| a * a).sum::<f32>().sqrt();
    let n = axis.map(|a| a / length);
    let (sin, cos) = angle.sin_cos();
    std::array::from_fn(|column| {
        std::array::from_fn(|row| {
            if column == 3 || row == 3 {
                return if column == row { 1.0 } else { 0.0 };
            }
            // The part along the axis, the part across it, and the part
            // turned a quarter about it.
            let along = n[row] * n[column] * (1.0 - cos);
            let across = if row == column { cos } else { 0.0 };
            let quarter = match (row + 3 - column) % 3 {
                1 => n[(column + 2) % 3],
                2 => -n[(column + 1) % 3],
                _ => 0.0,
            };
            along + across + quarter * sin
        })
    })
}

/// A view looking down -Z with `fov` radians from top to bottom, whose depth
/// runs from 0 at `near` to 1 at `far`.
pub(crate) fn perspective(fov: f32, aspect: f32, near: f32, far: f32) -> Matrix {
    let f = 1.0 / (fov / 2.0).tan();
    [
        [f / aspect, 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, 0.0, far / (near - far), -1.0],
        [0.0, 0.0, near * far / (near - far), 0.0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: Matrix, p: [f32; 4]) -> [f32; 4] {
        std::array::from_fn(|row| (0..4).map(|k| m[k][row] * p[k]).sum())
    }

    fn near(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5)
    }

    #[test]
    fn a_quarter_turn_about_z_takes_x_to_y() {
        let turned = apply(
            turn([0.0, 0.0, 2.0], std::f32::consts::FRAC_PI_2),
            [1.0, 0.0, 0.0, 1.0],
        );
        assert!(near(turned, [0.0, 1.0, 0.0, 1.0]), "{turned:?}");
    }

    #[test]
    fn a_turn_leaves_its_axis_where_it_was() {
        let turned = apply(turn([1.0, 2.0, 3.0], 0.8), [1.0, 2.0, 3.0, 1.0]);
        assert!(near(turned, [1.0, 2.0, 3.0, 1.0]), "{turned:?}");
    }

    #[test]
    fn multiplying_does_the_right_hand_matrix_first() {
        let moved = apply(
            multiply(scaling(2.0), translation([1.0, 0.0, 0.0])),
            [0.0, 0.0, 0.0, 1.0],
        );
        assert!(near(moved, [2.0, 0.0, 0.0, 1.0]), "{moved:?}");
    }

    #[test]
    fn depth_runs_from_nought_at_the_near_plane_to_one_at_the_far() {
        let view = perspective(0.7, 1.5, 0.1, 50.0);
        for (z, depth) in [(-0.1, 0.0), (-50.0, 1.0)] {
            let at = apply(view, [0.0, 0.0, z, 1.0]);
            assert!((at[2] / at[3] - depth).abs() < 1e-5, "{at:?}");
        }
    }
}
