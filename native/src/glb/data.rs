//! GLB container and bounded accessor views. Nothing follows a URI. Offsets,
//! strides and row counts are checked here before any decoder allocates.
use super::{check, Result};
use gltf_json::{
    accessor::{ComponentType as C, GenericComponentType, Type},
    buffer::View,
    validation::Checked::Valid,
    Accessor, Index, Root,
};

pub(super) struct Document<'a> {
    pub root: Root,
    blob: &'a [u8],
}

fn chunk<'a>(bytes: &mut &'a [u8], kind: &[u8; 4]) -> Result<&'a [u8]> {
    let (header, tail) = bytes
        .split_at_checked(8)
        .ok_or("GLB 缺少 JSON 或 BIN 数据块")?;
    let len = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
    check(
        &header[4..] == kind && len % 4 == 0,
        "GLB 数据块类型或对齐错误",
    )?;
    let (data, next) = tail.split_at_checked(len).ok_or("GLB 数据块被截断")?;
    *bytes = next;
    Ok(data)
}

impl<'a> Document<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self> {
        check(data.len() <= 12 * 1024 * 1024, "GLB 文件上限为 12 MiB")?;
        let (header, mut rest) = data.split_at_checked(12).ok_or("GLB 文件不完整")?;
        check(
            &header[..8] == b"glTF\x02\0\0\0" && header[8..] == (data.len() as u32).to_le_bytes(),
            "请导入完整的二进制 glTF 2.0 文件 (.glb)",
        )?;
        let json = chunk(&mut rest, b"JSON")?;
        check(
            json.len() <= 2 * 1024 * 1024,
            "模型元数据超过 2 MiB，请精简动画轨道",
        )?;
        let bin = chunk(&mut rest, b"BIN\0")?;
        check(rest.is_empty(), "仅支持单个内嵌 BIN 的 GLB")?;
        let root: Root =
            serde_json::from_slice(json).map_err(|_| "GLB 元数据无效，请从 Blender 重新导出")?;
        check(
            root.asset.version == "2.0"
                && root.buffers.len() == 1
                && root.buffers[0].uri.is_none()
                && root.images.iter().all(|im| im.uri.is_none()),
            "请使用 GLB 2.0 并将图像、缓冲区嵌入文件",
        )?;
        check(
            root.extensions_required.is_empty(),
            "模型依赖额外扩展，请关闭 Draco、Meshopt 和纹理压缩等选项",
        )?;
        check(
            !root.nodes.is_empty() && root.nodes.len() <= 512,
            "模型应包含 1–512 个节点",
        )?;
        check(
            root.animations.len() <= 128 && root.skins.len() <= 64,
            "最多导入 128 段动作和 64 套蒙皮",
        )?;
        check(
            root.images.len() <= 32 && root.materials.len() <= 256 && root.textures.len() <= 64,
            "贴图或材质数量过多，请先合并",
        )?;
        check(
            root.accessors.iter().all(|a| a.sparse.is_none()),
            "请在 Blender 关掉稀疏访问器（Sparse Accessor）",
        )?;
        let size = root.buffers[0].byte_length.0 as usize;
        check(
            size <= bin.len() && bin.len() - size <= 3,
            "GLB 内嵌缓冲区长度不符",
        )?;
        Ok(Self {
            root,
            blob: &bin[..size],
        })
    }

    pub fn view(&self, id: Index<View>) -> Result<(&View, &'a [u8])> {
        let view = self
            .root
            .buffer_views
            .get(id.value())
            .ok_or("GLB 视图编号错误")?;
        check(view.buffer.value() == 0, "缓冲区编号无效")?;
        let first = view.byte_offset.unwrap_or_default().0 as usize;
        let len = view.byte_length.0 as usize;
        let slice = self
            .blob
            .get(first..)
            .and_then(|b| b.get(..len))
            .ok_or("视图超出 GLB 数据范围")?;
        Ok((view, slice))
    }

    pub fn rows(
        &self,
        id: Index<Accessor>,
        shapes: &[Type],
        encoding: Encoding,
    ) -> Result<Rows<'a>> {
        let a = self
            .root
            .accessors
            .get(id.value())
            .ok_or("GLB 访问器编号错误")?;
        let (Valid(dtype), Valid(GenericComponentType(comp))) = (a.type_, a.component_type) else {
            return Err("GLB 访问器类型未知".into());
        };
        use C::*;
        let legal = match encoding {
            Encoding::Float => comp == F32 && !a.normalized,
            Encoding::Color => {
                comp == F32 && !a.normalized || matches!(comp, U8 | U16) && a.normalized
            }
            Encoding::Joints => matches!(comp, U8 | U16) && !a.normalized,
            Encoding::Indices => matches!(comp, U8 | U16 | U32) && !a.normalized,
        };
        check(
            legal && shapes.contains(&dtype),
            "访问器数值类型与动画或网格不匹配",
        )?;
        let (view, bytes) = self.view(a.buffer_view.ok_or("缺少 GLB 视图")?)?;
        let width = comp.size() * dtype.multiplicity();
        let stride = view.byte_stride.as_ref().map_or(width, |s| s.0);
        let n = a.count.0 as usize;
        let start = a.byte_offset.unwrap_or_default().0 as usize;
        let data = bytes.get(start..).ok_or("GLB 偏移无效")?;
        check(
            stride >= width
                && stride <= 252
                && stride % comp.size() == 0
                && data.len() >= width
                && n > 0
                && n - 1 <= (data.len() - width) / stride,
            "GLB 行数或步长越界",
        )?;
        let factor = if !a.normalized {
            1.
        } else if comp == U8 {
            1. / 255.
        } else {
            1. / 65535.
        };
        Ok(Rows {
            data,
            stride,
            n,
            comp,
            width,
            factor,
        })
    }
}
pub(super) enum Encoding {
    Float,
    Color,
    Joints,
    Indices,
}

/// Geometry and animation decoders additionally check matching column lengths.
/// Every row is read little-endian, including unaligned interleaved attributes.
#[derive(Clone, Copy)]
pub(super) struct Rows<'a> {
    data: &'a [u8],
    pub n: usize,
    width: usize,
    stride: usize,
    comp: C,
    factor: f32,
}
impl Rows<'_> {
    pub fn floats<const N: usize>(&self, i: usize) -> Result<[f32; N]> {
        let mut out = [1.; N]; // RGB colors default to opaque.
        let start = i * self.stride;
        let bytes = &self.data[start..start + self.width];
        for (j, b) in bytes.chunks_exact(self.comp.size()).enumerate() {
            let value = match self.comp {
                C::U8 => b[0] as f32,
                C::U16 => u16::from_le_bytes([b[0], b[1]]) as f32,
                C::F32 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                _ => return Err("GLB 分量无效".into()),
            };
            check(value.abs() <= 1e8, "模型含非有限数或过大的坐标")?;
            out[j] = value * self.factor;
        }
        Ok(out)
    }
    pub fn index(&self, i: usize) -> usize {
        let bytes = &self.data[i * self.stride..];
        match self.comp {
            C::U8 => bytes[0] as usize,
            C::U16 => u16::from_le_bytes([bytes[0], bytes[1]]) as usize,
            _ => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize,
        }
    }
}
