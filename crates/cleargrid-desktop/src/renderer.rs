#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use fontdue::{Font, FontSettings};
use wgpu::util::DeviceExt;
use winit::window::Window;

const ATLAS_SIZE: u32 = 1024;
const FONT_PX: f32 = 14.0;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct QuadVertex {
    pub pos: [f32; 2],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct TextVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

#[derive(Clone, Copy)]
struct GlyphEntry {
    uv_min: [f32; 2],
    uv_max: [f32; 2],
    width: f32,
    height: f32,
    xmin: f32,
    ymin: f32,
    advance: f32,
}

const QUAD_SHADER: &str = r#"
struct VSOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(@location(0) pos: vec2<f32>, @location(1) color: vec4<f32>) -> VSOut {
    var out: VSOut;
    out.pos = vec4<f32>(pos, 0.0, 1.0);
    out.color = color;
    return out;
}

@fragment
fn fs_main(in: VSOut) -> @location(0) vec4<f32> {
    return in.color;
}
"#;

const TEXT_SHADER: &str = r#"
@group(0) @binding(0) var atlas_tex: texture_2d<f32>;
@group(0) @binding(1) var atlas_samp: sampler;

struct VSOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
) -> VSOut {
    var out: VSOut;
    out.pos = vec4<f32>(pos, 0.0, 1.0);
    out.uv = uv;
    out.color = color;
    return out;
}

@fragment
fn fs_main(in: VSOut) -> @location(0) vec4<f32> {
    let alpha = textureSample(atlas_tex, atlas_samp, in.uv).r;
    return vec4<f32>(in.color.rgb, in.color.a * alpha);
}
"#;

pub struct GpuRenderer {
    pub surface: wgpu::Surface<'static>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub config: wgpu::SurfaceConfiguration,
    quad_pipeline: wgpu::RenderPipeline,
    text_pipeline: wgpu::RenderPipeline,
    atlas_tex: wgpu::Texture,
    atlas_bind_group: wgpu::BindGroup,
    font: Option<Font>,
    glyphs: HashMap<char, GlyphEntry>,
    cursor_x: u32,
    cursor_y: u32,
    row_h: u32,
    pub scale_factor: f32,
}

impl GpuRenderer {
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let scale_factor = window.scale_factor() as f32;

        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("create_surface failed: {e}"))?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| "no compatible GPU adapter found".to_owned())?;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("cleargrid-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            },
            None,
        ))
        .map_err(|e| format!("request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoNoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let quad_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("quad-shader"),
            source: wgpu::ShaderSource::Wgsl(QUAD_SHADER.into()),
        });
        let quad_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("quad-layout"),
            bind_group_layouts: &[],
            push_constant_ranges: &[],
        });
        let quad_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("quad-pipeline"),
            layout: Some(&quad_layout),
            vertex: wgpu::VertexState {
                module: &quad_shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<QuadVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &quad_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glyph-atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let atlas_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glyph-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("text-bgl"),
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
        let atlas_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("text-bg"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&atlas_samp),
                },
            ],
        });

        let text_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("text-shader"),
            source: wgpu::ShaderSource::Wgsl(TEXT_SHADER.into()),
        });
        let text_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("text-layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let text_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("text-pipeline"),
            layout: Some(&text_layout),
            vertex: wgpu::VertexState {
                module: &text_shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TextVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2,
                        1 => Float32x2,
                        2 => Float32x4
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &text_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let font = load_system_font();

        Ok(Self {
            surface,
            device,
            queue,
            config,
            quad_pipeline,
            text_pipeline,
            atlas_tex,
            atlas_bind_group,
            font,
            glyphs: HashMap::new(),
            cursor_x: 1,
            cursor_y: 1,
            row_h: 1,
            scale_factor,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32, scale_factor: f32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.scale_factor = scale_factor;
            self.surface.configure(&self.device, &self.config);
        }
    }

    fn ensure_glyph(&mut self, ch: char) -> Option<GlyphEntry> {
        if let Some(&e) = self.glyphs.get(&ch) {
            return Some(e);
        }
        let font = self.font.as_ref()?;
        let px = FONT_PX * self.scale_factor.clamp(1.0, 2.0);
        let (metrics, bitmap) = font.rasterize(ch, px);
        if metrics.width == 0 || metrics.height == 0 {
            let entry = GlyphEntry {
                uv_min: [0.0, 0.0],
                uv_max: [0.0, 0.0],
                width: 0.0,
                height: 0.0,
                xmin: 0.0,
                ymin: 0.0,
                advance: metrics.advance_width / self.scale_factor.clamp(1.0, 2.0),
            };
            self.glyphs.insert(ch, entry);
            return Some(entry);
        }

        let w = metrics.width as u32;
        let h = metrics.height as u32;
        if self.cursor_x + w + 2 >= ATLAS_SIZE {
            self.cursor_x = 1;
            self.cursor_y += self.row_h + 2;
            self.row_h = 1;
        }
        if self.cursor_y + h + 2 >= ATLAS_SIZE {
            return None;
        }

        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas_tex,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: self.cursor_x,
                    y: self.cursor_y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &bitmap,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );

        let sf = self.scale_factor.clamp(1.0, 2.0);
        let inv = 1.0 / ATLAS_SIZE as f32;
        let entry = GlyphEntry {
            uv_min: [self.cursor_x as f32 * inv, self.cursor_y as f32 * inv],
            uv_max: [
                (self.cursor_x + w) as f32 * inv,
                (self.cursor_y + h) as f32 * inv,
            ],
            width: w as f32 / sf,
            height: h as f32 / sf,
            xmin: metrics.xmin as f32 / sf,
            ymin: metrics.ymin as f32 / sf,
            advance: metrics.advance_width / sf,
        };
        self.cursor_x += w + 2;
        self.row_h = self.row_h.max(h);
        self.glyphs.insert(ch, entry);
        Some(entry)
    }

    pub fn push_text(
        &mut self,
        verts: &mut Vec<TextVertex>,
        text: &str,
        x_logical: f32,
        baseline_y_logical: f32,
        max_x_logical: f32,
        color: [f32; 4],
    ) {
        let vw = self.config.width as f32 / self.scale_factor;
        let vh = self.config.height as f32 / self.scale_factor;
        let mut pen_x = x_logical;

        for ch in text.chars() {
            if pen_x > max_x_logical {
                break;
            }
            let Some(g) = self.ensure_glyph(ch) else {
                continue;
            };
            if g.width > 0.0 && g.height > 0.0 {
                let x0 = pen_x + g.xmin;
                let y1 = baseline_y_logical - g.ymin;
                let y0 = y1 - g.height;
                let x1 = x0 + g.width;

                let ndc = |x: f32, y: f32| -> [f32; 2] {
                    [(x / vw) * 2.0 - 1.0, 1.0 - (y / vh) * 2.0]
                };
                let p00 = ndc(x0, y0);
                let p10 = ndc(x1, y0);
                let p01 = ndc(x0, y1);
                let p11 = ndc(x1, y1);
                let u0 = g.uv_min[0];
                let v0 = g.uv_min[1];
                let u1 = g.uv_max[0];
                let v1 = g.uv_max[1];

                verts.push(TextVertex { pos: p00, uv: [u0, v0], color });
                verts.push(TextVertex { pos: p10, uv: [u1, v0], color });
                verts.push(TextVertex { pos: p11, uv: [u1, v1], color });
                verts.push(TextVertex { pos: p00, uv: [u0, v0], color });
                verts.push(TextVertex { pos: p11, uv: [u1, v1], color });
                verts.push(TextVertex { pos: p01, uv: [u0, v1], color });
            }
            pen_x += g.advance;
        }
    }

    pub fn push_rect(&self, verts: &mut Vec<QuadVertex>, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        let vw = self.config.width as f32 / self.scale_factor;
        let vh = self.config.height as f32 / self.scale_factor;
        let x0 = (x / vw) * 2.0 - 1.0;
        let y0 = 1.0 - (y / vh) * 2.0;
        let x1 = ((x + w) / vw) * 2.0 - 1.0;
        let y1 = 1.0 - ((y + h) / vh) * 2.0;

        verts.push(QuadVertex { pos: [x0, y0], color });
        verts.push(QuadVertex { pos: [x1, y0], color });
        verts.push(QuadVertex { pos: [x1, y1], color });
        verts.push(QuadVertex { pos: [x0, y0], color });
        verts.push(QuadVertex { pos: [x1, y1], color });
        verts.push(QuadVertex { pos: [x0, y1], color });
    }

    pub fn render(&self, quads: &[QuadVertex], texts: &[TextVertex]) -> Result<(), wgpu::SurfaceError> {
        let frame = self.surface.get_current_texture()?;
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());

        let quad_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("quad-buf"),
            contents: bytemuck::cast_slice(quads),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let text_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("text-buf"),
            contents: bytemuck::cast_slice(texts),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("cleargrid-encoder"),
        });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cleargrid-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 1.0,
                            g: 1.0,
                            b: 1.0,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            if !quads.is_empty() {
                pass.set_pipeline(&self.quad_pipeline);
                pass.set_vertex_buffer(0, quad_buf.slice(..));
                pass.draw(0..quads.len() as u32, 0..1);
            }
            if !texts.is_empty() {
                pass.set_pipeline(&self.text_pipeline);
                pass.set_bind_group(0, &self.atlas_bind_group, &[]);
                pass.set_vertex_buffer(0, text_buf.slice(..));
                pass.draw(0..texts.len() as u32, 0..1);
            }
        }

        self.queue.submit(Some(encoder.finish()));
        frame.present();
        Ok(())
    }
}

fn load_system_font() -> Option<Font> {
    let candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\calibri.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/System/Library/Fonts/SFNS.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(font) = Font::from_bytes(bytes, FontSettings::default()) {
                return Some(font);
            }
        }
    }
    None
}
