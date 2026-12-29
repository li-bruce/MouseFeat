//! Base-color textures are decoded lazily per source image at import, never
//! while drawing. Limit decoded area before allocating; downsample large
//! art to a desktop-friendly mip level and share it across material slots.
use super::{check, data::Document, mesh::Batch, Result};
use glam::{Vec2, Vec4};
use gltf_json::{texture::WrappingMode, validation::Checked::Valid};
use zune_jpeg::{
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
    JpegDecoder,
};

struct Image {
    w: usize,
    h: usize,
    data: Vec<u8>,
}
#[derive(Clone, Copy)]
pub(super) struct Sampler<'a> {
    image: &'a Image,
    u: WrappingMode,
    v: WrappingMode,
}
pub(super) struct Textures {
    images: Vec<Option<Image>>,
    slots: Vec<Option<(usize, WrappingMode, WrappingMode)>>,
}
impl Textures {
    pub fn new(doc: &Document, parts: &[Batch]) -> Result<Self> {
        let root = &doc.root;
        let mut images: Vec<Option<Image>> = (0..root.images.len()).map(|_| None).collect();
        let mut slots = vec![None; root.textures.len()];
        let mut remaining = 2048 * 2048;
        for id in parts.iter().filter_map(|p| p.texture) {
            if slots[id].is_some() {
                continue;
            }
            let texture = &root.textures[id];
            let src = texture.source.value();
            let source = root.images.get(src).ok_or("基色图像不存在")?;
            if images[src].is_none() {
                let (view, bytes) = doc.view(source.buffer_view.ok_or("未找到内嵌基色图像")?)?;
                check(view.byte_stride.is_none(), "图像视图不能设置顶点步长")?;
                let image = match source.mime_type.as_ref().map(|m| m.0.as_str()) {
                    Some("image/png") => Image::png(bytes, &mut remaining)?,
                    Some("image/jpeg") => Image::jpeg(bytes, &mut remaining)?,
                    _ => return Err("仅支持嵌入 GLB 的 PNG 或 JPEG 基色贴图".into()),
                };
                images[src] = Some(image.reduce());
            }
            let (u, v) = if let Some(id) = texture.sampler {
                let sampler = root.samplers.get(id.value()).ok_or("贴图采样器缺失")?;
                let (Valid(u), Valid(v)) = (sampler.wrap_s, sampler.wrap_t) else {
                    return Err("未知的贴图环绕模式".into());
                };
                (u, v)
            } else {
                (WrappingMode::Repeat, WrappingMode::Repeat)
            };
            slots[id] = Some((src, u, v));
        }
        Ok(Self { images, slots })
    }
    pub fn sampler(&self, id: usize) -> Option<Sampler<'_>> {
        let (src, u, v) = self.slots[id]?;
        Some(Sampler {
            image: self.images[src].as_ref()?,
            u,
            v,
        })
    }
}
fn charge(w: usize, h: usize, remaining: &mut usize) -> Result<()> {
    check(
        (1..=2048).contains(&w) && (1..=2048).contains(&h),
        "贴图单边上限 2048 像素",
    )?;
    *remaining = remaining
        .checked_sub(w * h)
        .ok_or("所有基色贴图的面积上限为 2048 × 2048 像素")?;
    Ok(())
}

impl Image {
    fn jpeg(bytes: &[u8], remaining: &mut usize) -> Result<Self> {
        let opts = DecoderOptions::default()
            .set_max_width(2048)
            .set_max_height(2048)
            .jpeg_set_max_scans(48)
            .jpeg_set_max_metadata_size(1024 * 1024)
            .jpeg_set_out_colorspace(ColorSpace::RGBA);
        let mut input = JpegDecoder::new_with_options(ZCursor::new(bytes), opts);
        input
            .decode_headers()
            .map_err(|_| "JPEG 贴图文件头错误或超过 2048 像素")?;
        let (w, h) = input.dimensions().ok_or("JPEG 贴图尺寸无效")?;
        charge(w, h, remaining)?;
        let mut data = input.decode().map_err(|_| "JPEG 贴图损坏")?;
        if data.len() == w * h {
            data = data.into_iter().flat_map(|v| [v, v, v, 255]).collect();
        }
        check(data.len() == w * h * 4, "请将 JPEG 基色贴图转为 RGB")?;
        Ok(Self { w, h, data })
    }
    fn png(bytes: &[u8], remaining: &mut usize) -> Result<Self> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        decoder.set_limits(png::Limits {
            bytes: 24 * 1024 * 1024,
        });
        decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::STRIP_16);
        let info = decoder
            .read_header_info()
            .map_err(|_| "基色 PNG 文件头损坏")?;
        let (w, h) = (info.width as usize, info.height as usize);
        charge(w, h, remaining)?;
        let mut input = decoder.read_info().map_err(|_| "PNG 贴图无效")?;
        check(
            input.info().animation_control.is_none(),
            "不支持 APNG 基色贴图",
        )?;
        let mut data = vec![0; w * h * 4];
        let frame = input.next_frame(&mut data).map_err(|_| "PNG 贴图损坏")?;
        input.finish().map_err(|_| "PNG 贴图不完整")?;
        match frame.color_type {
            png::ColorType::GrayscaleAlpha => {
                for i in (0..w * h).rev() {
                    let (v, a) = (data[2 * i], data[2 * i + 1]);
                    data[4 * i..4 * i + 4].copy_from_slice(&[v, v, v, a]);
                }
            }
            png::ColorType::Rgba => {}
            _ => return Err("无法转换基色 PNG".into()),
        }
        Ok(Self { w, h, data })
    }
    fn reduce(mut self) -> Self {
        if self.w.max(self.h) <= 512 {
            return self;
        }
        let w = self.w.min(512);
        let h = self.h.min(512);
        // The output address never crosses the beginning of the next source
        // block, so resampling needs no second full-size pixel buffer.
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0u32; 4];
                let mut n = 0;
                for j in y * self.h / h..(y + 1) * self.h / h {
                    for i in x * self.w / w..(x + 1) * self.w / w {
                        let offset = (j * self.w + i) * 4;
                        for (k, s) in sum.iter_mut().enumerate() {
                            *s += self.data[offset + k] as u32;
                        }
                        n += 1;
                    }
                }
                let index = (y * w + x) * 4;
                self.data[index..index + 4].copy_from_slice(&sum.map(|s| ((s + n / 2) / n) as u8));
            }
        }
        self.data.truncate(w * h * 4);
        self.data.shrink_to_fit();
        Self {
            w,
            h,
            data: self.data,
        }
    }
}
impl Sampler<'_> {
    fn axis(t: f32, mode: WrappingMode, n: usize) -> (usize, usize, f32) {
        let t = match mode {
            WrappingMode::ClampToEdge => t.clamp(0., 1.),
            WrappingMode::MirroredRepeat => 1. - (t.rem_euclid(2.) - 1.).abs(),
            WrappingMode::Repeat => t - t.floor(),
        } * n as f32
            - 0.5;
        let first = t.floor();
        let last = n - 1;
        let i = if first < 0. && mode == WrappingMode::Repeat {
            last
        } else {
            (first as usize).min(last)
        };
        let j = if first + 1. >= n as f32 && mode == WrappingMode::Repeat {
            0
        } else {
            ((first + 1.) as usize).min(last)
        };
        (i, j, t - first)
    }
    pub fn color(&self, uv: Vec2) -> Vec4 {
        let image = self.image;
        let (x0, x1, k) = Self::axis(uv.x, self.u, image.w);
        let (y0, y1, l) = Self::axis(uv.y, self.v, image.h);
        let pixel = |x: usize, y: usize| {
            let offset = 4 * (y * image.w + x);
            let b = &image.data[offset..offset + 4];
            Vec4::new(b[0] as f32, b[1] as f32, b[2] as f32, b[3] as f32)
        };
        let top = pixel(x0, y0).lerp(pixel(x1, y0), k);
        let bottom = pixel(x0, y1).lerp(pixel(x1, y1), k);
        top.lerp(bottom, l) * (1. / 255.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grayscale_jpeg_and_texture_budget() {
        // One 8x8 neutral block. Zero DC, end of block, then byte padding.
        let mut jpeg = vec![255, 216, 255, 219, 0, 67, 0];
        jpeg.extend([1; 64]);
        jpeg.extend([255, 192, 0, 11, 8, 0, 8, 0, 8, 1, 1, 17, 0, 255, 196, 0, 38]);
        for tag in [0, 16] {
            jpeg.extend([tag, 1]);
            jpeg.extend([0; 16]);
        }
        jpeg.extend([255, 218, 0, 8, 1, 1, 0, 0, 63, 0, 63, 255, 217]);
        let mut remaining = 64;
        let pixels = Image::jpeg(&jpeg, &mut remaining).unwrap();
        assert_eq!(pixels.data.len(), 64 * 4);
        assert!(pixels
            .data
            .chunks_exact(4)
            .all(|p| p[0] == 128 && p[3] == 255));
        assert!(Image::jpeg(&jpeg, &mut remaining).is_err());
        assert!(charge(2049, 1, &mut usize::MAX.clone()).is_err());
    }
}
