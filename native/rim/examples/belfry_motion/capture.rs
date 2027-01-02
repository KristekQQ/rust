use super::{App, RenderTarget, RenderView, Result, Viewport};
use std::{
    io::Write,
    path::Path,
    process::{Child, Command, Stdio},
};

pub struct Capture {
    target: wgpu::Texture,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    buffer: wgpu::Buffer,
    device: wgpu::Device,
    queue: wgpu::Queue,
    movie: Child,
}
pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 720;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
impl Capture {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, file: &Path, fps: u32) -> Result<Self> {
        let (width, height, format) = (WIDTH, HEIGHT, FORMAT);
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Replay eye"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color = target.create_view(&Default::default());
        let (_depth, depth) = webgpu_wasm::render::depth::create(
            &device,
            width,
            height,
            wgpu::TextureFormat::Depth32Float,
        );
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Motion readback"),
            size: (WIDTH * HEIGHT * 4) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let movie = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-s",
                &format!("{width}x{height}"),
                "-r",
                &fps.to_string(),
                "-i",
                "pipe:0",
                "-c:v",
                "libx264",
                "-preset",
                "medium",
                "-crf",
                "19",
                "-movflags",
                "+faststart",
                "-pix_fmt",
                "yuv420p",
                "-an",
            ])
            .arg(file)
            .stdin(Stdio::piped())
            .spawn()?;
        Ok(Self {
            target,
            color,
            depth,
            buffer,
            device,
            queue,
            movie,
        })
    }
    pub fn frame(&mut self, app: &mut App, view: RenderView) -> Result<()> {
        let Self {
            target,
            color,
            depth,
            buffer,
            device,
            queue,
            movie,
        } = self;
        let (width, height, format, stride) = (WIDTH, HEIGHT, FORMAT, WIDTH * 4);
        let render_target = &RenderTarget {
            color: color,
            depth: depth,
            material_mask: false,
            auxiliary: None,
            color_format: format,
            depth_format: wgpu::TextureFormat::Depth32Float,
            width,
            height,
            viewport: Viewport::full(width, height),
            color_load: wgpu::LoadOp::Load,
            depth_load: wgpu::LoadOp::Clear(1.),
            depth_store: wgpu::StoreOp::Discard,
        };
        app.render(view, render_target, 1)?;
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        let (send, recv) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = send.send(result);
            });
        device.poll(wgpu::PollType::wait_indefinitely())?;
        recv.recv()??;
        movie
            .stdin
            .as_mut()
            .unwrap()
            .write_all(&buffer.slice(..).get_mapped_range()?)?;
        buffer.unmap();
        Ok(())
    }
    pub fn finish(mut self) -> Result<()> {
        if !self.movie.wait()?.success() {
            return Err("Encoding failed".into());
        }
        Ok(())
    }
}
