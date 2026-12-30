//! Bounded, in-memory import of the Studio v1 PNG and action ZIP formats.
//! Only the active pet's trimmed, premultiplied frames survive loading.
use crate::model::Pose;
use crate::model::STATES as ACTIONS;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::sync::Arc;
use tiny_skia::{FilterQuality, IntRect, Pixmap, PixmapMut, PixmapPaint, Transform};
use zip::ZipArchive;

const MIB: usize = 1024 * 1024;
const MAX_SIDE: usize = 192;
const MAX_SHEETS: usize = 48;
const IDLE: usize = 0;
const WALK: usize = 1;
const RUN: usize = 2;
const CLICK: usize = 3;
const DRAG: usize = 4;
const ROLL: usize = 5;
const DIZZY: usize = 6;
const SLEEP: usize = 7;
const CHASE: usize = 8;
const BOOST: usize = 9;
const PORTAL: usize = 10;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    name: String,
    #[serde(default = "cell_size")]
    cell: usize,
    #[serde(default = "display_size")]
    size: u32,
    #[serde(default = "anchor")]
    anchor: [f64; 2],
    #[serde(default = "direction")]
    facing: String,
    #[serde(default = "frame_rate")]
    fps: u32,
    #[serde(default)]
    actions: BTreeMap<String, Timing>,
    // Bind a semantic slot to a physical strip. Values are never aliases
    // to other slots, so swapping click and drag cannot introduce cycles.
    #[serde(default)]
    slots: BTreeMap<String, String>,
}
fn sheet_key(s: &str) -> bool {
    if s.len() > 48
        || !s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        || !s
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    {
        return false;
    }
    // Keep keys portable to the Studio's Windows folder importer.
    let lower = s.to_ascii_lowercase();
    !(matches!(lower.as_str(), "con" | "prn" | "aux" | "nul")
        || lower.len() == 4
            && matches!(&lower[..3], "com" | "lpt")
            && lower.as_bytes()[3].is_ascii_digit())
}
fn cell_size() -> usize {
    128
}
fn display_size() -> u32 {
    58
}
fn anchor() -> [f64; 2] {
    [0.5, 0.5]
}
fn direction() -> String {
    "right".to_owned()
}
fn frame_rate() -> u32 {
    12
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Timing {
    // A missing key inherits the default. An explicit null is invalid in Studio.
    #[serde(default, deserialize_with = "explicit_fps")]
    fps: Option<u32>,
}

fn explicit_fps<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    u32::deserialize(d).map(Some)
}

struct Frame {
    bitmap: Pixmap,
    // Offset of the trimmed origin relative to the original, untrimmed anchor.
    offset: (f32, f32),
}
struct Track {
    frames: Vec<Frame>,
    fps: u32,
}
pub struct Media {
    tracks: [Option<Arc<Track>>; ACTIONS.len()],
    pixel_scale: f32,
    sticker: bool,
    facing: i8,
    last_sign: i8,
    current: usize,
    event: i32,
    last_time: f64,
    start: f64,
}

fn read_file(
    zip: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    limit: usize,
) -> Result<Vec<u8>, String> {
    let entry = zip.by_name(name).map_err(|_| format!("无法读取 {name}"))?;
    if entry.size() > limit as u64 {
        return Err(format!("{name} 太大"));
    }
    let length = entry.size() as usize;
    let mut output = Vec::with_capacity(length + 1);
    entry
        .take(length as u64 + 1)
        .read_to_end(&mut output)
        .map_err(|_| format!("{name} 解压失败"))?;
    if output.len() != length {
        return Err(format!("{name} 长度不符"));
    }
    Ok(output)
}

/// Average each cell separately, in premultiplied space. A sampling footprint
/// must never blend pixels from a different frame in the same strip.
struct Cell {
    bitmap: Pixmap,
    clear: bool,
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Cell {
    fn new(w: usize, h: usize) -> Result<Self, String> {
        Ok(Self {
            bitmap: Pixmap::new(w as u32, h as u32).ok_or("图像尺寸无效")?,
            clear: false,
            left: w,
            top: h,
            right: 0,
            bottom: 0,
        })
    }

    fn row(&mut self, y: usize, source: &Source<'_>, index: usize) {
        let w = self.bitmap.width() as usize;
        let pixels = self.bitmap.data_mut();
        let channels = source.channels;
        let nrows = source.rows.len() / source.stride;
        for x in 0..w {
            let sx = index * source.width + x * source.width / w;
            let ex = index * source.width + (x + 1) * source.width / w;
            let n = ((ex - sx) * nrows) as u32;
            let mut sums = [0u32; 4];
            for row in source.rows.chunks_exact(source.stride) {
                for color in row[sx * channels..ex * channels].chunks_exact(channels) {
                    let a = color[channels - 1] as u32;
                    if a == 0 {
                        self.clear = true;
                        continue;
                    }
                    sums[3] += a;
                    sums[0] += color[0] as u32 * a;
                    sums[1] += color[if channels == 4 { 1 } else { 0 }] as u32 * a;
                    sums[2] += color[if channels == 4 { 2 } else { 0 }] as u32 * a;
                }
            }
            if sums[3] == 0 {
                continue;
            }
            let pos = 4 * (y * w + x);
            let den = n * 255;
            for c in 0..3 {
                pixels[pos + c] = ((sums[c] + den / 2) / den) as u8;
            }
            pixels[pos + 3] = ((sums[3] + n / 2) / n).max(1) as u8;
            self.left = self.left.min(x);
            self.top = self.top.min(y);
            self.right = self.right.max(x + 1);
            self.bottom = self.bottom.max(y + 1);
        }
    }

    fn finish(self, index: usize, anchor: [f64; 2], transparent: bool) -> Result<Frame, String> {
        if self.right == 0 {
            return Err(format!("第 {} 帧完全透明", index + 1));
        }
        if transparent && !self.clear {
            return Err(format!("第 {} 帧缺少透明背景", index + 1));
        }
        // Preserve a one-pixel gutter for bilinear filtering.
        let mut image = self.bitmap;
        let (w, h) = (image.width() as usize, image.height() as usize);
        let left = self.left.saturating_sub(1);
        let top = self.top.saturating_sub(1);
        let right = (self.right + 1).min(w);
        let bottom = (self.bottom + 1).min(h);
        if left != 0 || top != 0 || right < w || bottom < h {
            let rect = IntRect::from_ltrb(left as i32, top as i32, right as i32, bottom as i32)
                .ok_or("裁切尺寸无效")?;
            image = image.clone_rect(rect).ok_or("无法裁切图片")?;
        }
        let offset = (
            left as f32 - anchor[0] as f32 * w as f32,
            top as f32 - anchor[1] as f32 * h as f32,
        );
        Ok(Frame {
            bitmap: image,
            offset,
        })
    }
}

struct Source<'a> {
    rows: &'a [u8],
    stride: usize,
    channels: usize,
    width: usize,
}

// The ZIP reader indexes by name. Check the advertised entry count before it
// allocates its index, then compare the resulting unique count to reject duplicates.
fn directory_entries(bytes: &[u8]) -> Result<usize, String> {
    const FOOTER: usize = 22;
    let start = bytes.len().saturating_sub(FOOTER + u16::MAX as usize);
    let end = bytes[start..]
        .windows(FOOTER)
        .enumerate()
        .rev()
        .find_map(|(i, record)| {
            if !record.starts_with(b"PK\x05\x06") {
                return None;
            }
            let comment = u16::from_le_bytes([record[20], record[21]]) as usize;
            (start + i + FOOTER + comment == bytes.len()).then_some(record)
        })
        .ok_or("ZIP 目录不完整")?;
    let count = u16::from_le_bytes([end[10], end[11]]) as usize;
    // One strip per state, pet.json, and an optional directory entry.
    if count > MAX_SHEETS + 2 || end[8..10] != end[10..12] {
        return Err("动画包需要单卷 ZIP，最多 48 张动作帧条".into());
    }
    Ok(count)
}

fn decode(
    bytes: &[u8],
    cell: Option<usize>,
    anchor: [f64; 2],
    budget: &mut usize,
) -> Result<(Vec<Frame>, usize), String> {
    let mut input = Cursor::new(bytes);
    let mut decoder = png::Decoder::new(&mut input);
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_limits(png::Limits { bytes: 24 * MIB });
    decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::STRIP_16);
    let info = decoder.read_header_info().map_err(|_| "PNG 文件头损坏")?;
    let (width, height) = (info.width as usize, info.height as usize);
    let count = if let Some(side) = cell {
        if height != side || width < side || width % side != 0 || width / side > 32 || width > 8192
        {
            return Err(format!(
                "每格应为 {side} × {side}，单行 1–32 格，宽度不超过 8192"
            ));
        }
        width / side
    } else {
        if width == 0 || height == 0 || width > 1024 || height > 1024 {
            return Err("贴纸尺寸上限为 1024 × 1024".into());
        }
        1
    };
    *budget = budget
        .checked_sub(width * height)
        .ok_or("动作帧总面积超过 16 兆像素")?;
    let mut reader = decoder.read_info().map_err(|_| "PNG 文件头损坏")?;
    if reader.info().animation_control.is_some() || reader.info().frame_control.is_some() {
        return Err("不支持 APNG，请导出 PNG 帧条".into());
    }
    let channels = match reader.output_color_type() {
        (png::ColorType::Rgba, png::BitDepth::Eight) => 4,
        (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight) => 2,
        _ => return Err("无法转换 PNG 颜色格式".into()),
    };
    let per_cell = width / count;
    let side = per_cell.max(height);
    let reduced = side.min(MAX_SIDE);
    let w = (per_cell * reduced / side).max(1);
    let h = (height * reduced / side).max(1);
    let mut cells = (0..count)
        .map(|_| Cell::new(w, h))
        .collect::<Result<Vec<_>, _>>()?;
    let stride = width * channels;
    // A normal 8192 x 512 atlas needs just 3 scanlines (96 KiB) while
    // downsampling. Only Adam7's scattered passes need a full decode buffer.
    let interlaced = reader.info().interlaced;
    let lines = if interlaced {
        height
    } else {
        height.div_ceil(h)
    };
    let mut pixels = vec![0u8; stride * lines];
    if interlaced {
        reader.next_frame(&mut pixels).map_err(|_| "PNG 解码失败")?;
    }
    for y in 0..h {
        let sy = y * height / h;
        let ey = (y + 1) * height / h;
        let rows = if interlaced {
            &pixels[sy * stride..ey * stride]
        } else {
            let group = &mut pixels[..(ey - sy) * stride];
            for row in group.chunks_exact_mut(stride) {
                reader
                    .read_row(row)
                    .map_err(|_| "PNG 解码失败")?
                    .ok_or("PNG 行数不完整")?;
            }
            &group[..]
        };
        let source = Source {
            rows,
            stride,
            channels,
            width: per_cell,
        };
        for (index, frame) in cells.iter_mut().enumerate() {
            frame.row(y, &source, index);
        }
    }
    if !interlaced && reader.next_row().map_err(|_| "PNG 数据不完整")?.is_some() {
        return Err("PNG 行数错误".into());
    }
    reader.finish().map_err(|_| "PNG 文件结尾损坏")?;
    drop(reader);
    if input.position() != bytes.len() as u64 {
        return Err("PNG 文件结尾存在无效数据".into());
    }
    let frames = cells
        .into_iter()
        .enumerate()
        .map(|(i, cell_data)| cell_data.finish(i, anchor, cell.is_some()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((frames, reduced))
}

impl Media {
    fn new(sticker: bool) -> Self {
        Self {
            tracks: std::array::from_fn(|_| None),
            pixel_scale: 1.0,
            sticker,
            facing: 0,
            last_sign: 1,
            current: IDLE,
            event: 0,
            last_time: f64::INFINITY,
            start: 0.0,
        }
    }

    pub fn sticker(bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.len() > 2 * MIB {
            return Err("贴纸不能超过 2 MiB".into());
        }
        let mut budget = MIB;
        let (frames, side) = decode(&bytes, None, anchor(), &mut budget)?;
        let mut media = Self::new(true);
        media.tracks[IDLE] = Some(Arc::new(Track { frames, fps: 0 }));
        media.pixel_scale = 46.0 / side as f32;
        Ok(media)
    }

    pub fn clips(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 12 * MIB {
            return Err("动画包不能超过 12 MiB".into());
        }
        let count = directory_entries(bytes)?;
        let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| "无法读取动画 ZIP")?;
        if zip.len() != count {
            return Err("动画包内文件重复或目录损坏".into());
        }
        let manifest = zip
            .file_names()
            .find(|path| path.rsplit('/').next() == Some("pet.json"))
            .ok_or("动画包缺少 pet.json")?
            .to_owned();
        let root = &manifest[..manifest.len() - "pet.json".len()];
        if root.starts_with('/') || root.contains("..") || root.contains('\\') || root.contains(':')
        {
            return Err("压缩包路径无效".into());
        }
        let mut sheets = Vec::new();
        for path in zip.file_names() {
            if path == manifest || path == root {
                continue;
            }
            let key = path
                .strip_prefix(root)
                .and_then(|s| s.strip_suffix(".png"))
                .filter(|key| sheet_key(key))
                .ok_or("动画包内只能存放同目录的动作帧条和 pet.json")?;
            if sheets.len() >= MAX_SHEETS
                || sheets.iter().any(|s: &String| s.eq_ignore_ascii_case(key))
            {
                return Err("动作帧条不得重名，最多 48 张".into());
            }
            sheets.push(key.to_owned());
        }
        if !sheets.iter().any(|k| k == "idle") {
            return Err("动画包缺少 idle.png".into());
        }
        let json = read_file(&mut zip, &manifest, 16384)?;
        let m: Manifest =
            serde_json::from_slice(json.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&json))
                .map_err(|e| format!("pet.json 格式错误：{e}"))?;
        if m.version != 1
            || m.name.trim().is_empty()
            || m.name.encode_utf16().count() > 32
            || !(32..=512).contains(&m.cell)
            || !(32..=90).contains(&m.size)
            || !m.anchor.iter().all(|v| (0.1..=0.9).contains(v))
            || !(1..=60).contains(&m.fps)
        {
            return Err("动画版本、名称、格子尺寸、锚点或帧率超出可用范围".into());
        }
        for (key, timing) in &m.actions {
            if !(ACTIONS.contains(&key.as_str()) || sheets.contains(key))
                || !(1..=60).contains(&timing.fps.unwrap_or(m.fps))
            {
                return Err(format!("动作或帧率不支持：{key}"));
            }
        }
        for (slot, source) in &m.slots {
            if !ACTIONS.contains(&slot.as_str()) || !sheets.contains(source) {
                return Err(format!("动作绑定无效：{slot} → {source}"));
            }
        }
        let mut media = Self::new(false);
        media.facing = match m.facing.as_str() {
            "left" => -1,
            "right" => 1,
            "fixed" => 0,
            _ => return Err("未知的 facing 方向".into()),
        };
        let mut budget = 16 * MIB;
        for key in sheets {
            if !ACTIONS.contains(&key.as_str()) && !m.actions.contains_key(&key) {
                return Err(format!("请在 actions 中声明自定义片段 {key}"));
            }
            let path = format!("{root}{key}.png");
            let png = read_file(&mut zip, &path, 6 * MIB)?;
            let (frames, side) = decode(&png, Some(m.cell), m.anchor, &mut budget)
                .map_err(|e| format!("{key}.png：{e}"))?;
            let fps = m.actions.get(&key).and_then(|a| a.fps).unwrap_or(m.fps);
            // Validate even unused strips, but only keep ones in use.
            // Multiple slots share both the decoded pixels and timing.
            let track = Arc::new(Track { frames, fps });
            for (i, slot) in ACTIONS.iter().enumerate() {
                if m.slots.get(*slot).map_or(*slot, String::as_str) == key {
                    media.tracks[i] = Some(Arc::clone(&track));
                }
            }
            media.pixel_scale = m.size as f32 / side as f32;
        }
        Ok(media)
    }

    fn track(&self) -> &Track {
        // Both constructors require an idle track and resolve every missing action to it.
        self.tracks[self.current]
            .as_ref()
            .expect("missing active track")
    }
    pub fn rate(&self) -> u32 {
        self.track().fps
    }
    pub fn playing_free_clip(&self) -> bool {
        self.current > PORTAL
    }
    pub fn duration(&self, key: &str) -> Option<f64> {
        let index = ACTIONS.iter().position(|k| *k == key)?;
        self.tracks[index]
            .as_ref()
            .filter(|track| track.fps > 0)
            .map(|track| track.frames.len() as f64 / track.fps as f64)
    }

    fn advance(&mut self, p: &Pose) -> usize {
        let restart = p.time < self.last_time || (p.event != self.event && p.cue.is_some());
        let mut next = if p.nap > 0.36 {
            SLEEP
        } else if p.grip > 0.24 {
            DRAG
        } else if p.speed > if self.current == RUN { 160.0 } else { 210.0 } {
            RUN
        } else if p.run > 0.18 {
            WALK
        } else {
            IDLE
        };
        if let Some(index) = crate::leisure::slot(p.state) {
            // A free clip owns its clock, so scrubbing or skipping a frame
            // never restarts the action or picks up a prior click.
            next = if self.tracks.get(index).is_some_and(Option::is_some) {
                index
            } else {
                IDLE
            };
        } else if p.state == "portal" && self.tracks[PORTAL].is_some() {
            // The frozen entry pose can still carry the click that opened the gate.
            next = PORTAL;
        } else if let Some(key) = p.cue {
            next = ACTIONS.iter().position(|&s| s == key).unwrap_or(IDLE);
        } else if !restart
            && matches!(self.current, CLICK | ROLL | DIZZY)
            && next != DRAG
            && (next != SLEEP || p.nap < 0.95)
        {
            let clip = self.track();
            if (p.time - self.start) * clip.fps as f64 + 1e-7 < clip.frames.len() as f64 {
                next = self.current;
            }
        }
        if p.cue.is_none() && matches!(next, IDLE | WALK | RUN) {
            // Missing optional strips preserve the ordinary speed thresholds.
            next = match p.state {
                "boost" if self.tracks[BOOST].is_some() => BOOST,
                "chase" | "boost" if self.tracks[CHASE].is_some() => CHASE,
                _ => next,
            };
        }
        if self.tracks[next].is_none() {
            next = if matches!(next, RUN | DRAG) && self.tracks[WALK].is_some() {
                WALK
            } else {
                IDLE
            };
        }
        if self.current != next || restart {
            // Keep the same supporting foot (or wing phase) on a speed
            // change. Explicit gestures and authored one-shots still restart.
            let mut offset = 0.;
            if !restart
                && p.cue.is_none()
                && matches!(self.current, WALK | RUN | CHASE | BOOST)
                && matches!(next, WALK | RUN | CHASE | BOOST)
            {
                let old = self.track();
                let phase =
                    ((p.time - self.start) * old.fps as f64 / old.frames.len() as f64).fract();
                let new = self.tracks[next].as_ref().unwrap();
                offset = phase * new.frames.len() as f64 / new.fps.max(1) as f64;
            }
            self.start = p.time - offset;
            self.current = next;
        }
        self.event = p.event;
        self.last_time = p.time;
        let dx = p.face.cos();
        if dx.abs() > 0.14 {
            self.last_sign = dx.signum() as i8;
        }
        let clip = self.track();
        let index = ((p.time - self.start).max(0.0) * clip.fps as f64 + 1e-7) as usize;
        if self.current > PORTAL {
            ((p.free_phase * clip.frames.len() as f64 + 1e-7) as usize).min(clip.frames.len() - 1)
        } else if self.current == PORTAL {
            // A short one-shot must not loop back to its entry pose at the exit.
            index.min(clip.frames.len() - 1)
        } else {
            index % clip.frames.len()
        }
    }

    pub fn draw(&mut self, surface: &mut PixmapMut<'_>, p: &Pose, x: f32, y: f32) {
        let mut tr = Transform::from_translate(x, y).pre_scale(p.scale, p.scale);
        if p.lift > 0.0 || p.squash > 0.0 {
            tr = tr.pre_rotate((12.0 * p.lean) as f32).pre_scale(
                (1.0 + 0.10 * p.squash + 0.035 * p.lift) as f32,
                (1.0 - 0.13 * p.squash + 0.07 * p.lift) as f32,
            );
        }
        let mut effect_transform = None;
        let index = if self.sticker {
            let run = p.run * (1.0 - p.nap) * (1.0 - p.lift);
            let bob = (p.time * 3.0).sin() * 0.5 - p.step.sin().abs() * 2.15 * run;
            let squeeze = (0.07 * p.hit + 0.055 * p.tuck) as f32;
            tr = tr
                .pre_translate(0.0, (bob + 3.0 * p.nap) as f32)
                .pre_rotate((p.roll.to_degrees() + 11.0 * p.dizzy * (p.time * 17.0).sin()) as f32)
                .pre_scale(1.0 + squeeze, 1.0 - squeeze);
            effect_transform = Some(tr);
            tr = tr
                .pre_rotate(
                    (5.0 * (p.time * 2.0).sin() + run * 8.0 * p.step.sin() + p.nap * 17.0) as f32,
                )
                .pre_scale(1.0 + 0.14 * p.nap as f32, 1.0 - 0.19 * p.nap as f32);
            0
        } else {
            let index = self.advance(p);
            if self.facing != 0 && self.facing != self.last_sign {
                tr = tr.pre_scale(-1.0, 1.0);
            }
            index
        };
        let frame = &self.track().frames[index];
        tr = tr
            .pre_scale(self.pixel_scale, self.pixel_scale)
            .pre_translate(frame.offset.0, frame.offset.1);
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        surface.draw_pixmap(0, 0, frame.bitmap.as_ref(), &paint, tr, None);
        if let Some(t) = effect_transform {
            crate::art::effects(surface, t, p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn offline_creator_chase_extensions_decode() {
        let pet = Media::clips(include_bytes!("../../examples/cat-chase.zip")).unwrap();
        assert!(pet.tracks[..=PORTAL].iter().all(Option::is_some));
        for (action, frames, rate) in [(CHASE, 16, 40), (BOOST, 16, 52), (PORTAL, 12, 24)] {
            let track = pet.tracks[action].as_ref().unwrap();
            assert_eq!((track.frames.len(), track.fps), (frames, rate));
        }
    }

    #[test]
    fn offline_creator_cat_has_all_eight_clips() {
        let pet = Media::clips(include_bytes!("../../examples/cat-walk.zip")).unwrap();
        for (i, (count, fps)) in [
            (8, 8),
            (24, 32),
            (16, 40),
            (6, 20),
            (6, 12),
            (12, 24),
            (10, 10),
            (8, 6),
        ]
        .iter()
        .enumerate()
        {
            let track = pet.tracks[i].as_ref().unwrap();
            assert_eq!((track.frames.len(), track.fps), (*count, *fps));
        }
    }

    fn rgba(w: u32, h: u32, pixels: &[u8]) -> Vec<u8> {
        let mut data = Vec::new();
        {
            let mut e = png::Encoder::new(&mut data, w, h);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            e.write_header().unwrap().write_image_data(pixels).unwrap();
        }
        data
    }

    fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for &(name, data) in files {
            if name.ends_with('/') {
                z.add_directory(name, options).unwrap();
                continue;
            }
            z.start_file(name, options).unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap().into_inner()
    }

    fn dot_strip(count: usize) -> Vec<u8> {
        let width = 32 * count;
        let mut pixels = vec![0; width * 32 * 4];
        for i in 0..count {
            let pos = (width * 16 + 32 * i + 16) * 4;
            pixels[pos..pos + 4].copy_from_slice(&[i as u8, 160, 32, 255]);
        }
        rgba(width as u32, 32, &pixels)
    }

    #[test]
    fn shared_custom_strip_has_its_own_clock_and_only_uses_mapped_slots() {
        let json = br#"{"version":1,"cell":32,"name":"extras","fps":8,
            "actions":{"blink_02":{"fps":20},"unused":{}},
            "slots":{"click":"blink_02","groom":"blink_02"}}"#;
        let two = dot_strip(2);
        let four = dot_strip(4);
        let mut m = Media::clips(&archive(&[
            ("pet.json", json),
            ("idle.png", &two),
            ("blink_02.png", &four),
            ("unused.png", &two),
        ]))
        .unwrap();
        assert_eq!(m.duration("click"), Some(0.2));
        assert_eq!(m.duration("groom"), Some(0.2));
        assert_eq!(m.duration("idle"), Some(0.25));
        assert_eq!(m.tracks.iter().flatten().count(), 3);
        let groom = ACTIONS.iter().position(|k| *k == "groom").unwrap();
        assert!(Arc::ptr_eq(
            m.tracks[CLICK].as_ref().unwrap(),
            m.tracks[groom].as_ref().unwrap()
        ));
        let p = Pose {
            state: "groom",
            free_phase: 0.52,
            ..Default::default()
        };
        assert_eq!(m.advance(&p), 2);
        assert_eq!(m.current, groom);
    }

    #[test]
    fn custom_strip_rejects_unbound_manifest_errors() {
        let sheet = dot_strip(2);
        for extra in [
            r#""slots":{"walk":"blink"}"#,
            r#""actions":{"blink":{}},"slots":{"unknown":"blink"}"#,
            r#""actions":{"blink":{}},"slots":{"groom":"missing"}"#,
            r#""actions":{"blink":{},"missing":{}}"#,
        ] {
            let manifest = format!(r#"{{"version":1,"cell":32,"name":"bad",{extra}}}"#);
            assert!(
                Media::clips(&archive(&[
                    ("pet.json", manifest.as_bytes()),
                    ("idle.png", &sheet),
                    ("blink.png", &sheet)
                ]))
                .is_err(),
                "{extra}"
            );
        }
    }

    #[test]
    fn full_chase_pack_shares_gait_phase_and_plays_portal_once() {
        let json = br#"{"version":1,"cell":32,"size":32,"name":"dots","fps":8,
            "actions":{"chase":{"fps":12},"boost":{"fps":16},"portal":{"fps":8}}}"#;
        let two = dot_strip(2);
        let four = dot_strip(4);
        let mut m = Media::clips(&archive(&[
            ("pet/", &[]),
            ("pet/pet.json", json),
            ("pet/idle.png", &two),
            ("pet/walk.png", &four),
            ("pet/run.png", &two),
            ("pet/click.png", &two),
            ("pet/drag.png", &two),
            ("pet/roll.png", &two),
            ("pet/dizzy.png", &two),
            ("pet/sleep.png", &two),
            ("pet/chase.png", &two),
            ("pet/boost.png", &four),
            ("pet/portal.png", &two),
        ]))
        .unwrap();
        let mut p = Pose {
            scale: 1.,
            run: 1.,
            speed: 120.,
            ..Default::default()
        };
        m.advance(&p);
        p.time = 0.25;
        for (state, track, index) in [("walk", WALK, 2), ("chase", CHASE, 1), ("boost", BOOST, 2)] {
            p.state = state;
            assert_eq!(m.advance(&p), index);
            assert_eq!(m.current, track);
        }
        p.time += 1. / 16.;
        assert_eq!(m.advance(&p), 3);
        p.cue = Some("click");
        m.advance(&p);
        assert_eq!(m.current, CLICK);
        p.state = "portal";
        assert_eq!(m.advance(&p), 0);
        assert_eq!(m.current, PORTAL);
        p.time += 0.30;
        p.cue = None;
        let mut surface = Pixmap::new(64, 64).unwrap();
        m.draw(&mut surface.as_mut(), &p, 32., 32.);
        assert_eq!(surface.pixel(32, 32).unwrap().red(), 1);
    }

    #[test]
    fn missing_boost_uses_authored_chase_or_legacy_gait() {
        let json = br#"{"version":1,"cell":32,"name":"dots"}"#;
        let strip = dot_strip(2);
        let files = [
            ("pet.json", json.as_slice()),
            ("idle.png", strip.as_slice()),
            ("run.png", strip.as_slice()),
            ("chase.png", strip.as_slice()),
        ];
        for (count, expected) in [(2, IDLE), (3, RUN), (4, CHASE)] {
            let mut m = Media::clips(&archive(&files[..count])).unwrap();
            let mut p = Pose {
                speed: 255.,
                state: "boost",
                ..Default::default()
            };
            m.advance(&p);
            assert_eq!(m.current, expected);
            p.state = "portal";
            p.speed = 0.;
            m.advance(&p);
            assert_eq!(m.current, IDLE);
        }
    }

    #[test]
    fn switching_between_authored_gaits_preserves_phase() {
        let mut m = Media::clips(include_bytes!("../../examples/cat-walk.zip")).unwrap();
        let mut p = Pose {
            run: 1.,
            speed: 100.,
            ..Default::default()
        };
        assert_eq!(m.advance(&p), 0);
        p.time = 0.375;
        assert_eq!(m.advance(&p), 12);
        p.speed = 255.;
        assert_eq!(m.advance(&p), 8);
        p.time += 0.1;
        p.speed = 120.;
        assert_eq!(m.advance(&p), 18);
    }

    #[test]
    fn bird_action_edges_frame_times_and_storage() {
        let mut m = Media::clips(include_bytes!("../../examples/蓝羽.zip")).unwrap();
        let bytes: usize = m
            .tracks
            .iter()
            .flatten()
            .flat_map(|t| &t.frames)
            .map(|f| f.bitmap.data().len())
            .sum();
        eprintln!("Bluebird frame pixels (bytes): {bytes}");
        assert!(bytes < 70 * 128 * 128 * 4);
        let mut p = Pose {
            scale: 1.0,
            ..Default::default()
        };
        let mut surface = Pixmap::new(128, 128).unwrap();
        for (index, (fps, count)) in [
            (8, 8),
            (16, 12),
            (20, 8),
            (20, 6),
            (12, 6),
            (24, 12),
            (10, 10),
            (6, 8),
        ]
        .into_iter()
        .enumerate()
        {
            p.cue = Some(ACTIONS[index]);
            p.event += 1;
            p.time += 1.0;
            let start = p.time;
            for i in 0..count {
                p.time = start + i as f64 / fps as f64;
                surface.data_mut().fill(0);
                m.draw(&mut surface.as_mut(), &p, 64.0, 64.0);
                assert!(surface.data().iter().any(|&b| b != 0));
                assert_eq!(m.current, index);
                assert_eq!(m.rate(), fps);
                assert_eq!(m.advance(&p), i);
            }
            assert_eq!(m.track().frames.len(), count);
        }
        p.cue = None;
        p.run = 1.0;
        for (speed, action) in [(235., RUN), (180., RUN), (160., WALK), (200., WALK)] {
            p.speed = speed;
            m.advance(&p);
            assert_eq!(m.current, action);
        }
        p.cue = Some("click");
        p.event += 1;
        assert_eq!(m.advance(&p), 0);
        p.cue = None;
        p.time += 0.25;
        assert_eq!(m.advance(&p), 5);
        assert_eq!(m.current, CLICK);
        p.time += 0.05;
        assert_eq!(m.advance(&p), 0);
        assert_eq!(m.current, WALK);
        p.grip = 0.4;
        m.advance(&p);
        assert_eq!(m.current, DRAG);
        p.nap = 0.5;
        m.advance(&p);
        assert_eq!(m.current, SLEEP);
    }

    #[test]
    fn trimmed_anchor_rgba_and_vertical_mirror_hysteresis() {
        let json = br#"{"version":1,"cell":32,"size":32,"name":"dots","anchor":[0.25,0.5]}"#;
        let mut buf = vec![0; 64 * 32 * 4];
        for (x, color) in [(12, [255, 0, 0, 128]), (44, [0, 0, 255, 255])] {
            let i = (64 * 16 + x) * 4;
            buf[i..i + 4].copy_from_slice(&color);
        }
        let png = rgba(64, 32, &buf);
        let mut m = Media::clips(&archive(&[
            ("pet/pet.json", json),
            ("pet/idle.png", &png),
            ("pet/walk.png", &png),
        ]))
        .unwrap();
        let mut p = Pose {
            time: 1.3,
            scale: 1.0,
            ..Default::default()
        };
        let mut surface = Pixmap::new(128, 128).unwrap();
        let mut draw = |m: &mut Media, p: &Pose, expected_x: usize, color: [u8; 4]| {
            surface.data_mut().fill(0);
            m.draw(&mut surface.as_mut(), p, 64.0, 64.0);
            let pos = (64 * 128 + expected_x) * 4;
            assert_eq!(surface.data()[pos..pos + 4], color);
        };
        draw(&mut m, &p, 68, [128, 0, 0, 128]);
        p.time += 1. / 12.;
        p.face = std::f64::consts::PI;
        draw(&mut m, &p, 59, [0, 0, 255, 255]);
        p.face = std::f64::consts::FRAC_PI_2;
        draw(&mut m, &p, 59, [0, 0, 255, 255]);
        p.speed = 650.0;
        m.advance(&p);
        assert_eq!(m.current, WALK);
        p.nap = 1.0;
        m.advance(&p);
        assert_eq!(m.current, IDLE);
    }

    #[test]
    fn exported_png_color_modes_are_premultiplied() {
        use png::ColorType::*;
        for (color, data, expected) in [
            (Rgb, vec![9, 43, 201], [9, 43, 201, 255]),
            (Grayscale, vec![129], [129, 129, 129, 255]),
            (GrayscaleAlpha, vec![128, 128], [64, 64, 64, 128]),
            (Indexed, vec![0], [128, 0, 0, 128]),
        ] {
            let mut png = vec![];
            {
                let mut e = png::Encoder::new(&mut png, 1, 1);
                e.set_color(color);
                if color == Indexed {
                    e.set_palette(vec![255, 0, 0]);
                    e.set_trns(vec![128]);
                }
                e.write_header().unwrap().write_image_data(&data).unwrap();
            }
            let m = Media::sticker(png).unwrap();
            assert_eq!(m.track().frames[0].bitmap.data(), expected);
        }
    }

    #[test]
    fn large_cells_never_sample_from_an_adjacent_frame() {
        let mut pixels = vec![0; 1024 * 512 * 4];
        for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
            if i / 1024 == 0 {
                continue;
            }
            pixel[if i % 1024 < 512 { 0 } else { 2 }] = 255;
            pixel[3] = 255;
        }
        let mut budget = MIB;
        let (frames, side) =
            decode(&rgba(1024, 512, &pixels), Some(512), anchor(), &mut budget).unwrap();
        assert_eq!(side, 192);
        assert_eq!(frames.len(), 2);
        for (f, forbidden) in frames.iter().zip([2, 0]) {
            assert_eq!(f.bitmap.width(), 192);
            assert!(f
                .bitmap
                .data()
                .chunks_exact(4)
                .all(|pixel| pixel[forbidden] == 0));
        }
    }

    #[test]
    fn sticker_is_reduced_and_invalid_assets_rejected() {
        let sticker = Media::sticker(rgba(512, 256, &vec![255; 512 * 256 * 4])).unwrap();
        assert_eq!(sticker.rate(), 0);
        let image = &sticker.track().frames[0].bitmap;
        assert_eq!((image.width(), image.height()), (192, 96));
        assert!(Media::sticker(rgba(1025, 1, &[255; 1025 * 4])).is_err());
        assert!(Media::sticker(rgba(1, 1, &[0; 4])).is_err());
        let mut trailing = rgba(1, 1, &[255; 4]);
        trailing.push(0);
        assert!(Media::sticker(trailing).is_err());
        assert!(Media::sticker(vec![0; 2 * MIB + 1]).is_err());
        assert!(Media::clips(&vec![0; 12 * MIB + 1]).is_err());
        let json = br#"{"version":1,"cell":32,"name":"dots"}"#;
        let png = rgba(32, 32, &[255; 32 * 32 * 4]);
        for (path, file) in [
            ("../pet.json", "../idle.png"),
            ("pet.json", "walk.png"),
            ("pet.json", "idle.png"),
        ] {
            assert!(Media::clips(&archive(&[(path, json), (file, &png)])).is_err());
        }
        let mut pixels = [0; 64 * 32 * 4];
        pixels[3] = 255;
        let png = rgba(64, 32, &pixels);
        assert!(Media::clips(&archive(&[("pet.json", json), ("idle.png", &png)])).is_err());
        assert!(decode(&png, Some(32), anchor(), &mut 1024).is_err());
    }
}
