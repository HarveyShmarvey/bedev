//! The 3D view inside the window: drawn into a multisampled, depth-tested
//! picture of its own, which is then laid over what the window has drawn.

use std::collections::HashMap;
use std::sync::Arc;

use iced::wgpu;
use iced::widget::shader::{self, Viewport};
use iced::{mouse, Rectangle};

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
    let light = normalize(vec3<f32>(0.4, 0.7, 0.6));
    let shade = 0.25 + 0.75 * max(dot(normalize(lit.normal), light), 0.0);
    return vec4<f32>(scene.colour.rgb * shade * cover, cover);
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
@group(0) @binding(1) var nearest: sampler;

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
    return textureSample(picture, nearest, across.uv);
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
}

/// The pictures one frame is drawn through, all of one size.
struct Pictures {
    width: u32,
    height: u32,
    sampled: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// The samples of `sampled` brought to one colour a pixel.
    resolved: wgpu::BindGroup,
    resolved_view: wgpu::TextureView,
    /// True once a frame all of whose shapes were on the card is drawn in
    /// them.
    stands: bool,
}

/// The most bytes of shapes sent to the graphics card in one frame.
const SENT: usize = 1 << 20;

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
            room(device, shape)
        });
        held.send(queue, shape, most)
    }

    /// A shape, once it is sent whole.
    fn whole(&self, shape: usize) -> Option<&Held> {
        let (shape, held) = self.entries.get(shape)?;
        held.as_ref().filter(|held| held.sent == bytes(shape))
    }
}

/// What the view keeps on the graphics card between frames.
pub struct Kept {
    format: wgpu::TextureFormat,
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
    solid_layout: wgpu::BindGroupLayout,
    over: wgpu::RenderPipeline,
    over_layout: wgpu::BindGroupLayout,
    nearest: wgpu::Sampler,
    /// The shapes last handed over, as the card holds them.
    held: Option<Uploaded>,
    /// The uniforms of each shape a frame draws, with the group that binds
    /// them. As many as the fullest frame so far drew.
    uniforms: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    pictures: Option<Pictures>,
    /// True when the frame is to be drawn anew. While a shape it shows is
    /// still being sent, the picture before it stays.
    drawn: bool,
    /// Where in the window the view stands, in physical pixels.
    place: [f32; 4],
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
                    has_dynamic_offset: false,
                    min_binding_size: None,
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
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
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
        let vertex = [wgpu::VertexBufferLayout {
            array_stride: (FLOATS * 4) as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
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
        let solid = pipeline(
            "bedev solid",
            &solid_layout,
            &shaded,
            &vertex,
            wgpu::PrimitiveTopology::TriangleList,
            None,
            hides(),
            Some(wgpu::Face::Back),
            SAMPLES,
        );
        let strips = module("bedev lines", LINE);
        let segment = [wgpu::VertexBufferLayout {
            array_stride: (SEGMENT * 4) as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
        }];
        let lines = pipeline(
            "bedev lines",
            &solid_layout,
            &strips,
            &segment,
            wgpu::PrimitiveTopology::TriangleList,
            None,
            hides(),
            None,
            SAMPLES,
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
                SAMPLES,
            )
        };
        let behind = wgpu::CompareFunction::Less;
        let always = wgpu::CompareFunction::Always;
        let faces = seen_through("bedev faces", &shaded, &vertex, behind, None);
        let faces_through = seen_through("bedev faces through", &shaded, &vertex, always, None);
        let lines_through = seen_through("bedev lines through", &strips, &segment, always, None);
        let glass = seen_through(
            "bedev glass",
            &shaded,
            &vertex,
            behind,
            Some(wgpu::Face::Back),
        );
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
            solid,
            lines,
            faces,
            faces_through,
            lines_through,
            glass,
            solid_layout,
            over,
            over_layout,
            nearest: device.create_sampler(&wgpu::SamplerDescriptor::default()),
            held: None,
            uniforms: Vec::new(),
            pictures: None,
            drawn: false,
            place: [0.0; 4],
        }
    }
}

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

/// Room on the card for a shape, with nothing of it sent.
fn room(device: &wgpu::Device, shape: &Shape) -> Held {
    let buffer = |label, usage, size: usize| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            // A buffer of no size cannot be bound.
            size: size.max(4) as u64,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    };
    let (vertices, indices) = sizes(shape);
    Held {
        vertices: buffer("bedev vertices", wgpu::BufferUsages::VERTEX, vertices),
        indices: (!shape.lines)
            .then(|| buffer("bedev indices", wgpu::BufferUsages::INDEX, indices)),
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

impl Kept {
    fn uniforms(&self, device: &wgpu::Device) -> (wgpu::Buffer, wgpu::BindGroup) {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bedev uniforms"),
            size: UNIFORMS as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bedev solid"),
            layout: &self.solid_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        (buffer, group)
    }

    fn pictures(&self, device: &wgpu::Device, width: u32, height: u32) -> Pictures {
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
        Pictures {
            width,
            height,
            sampled: picture("bedev sampled", self.format, SAMPLES, drawn),
            depth: picture("bedev depth", DEPTH, SAMPLES, drawn),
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
                        resource: wgpu::BindingResource::Sampler(&self.nearest),
                    },
                ],
            }),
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
        let scale = viewport.scale_factor();
        kept.place = [
            bounds.x * scale,
            bounds.y * scale,
            bounds.width * scale,
            bounds.height * scale,
        ];
        let (width, height) = (kept.place[2].round() as u32, kept.place[3].round() as u32);
        if width == 0 || height == 0 {
            kept.pictures = None;
            return;
        }
        let fits = |p: &Pictures| p.width == width && p.height == height;
        if !kept.pictures.as_ref().is_some_and(fits) {
            kept.pictures = Some(kept.pictures(device, width, height));
        }

        let mut most = SENT;
        let same = |uploaded: &Uploaded| Arc::ptr_eq(&uploaded.shapes, &self.shapes);
        if !kept.held.as_ref().is_some_and(same) {
            // A shape the card holds already is found by where it is kept,
            // so a long list that grows by a few costs no more than its
            // length.
            let prior = kept.held.take().map_or_else(Vec::new, |u| u.entries);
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
        if let Some(uploaded) = kept.held.as_mut().filter(|uploaded| !uploaded.whole) {
            let shown = self.drawn.iter().map(|drawn| drawn.shape);
            let blocks = self.blocks.iter().flat_map(|blocks| {
                let shown = blocks.shown.iter();
                shown.map(|block| blocks.first + *block as usize)
            });
            for shape in shown.chain(blocks) {
                ready &= uploaded.send(device, queue, shape, &mut most);
            }
            uploaded.whole = ready
                && (0..uploaded.entries.len())
                    .all(|shape| uploaded.send(device, queue, shape, &mut most));
        }
        if let Some(pictures) = &mut kept.pictures {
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
        while kept.uniforms.len() < self.drawn.len() + 1 {
            let more = kept.uniforms(device);
            kept.uniforms.push(more);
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
        for ((buffer, _), drawn) in kept.uniforms.iter().zip(self.drawn.iter().chain(&blocks)) {
            let lines = [drawn.width * scale, width as f32, height as f32, 0.0];
            let floats = multiply(clip, drawn.placed)
                .into_iter()
                .chain(multiply(seen, drawn.placed))
                .flatten()
                .chain(drawn.colour)
                .chain(lines);
            let bytes: Vec<u8> = floats.flat_map(f32::to_ne_bytes).collect();
            queue.write_buffer(buffer, 0, &bytes);
        }
    }

    fn render(
        &self,
        kept: &Kept,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip: &Rectangle<u32>,
    ) {
        let (Some(pictures), Some(uploaded)) = (&kept.pictures, &kept.held) else {
            return;
        };
        if kept.drawn {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bedev solids"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &pictures.sampled,
                    depth_slice: None,
                    resolve_target: Some(&pictures.resolved_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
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
            if let (Some(blocks), Some((_, group))) =
                (&self.blocks, kept.uniforms.get(self.drawn.len()))
            {
                pass.set_pipeline(&kept.solid);
                pass.set_bind_group(0, group, &[]);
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
            }
            for (drawn, (_, group)) in self.drawn.iter().zip(&kept.uniforms) {
                let Some(shape) = uploaded.whole(drawn.shape).filter(|s| s.count > 0) else {
                    continue;
                };
                pass.set_pipeline(match (drawn.through, shape.indices.is_none()) {
                    (true, true) => &kept.lines_through,
                    (true, false) => &kept.faces_through,
                    (false, true) => &kept.lines,
                    (false, false) if drawn.colour[3] < 1.0 && shape.lit => &kept.glass,
                    (false, false) if drawn.colour[3] < 1.0 => &kept.faces,
                    (false, false) => &kept.solid,
                });
                pass.set_bind_group(0, group, &[]);
                pass.set_vertex_buffer(0, shape.vertices.slice(..));
                match &shape.indices {
                    Some(indices) => {
                        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..shape.count, 0, 0..1);
                    }
                    // A segment is two triangles, drawn once for each.
                    None => {
                        let [from, to] = drawn.some.unwrap_or([0, shape.count]);
                        let to = to.min(shape.count);
                        pass.draw(0..6, from.min(to)..to);
                    }
                }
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
