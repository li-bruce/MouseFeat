//! Convert the active scene to immutable, compact triangle batches once.
//! Runtime skinning uses a single palette and no source buffer or JSON.
use super::{
    animation::Rig,
    check,
    data::{Document, Encoding},
    Result,
};
use glam::{Mat4, Vec2, Vec3, Vec4};
use gltf_json::{
    accessor::Type,
    material::AlphaMode,
    mesh::{Mode, Semantic::*},
    validation::Checked::Valid,
};

pub(super) struct Vertex {
    pub pos: Vec4,
    pub normal: Vec4,
    pub rgb: Vec3,
    pub uv: Vec2,
    pub joints: [u16; 4],
    pub weights: [f32; 4],
    pub alpha: f32,
}
impl Vertex {
    pub fn skin(&self, palette: &[Mat4]) -> Mat4 {
        let [a, b, c, d] = self.joints;
        let [u, v, w, t] = self.weights;
        if u == 1. {
            return palette[a as usize];
        }
        let mut m = palette[a as usize] * u + palette[b as usize] * v;
        if w > 0. {
            m += palette[c as usize] * w;
        }
        if t > 0. {
            m += palette[d as usize] * t;
        }
        m
    }
}
pub(super) struct Batch {
    pub vertices: Vec<Vertex>,
    pub faces: Vec<[u16; 3]>,
    pub texture: Option<usize>,
    pub threshold: f32,
    pub double_sided: bool,
}
pub(super) struct Mesh {
    pub parts: Vec<Batch>,
    pub textures: super::texture::Textures,
    pub center: Vec3,
    pub scale: f32,
}
fn encode(v: f32) -> f32 {
    if v < 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    }
}

impl Mesh {
    pub fn new(doc: &Document, rig: &Rig) -> Result<Self> {
        let root = &doc.root;
        let mut parts = Vec::new();
        let (mut verts_left, mut tris_left) = (49152usize, 32768usize);
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = -low;
        for (node_index, node) in root.nodes.iter().enumerate() {
            if !rig.active[node_index] {
                continue;
            }
            let Some(id) = node.mesh else { continue };
            let mesh = root.meshes.get(id.value()).ok_or("网格编号越界")?;
            let skin = node
                .skin
                .map(|s| rig.skin_range.get(s.value()).ok_or("蒙皮不存在"))
                .transpose()?;
            for p in &mesh.primitives {
                check(parts.len() < 512, "网格批次数超过 512，请合并网格或材质")?;
                check(
                    matches!(p.mode, Valid(Mode::Triangles)) && p.targets.is_none(),
                    "仅支持三角形网格，不支持形态键",
                )?;
                let find = |key| p.attributes.get(&Valid(key)).copied();
                let pos = doc.rows(
                    find(Positions).ok_or("无顶点位置")?,
                    &[Type::Vec3],
                    Encoding::Float,
                )?;
                verts_left = verts_left
                    .checked_sub(pos.n)
                    .ok_or("顶点总数上限 49152，请先精简网格")?;
                let rows = |key, shapes: &[Type], encoding| -> Result<_> {
                    let col = find(key)
                        .map(|id| doc.rows(id, shapes, encoding))
                        .transpose()?;
                    check(col.is_none_or(|v| v.n == pos.n), "顶点属性的行数不一致")?;
                    Ok(col)
                };
                let normals = rows(Normals, &[Type::Vec3], Encoding::Float)?;
                let colors = rows(Colors(0), &[Type::Vec3, Type::Vec4], Encoding::Color)?;
                let joints = rows(Joints(0), &[Type::Vec4], Encoding::Joints)?;
                let weights = rows(Weights(0), &[Type::Vec4], Encoding::Color)?;
                check(
                    find(Joints(1)).is_none() && find(Weights(1)).is_none(),
                    "每个顶点最多受 4 个骨骼影响，请先限制权重数量",
                )?;
                let mat = p
                    .material
                    .map(|m| root.materials.get(m.value()).ok_or("材质不存在"))
                    .transpose()?;
                let pbr = mat.map(|m| &m.pbr_metallic_roughness);
                let factor = Vec4::from(pbr.map_or([1.; 4], |m| m.base_color_factor.0));
                let info = pbr.and_then(|m| m.base_color_texture.as_ref());
                let texture = info.map(|t| t.index.value());
                let uv = rows(
                    TexCoords(info.map_or(0, |t| t.tex_coord)),
                    &[Type::Vec2],
                    Encoding::Color,
                )?;
                check(
                    texture.is_none_or(|i| i < root.textures.len() && uv.is_some()),
                    "基色贴图或 UV 通道缺失",
                )?;
                let threshold = match mat.map(|m| m.alpha_mode) {
                    Some(Valid(AlphaMode::Mask)) => mat
                        .and_then(|m| m.alpha_cutoff.as_ref())
                        .map_or(0.5, |v| v.0),
                    Some(Valid(AlphaMode::Blend)) => 0.5,
                    _ => -1.,
                };
                let mut vertices = Vec::with_capacity(pos.n);
                for i in 0..pos.n {
                    let mut v = Vertex {
                        pos: Vec3::from(pos.floats::<3>(i)?).extend(1.),
                        normal: match normals {
                            Some(r) => Vec3::from(r.floats::<3>(i)?).extend(0.),
                            None => Vec4::ZERO,
                        },
                        uv: match uv {
                            Some(r) => r.floats::<2>(i)?.into(),
                            None => Vec2::ZERO,
                        },
                        rgb: Vec3::ONE,
                        alpha: 1.,
                        joints: [node_index as u16, 0, 0, 0],
                        weights: [1., 0., 0., 0.],
                    };
                    let color = match colors {
                        Some(r) => Vec4::from(r.floats::<4>(i)?) * factor,
                        None => factor,
                    };
                    check(
                        color.is_finite()
                            && color.min_element() >= 0.
                            && color.max_element() <= 1.001,
                        "材质或顶点色数值无效",
                    )?;
                    v.rgb = Vec3::new(encode(color.x), encode(color.y), encode(color.z)) * 255.;
                    v.alpha = color.w;
                    if let Some(range) = skin {
                        let joint = joints.ok_or("蒙皮缺少关节编号")?.floats::<4>(i)?;
                        let weights = weights.ok_or("蒙皮缺少骨骼权重")?.floats::<4>(i)?;
                        let sum = weights.iter().sum::<f32>();
                        check(
                            sum > 1e-7 && weights.iter().all(|w| *w >= 0.),
                            "存在未绑定顶点，请分配并归一化权重",
                        )?;
                        for k in 0..4 {
                            check((joint[k] as usize) < range.len(), "顶点的骨骼编号越界")?;
                            v.joints[k] = (range.start + joint[k] as usize) as u16;
                            v.weights[k] = weights[k] / sum;
                        }
                    }
                    let point = (v.skin(&rig.palette) * v.pos).truncate();
                    check(point.is_finite(), "网格的变换结果无效")?;
                    low = low.min(point);
                    high = high.max(point);
                    vertices.push(v);
                }
                let ids = p
                    .indices
                    .map(|i| doc.rows(i, &[Type::Scalar], Encoding::Indices))
                    .transpose()?;
                let count = ids.map_or(pos.n, |v| v.n);
                check(count % 3 == 0, "三角形索引数量应为 3 的倍数")?;
                tris_left = tris_left
                    .checked_sub(count / 3)
                    .ok_or("三角面上限 32768，请用精简修改器减少面数")?;
                let mut faces = Vec::with_capacity(count / 3);
                for i in (0..count).step_by(3) {
                    let idx = [i, i + 1, i + 2].map(|v| ids.map_or(v, |ids| ids.index(v)));
                    check(idx.iter().all(|&v| v < pos.n), "三角面引用了不存在的顶点")?;
                    if normals.is_none() {
                        let [a, b, c] = idx.map(|k| vertices[k].pos.truncate());
                        let n = (b - a).cross(c - a).extend(0.);
                        for k in idx {
                            vertices[k].normal += n;
                        }
                    }
                    faces.push(idx.map(|v| v as u16));
                }
                parts.push(Batch {
                    vertices,
                    faces,
                    texture,
                    threshold,
                    double_sided: mat.is_some_and(|m| m.double_sided),
                });
            }
        }
        let extent = (high - low).max_element();
        check(
            (1e-7..1e9).contains(&extent),
            "默认场景中没有可见尺寸的网格",
        )?;
        let textures = super::texture::Textures::new(doc, &parts)?;
        Ok(Self {
            parts,
            textures,
            center: (low + high) * 0.5,
            scale: 80. / extent,
        })
    }
}
