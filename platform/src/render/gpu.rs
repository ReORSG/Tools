use crate::path::invalid;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{self, Read},
};

const MAX_PIXELS: u64 = 12_000_000;
const MAX_TEXTURE_BYTES: usize = 96 * 1024 * 1024;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const SHADER: &str = r#"
struct Vertex { @builtin(position) pos: vec4f, @location(0) uv: vec2f, @location(1) tint: vec4f, @location(2) premultiply: f32 };
@vertex fn vs(@location(0) pos: vec2f, @location(1) uv: vec2f, @location(2) tint: vec4f, @location(3) premultiply: f32) -> Vertex {
    return Vertex(vec4f(pos, 0.0, 1.0), uv, tint, premultiply);
}
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@fragment fn fs(v: Vertex) -> @location(0) vec4f {
    let c = textureSample(tex, samp, v.uv) * v.tint;
    return vec4f(c.rgb * select(1.0, c.a, v.premultiply > 0.5), c.a);
}
"#;

struct Sprite {
    size: [u32; 2],
    affine: [f64; 6],
    tint: [u8; 4],
    blend: [u32; 2],
    pixels: Vec<u8>,
}

fn parse_sprites(
    request: &Value,
    viewport: [u32; 2],
    mut input: impl Read,
) -> io::Result<Vec<Sprite>> {
    let size = crate::number(request, "metadata_size")?;
    if size > 4 * 1024 * 1024 {
        return Err(invalid("GPU metadata exceeds limit"));
    }
    let mut metadata = vec![0; size];
    input.read_exact(&mut metadata)?;
    let entries: Vec<Value> = serde_json::from_slice(&metadata).map_err(io::Error::other)?;
    let mut total = 0usize;
    let mut sprites = Vec::new();
    for item in entries {
        let size: [u32; 2] =
            serde_json::from_value(item["size"].clone()).map_err(io::Error::other)?;
        let count = u64::from(size[0]) * u64::from(size[1]) * 4;
        if count == 0 || count > MAX_TEXTURE_BYTES as u64 {
            return Err(invalid("GPU texture exceeds limit"));
        }
        total = total
            .checked_add(count as usize)
            .ok_or_else(|| invalid("GPU texture budget exceeded"))?;
        if total > MAX_TEXTURE_BYTES {
            return Err(invalid("GPU texture budget exceeded"));
        }
        let mut pixels = vec![0; count as usize];
        input.read_exact(&mut pixels)?;
        let affine = if item["view"].is_object() {
            crate::affine::screen_matrix(
                &item,
                size.map(|n| n as usize),
                viewport.map(|n| n as usize),
            )?
        } else {
            serde_json::from_value(item["affine"].clone()).map_err(io::Error::other)?
        };
        let [a, b, c, d, _, _] = affine;
        if (a * d - b * c).abs() < 1e-10 {
            continue;
        }
        sprites.push(Sprite {
            size,
            pixels,
            affine,
            tint: serde_json::from_value(item["tint"].clone()).map_err(io::Error::other)?,
            blend: serde_json::from_value(item["blend"].clone()).map_err(io::Error::other)?,
        });
    }
    Ok(sprites)
}

fn factor(code: u32) -> io::Result<wgpu::BlendFactor> {
    use wgpu::BlendFactor as B;
    Ok(match code {
        0 => B::Zero,
        1 => B::One,
        768 => B::Src,
        769 => B::OneMinusSrc,
        770 => B::SrcAlpha,
        771 => B::OneMinusSrcAlpha,
        772 => B::DstAlpha,
        773 => B::OneMinusDstAlpha,
        774 => B::Dst,
        775 => B::OneMinusDst,
        776 => B::SrcAlphaSaturated,
        _ => return Err(invalid("Unsupported GPU blend factor")),
    })
}

fn vertices(sprite: &Sprite, [width, height]: [u32; 2]) -> Vec<u8> {
    let [a, b, c, d, tx, ty] = sprite.affine;
    let [w, h] = sprite.size.map(f64::from);
    let mut bytes = Vec::with_capacity(144);
    for (x, y, u, v) in [
        (0., 0., 0., 0.),
        (w, 0., 1., 0.),
        (0., h, 0., 1.),
        (w, h, 1., 1.),
    ] {
        // NDC = (2 * screen_x / viewport_width - 1, 1 - 2 * screen_y / viewport_height).
        let values = [
            (2. * (a * x + c * y + tx) / f64::from(width) - 1.) as f32,
            (1. - 2. * (b * x + d * y + ty) / f64::from(height)) as f32,
            u,
            v,
            f32::from(sprite.tint[0]) / 255.,
            f32::from(sprite.tint[1]) / 255.,
            f32::from(sprite.tint[2]) / 255.,
            f32::from(sprite.tint[3]) / 255.,
            if sprite.blend[0] == 1 { 1. } else { 0. },
        ];
        for value in values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

struct CachedTexture {
    bind: wgpu::BindGroup,
    bytes: usize,
    last_used: u64,
}

struct FrameTarget {
    size: [u32; 2],
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    readback: wgpu::Buffer,
}

type TextureKey = ([u32; 2], String);

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    shader: wgpu::ShaderModule,
    sampler: wgpu::Sampler,
    pipelines: HashMap<[u32; 2], wgpu::RenderPipeline>,
    textures: HashMap<TextureKey, CachedTexture>,
    texture_bytes: usize,
    sequence: u64,
    target: Option<FrameTarget>,
    vertices: Option<(usize, wgpu::Buffer)>,
}

impl Renderer {
    pub fn new() -> io::Result<Self> {
        let instance = wgpu::Instance::default();
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .ok_or_else(|| invalid("No compatible GPU adapter"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("Tools GPU"),
                required_features: wgpu::Features::empty(),
                required_limits: adapter.limits(),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            },
            None,
        ))
        .map_err(io::Error::other)?;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Ok(Self {
            device,
            queue,
            layout,
            shader,
            sampler,
            pipelines: HashMap::new(),
            textures: HashMap::new(),
            texture_bytes: 0,
            sequence: 0,
            target: None,
            vertices: None,
        })
    }
    fn pipeline(&mut self, blend: [u32; 2]) -> io::Result<()> {
        if self.pipelines.contains_key(&blend) {
            return Ok(());
        }
        let color = wgpu::BlendComponent {
            src_factor: factor(blend[0])?,
            dst_factor: factor(blend[1])?,
            operation: wgpu::BlendOperation::Add,
        };
        let alpha = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[&self.layout],
                push_constant_ranges: &[],
            });
        let pipeline = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 36,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Float32x4,3=>Float32],
                }],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
                    blend: Some(wgpu::BlendState {color,alpha}),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        self.pipelines.insert(blend, pipeline);
        Ok(())
    }
    fn texture(&self, size: [u32; 2], usage: wgpu::TextureUsages) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent(size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage,
            view_formats: &[],
        })
    }

    fn prepare_target(&mut self, size: [u32; 2]) {
        if self
            .target
            .as_ref()
            .is_some_and(|target| target.size == size)
        {
            return;
        }
        let texture = self.texture(
            size,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let view = texture.create_view(&Default::default());
        let aligned = (size[0] * 4).div_ceil(256) * 256;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Tools reusable readback"),
            size: u64::from(aligned) * u64::from(size[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        self.target = Some(FrameTarget {
            size,
            texture,
            view,
            readback,
        });
    }

    fn upload_vertices(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        if self
            .vertices
            .as_ref()
            .is_none_or(|(capacity, _)| *capacity < bytes.len())
        {
            let capacity = bytes
                .len()
                .checked_next_power_of_two()
                .ok_or_else(|| invalid("GPU vertex budget exceeded"))?;
            if capacity as u64 > self.device.limits().max_buffer_size {
                return Err(invalid("GPU vertex budget exceeded"));
            }
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Tools reusable vertices"),
                size: capacity as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.vertices = Some((capacity, buffer));
        }
        self.queue.write_buffer(
            &self.vertices.as_ref().expect("allocated vertices").1,
            0,
            bytes,
        );
        Ok(())
    }
    fn sprite_texture(&mut self, sprite: &Sprite) -> io::Result<wgpu::BindGroup> {
        self.image_texture(
            sprite.size,
            &sprite.pixels,
            crate::read::digest(&sprite.pixels),
        )
    }
    fn image_texture(
        &mut self,
        size: [u32; 2],
        pixels: &[u8],
        digest: String,
    ) -> io::Result<wgpu::BindGroup> {
        let key = (size, digest);
        self.sequence += 1;
        if let Some(entry) = self.textures.get_mut(&key) {
            entry.last_used = self.sequence;
            return Ok(entry.bind.clone());
        }
        let bytes = pixels.len();
        while self.texture_bytes + bytes > MAX_TEXTURE_BYTES {
            let oldest = self
                .textures
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone())
                .ok_or_else(|| invalid("GPU texture exceeds cache limit"))?;
            self.texture_bytes -= self.textures.remove(&oldest).expect("cached texture").bytes;
        }
        let texture = self.texture(
            size,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        self.queue.write_texture(
            texture.as_image_copy(),
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size[0] * 4),
                rows_per_image: Some(size[1]),
            },
            extent(size),
        );
        let texture_view = texture.create_view(&Default::default());
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        self.textures.insert(
            key,
            CachedTexture {
                bind: bind.clone(),
                bytes,
                last_used: self.sequence,
            },
        );
        self.texture_bytes += bytes;
        Ok(bind)
    }

    fn draw(&mut self, size: [u32; 2], sprites: &[Sprite]) -> io::Result<Vec<u8>> {
        self.prepare_target(size);
        let mut draws = Vec::new();
        let mut vertex_bytes = Vec::new();
        for sprite in sprites {
            if sprite
                .size
                .iter()
                .any(|&n| n > self.device.limits().max_texture_dimension_2d)
            {
                return Err(invalid("GPU sprite exceeds device limit"));
            }
            self.pipeline(sprite.blend)?;
            let bind = self.sprite_texture(sprite)?;
            let start = vertex_bytes.len() as u64;
            vertex_bytes.extend_from_slice(&vertices(sprite, size));
            draws.push((sprite.blend, bind, start..vertex_bytes.len() as u64));
        }
        self.upload_vertices(&vertex_bytes)?;
        let target = self.target.as_ref().expect("prepared frame");
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            for (blend, bind, vertex) in &draws {
                pass.set_pipeline(&self.pipelines[blend]);
                pass.set_bind_group(0, bind, &[]);
                pass.set_vertex_buffer(
                    0,
                    self.vertices
                        .as_ref()
                        .expect("uploaded vertices")
                        .1
                        .slice(vertex.clone()),
                );
                pass.draw(0..4, 0..1);
            }
        }
        self.readback(encoder)
    }
    fn readback(&self, mut encoder: wgpu::CommandEncoder) -> io::Result<Vec<u8>> {
        let target = self.target.as_ref().expect("prepared frame");
        let [width, height] = target.size;
        let stride = width * 4;
        let aligned = stride.div_ceil(256) * 256;
        let buffer = &target.readback;
        encoder.copy_texture_to_buffer(
            target.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(aligned),
                    rows_per_image: Some(height),
                },
            },
            extent([width, height]),
        );
        self.queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.device.poll(wgpu::Maintain::Wait);
        receiver
            .recv()
            .map_err(io::Error::other)?
            .map_err(io::Error::other)?;
        let mapped = buffer.slice(..).get_mapped_range();
        let mut pixels = Vec::with_capacity((stride * height) as usize);
        for row in mapped.chunks_exact(aligned as usize) {
            pixels.extend_from_slice(&row[..stride as usize]);
        }
        drop(mapped);
        buffer.unmap();
        crate::framebuffer::straight_alpha(&mut pixels);
        Ok(pixels)
    }
}

fn extent([width, height]: [u32; 2]) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

pub fn render(request: &Value, input: impl Read) -> io::Result<(Value, Vec<u8>)> {
    render_with(&mut Renderer::new()?, request, input)
}

pub fn render_with(
    renderer: &mut Renderer,
    request: &Value,
    input: impl Read,
) -> io::Result<(Value, Vec<u8>)> {
    let size: [u32; 2] =
        serde_json::from_value(request["dimensions"].clone()).map_err(io::Error::other)?;
    if size.contains(&0) || u64::from(size[0]) * u64::from(size[1]) > MAX_PIXELS {
        return Err(invalid("Invalid GPU framebuffer dimensions"));
    }
    let sprites = parse_sprites(request, size, input)?;
    if size
        .iter()
        .any(|&n| n > renderer.device.limits().max_texture_dimension_2d)
    {
        return Err(invalid("GPU framebuffer exceeds device limit"));
    }
    let pixels = renderer.draw(size, &sprites)?;
    Ok((json!({"size":pixels.len()}), pixels))
}

/// A resolved draw quad using the same clip-space vertex order as SceneLogic.
pub struct SceneQuad<'a> {
    pub size: [u32; 2],
    pub pixels: &'a [u8],
    pub digest: &'a str,
    pub vertices: [[f64; 4]; 6],
    pub tint: [f64; 4],
    pub blend: [u16; 2],
    pub scissor: [u32; 4],
}

impl Renderer {
    pub fn draw_scene(&mut self, size: [u32; 2], quads: &[SceneQuad<'_>]) -> io::Result<Vec<u8>> {
        let limit = self.device.limits().max_texture_dimension_2d;
        if size.contains(&0)
            || size.iter().any(|n| *n > limit)
            || u64::from(size[0]) * u64::from(size[1]) > MAX_PIXELS
        {
            return Err(invalid("Invalid Scene framebuffer dimensions"));
        }
        self.prepare_target(size);
        let mut draws = Vec::new();
        let mut vertex_bytes = Vec::new();
        let mut referenced = std::collections::HashSet::new();
        let mut total = 0u64;
        for quad in quads {
            let [x, y, w, h] = quad.scissor;
            if w == 0 || h == 0 {
                continue;
            }
            if x > size[0] || y > size[1] || w > size[0] - x || h > size[1] - y {
                return Err(invalid("Invalid Scene clip"));
            }
            let count = u64::from(quad.size[0]) * u64::from(quad.size[1]) * 4;
            if quad.size.contains(&0)
                || quad.size.iter().any(|n| *n > limit)
                || count > MAX_TEXTURE_BYTES as u64
                || count != quad.pixels.len() as u64
            {
                return Err(invalid("Invalid Scene texture"));
            }
            if referenced.insert((quad.size, quad.digest)) {
                total = total
                    .checked_add(count)
                    .ok_or_else(|| invalid("Scene texture budget exceeded"))?;
                if total > MAX_TEXTURE_BYTES as u64 {
                    return Err(invalid("Scene texture budget exceeded"));
                }
            }
            let blend = quad.blend.map(u32::from);
            self.pipeline(blend)?;
            let bind = self.image_texture(quad.size, quad.pixels, quad.digest.to_owned())?;
            let start = vertex_bytes.len() as u64;
            // The two authored triangles [0,2,1] and [1,2,3] form a four-vertex strip.
            for index in [0, 2, 1, 5] {
                for value in quad.vertices[index]
                    .into_iter()
                    .chain(quad.tint)
                    .chain([if blend[0] == 1 { 1.0 } else { 0.0 }])
                {
                    vertex_bytes.extend_from_slice(&(value as f32).to_le_bytes());
                }
            }
            draws.push((blend, bind, start..vertex_bytes.len() as u64, [x, y, w, h]));
        }
        self.upload_vertices(&vertex_bytes)?;
        let target = self.target.as_ref().expect("prepared frame");
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            for (blend, bind, vertex, [x, y, w, h]) in &draws {
                pass.set_pipeline(&self.pipelines[blend]);
                pass.set_bind_group(0, bind, &[]);
                pass.set_vertex_buffer(
                    0,
                    self.vertices
                        .as_ref()
                        .expect("uploaded vertices")
                        .1
                        .slice(vertex.clone()),
                );
                pass.set_scissor_rect(*x, *y, *w, *h);
                pass.draw(0..4, 0..1);
            }
        }
        self.readback(encoder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a native GPU adapter"]
    fn repeated_scene_draws_reuse_frame_allocations() {
        let mut renderer = Renderer::new().unwrap();
        let pixels = [64, 128, 192, 255];
        let quad = SceneQuad {
            size: [1, 1],
            pixels: &pixels,
            digest: "synthetic",
            vertices: [
                [-1., 1., 0., 0.],
                [-1., -1., 0., 1.],
                [1., -1., 1., 1.],
                [-1., 1., 0., 0.],
                [1., -1., 1., 1.],
                [1., 1., 1., 0.],
            ],
            tint: [1.; 4],
            blend: [770, 771],
            scissor: [0, 0, 640, 360],
        };
        let quads = [quad];
        let size = [640, 360];
        let first = renderer.draw_scene(size, &quads).unwrap();
        let target = renderer.target.as_ref().unwrap().texture.clone();
        let readback = renderer.target.as_ref().unwrap().readback.clone();
        let vertex = renderer.vertices.as_ref().unwrap().1.clone();
        println!("GPU stress process {}", std::process::id());
        for _ in 0..600 {
            assert_eq!(renderer.draw_scene(size, &quads).unwrap(), first);
            assert_eq!(renderer.target.as_ref().unwrap().texture, target);
            assert_eq!(renderer.target.as_ref().unwrap().readback, readback);
            assert_eq!(renderer.vertices.as_ref().unwrap().1, vertex);
            assert_eq!(renderer.textures.len(), 1);
        }
        renderer.draw_scene([800, 480], &quads).unwrap();
        assert_ne!(renderer.target.as_ref().unwrap().texture, target);
        assert_eq!(renderer.vertices.as_ref().unwrap().1, vertex);
    }
}
