//! Runtime pose sampling. Clip changes snapshot the displayed local TRS, so
//! switching direction during a transition never snaps back to a bind pose.
use super::{
    check,
    data::{Document, Encoding},
    Result,
};
use crate::model::{Pose, STATES};
use glam::{Mat4, Quat, Vec3, Vec4};
use gltf_json::{
    accessor::Type,
    animation::{Interpolation, Property},
    validation::Checked::Valid,
};

#[derive(Clone, Copy, Default)]
struct Local {
    t: Vec3,
    q: Quat,
    s: Vec3,
}

fn rotation(value: Vec4) -> Result<Quat> {
    check(
        (0.75..1.25).contains(&value.length_squared()),
        "旋转四元数无效，请重新烘焙骨骼动画",
    )?;
    Ok(Quat::from_vec4(value.normalize()))
}

fn trs(node: &gltf_json::Node) -> Result<Local> {
    let v = if let Some(matrix) = node.matrix {
        let m = Mat4::from_cols_array(&matrix);
        check(
            m.is_finite() && m.determinant().abs() > 1e-14,
            "节点变换退化，请应用缩放后导出",
        )?;
        let (s, q, t) = m.to_scale_rotation_translation();
        Local {
            s,
            q: rotation(Vec4::from(q))?,
            t,
        }
    } else {
        Local {
            t: node.translation.unwrap_or([0.; 3]).into(),
            q: rotation(node.rotation.unwrap_or_default().0.into())?,
            s: node.scale.unwrap_or([1.; 3]).into(),
        }
    };
    check(
        v.t.is_finite()
            && v.s.is_finite()
            && v.s.abs().max_element() < 1e8
            && v.t.abs().max_element() < 1e8,
        "骨架坐标超出范围",
    )?;
    Ok(v)
}
struct Track {
    node: usize,
    path: Property,
    interpolation: Interpolation,
    times: Vec<f32>,
    keys: Vec<Vec4>,
}
impl Track {
    fn value(&self, time: f32) -> Vec4 {
        let cubic = self.interpolation == Interpolation::CubicSpline;
        let at = |i| if cubic { 3 * i + 1 } else { i };
        let len = self.times.len();
        if time <= self.times[0] {
            return self.keys[at(0)];
        }
        if time >= self.times[len - 1] {
            return self.keys[at(len - 1)];
        }
        let j = self.times.partition_point(|k| *k <= time);
        let span = self.times[j] - self.times[j - 1];
        let t = (time - self.times[j - 1]) / span;
        let (a, b) = (self.keys[at(j - 1)], self.keys[at(j)]);
        match self.interpolation {
            Interpolation::Step => a,
            Interpolation::Linear if self.path == Property::Rotation => {
                Vec4::from(Quat::from_vec4(a).slerp(Quat::from_vec4(b), t))
            }
            Interpolation::Linear => a.lerp(b, t),
            Interpolation::CubicSpline => {
                let (outgoing, incoming) = (self.keys[at(j - 1) + 1], self.keys[at(j) - 1]);
                let blend = t * t * (3. - 2. * t);
                let key =
                    a.lerp(b, blend) + (outgoing * (1. - t) - incoming * t) * (span * t * (1. - t));
                if self.path == Property::Rotation {
                    key.try_normalize().unwrap_or(a)
                } else {
                    key
                }
            }
        }
    }
}
pub(super) struct Clip {
    pub name: String,
    pub seconds: f64,
    start: f32,
    tracks: Vec<Track>,
}
impl Clip {
    fn sample(&self, locals: &mut [Local], phase: f64) {
        let t = self.start + (phase.clamp(0., 1.) * self.seconds) as f32;
        for tr in &self.tracks {
            let pose = &mut locals[tr.node];
            let value = tr.value(t);
            match tr.path {
                Property::Translation => pose.t = value.truncate(),
                Property::Scale => pose.s = value.truncate(),
                Property::Rotation => pose.q = Quat::from_vec4(value).normalize(),
                Property::MorphTargetWeights => {}
            }
        }
    }

    fn load_all(doc: &Document) -> Result<Vec<Self>> {
        use Property::*;
        let mut out: Vec<Self> = Vec::new();
        let (mut channels, mut keys_left) = (8192usize, 500_000usize);
        for (id, a) in doc.root.animations.iter().enumerate() {
            channels = channels
                .checked_sub(a.channels.len())
                .ok_or("动画超过 8192 条轨道，请删除多余通道")?;
            let name = a.name.as_deref().unwrap_or("").trim();
            check(
                name.chars().count() <= 128 && !name.chars().any(char::is_control),
                "动作名过长或包含控制字符",
            )?;
            let label = if name.is_empty() {
                format!("Clip {}", id + 1)
            } else {
                name.to_owned()
            };
            let mut name = label.clone();
            let mut suffix = 2;
            while out.iter().any(|clip| clip.name == name) {
                name = format!("{label} ({suffix})");
                suffix += 1;
            }
            let mut tracks = Vec::new();
            let mut seen = vec![[false; 3]; doc.root.nodes.len()];
            let (mut start, mut end) = (f32::INFINITY, 0f32);
            for c in &a.channels {
                let node = c.target.node.value();
                let sampler = a.samplers.get(c.sampler.value()).ok_or("动作采样器缺失")?;
                let (Valid(path), Valid(interpolation)) = (c.target.path, sampler.interpolation)
                else {
                    return Err("未知的动作轨道或插值方式".into());
                };
                let k = match path {
                    Translation => 0,
                    Rotation => 1,
                    Scale => 2,
                    MorphTargetWeights => return Err("暂不支持形态键，请改用骨骼或节点动画".into()),
                };
                check(
                    node < seen.len() && !seen[node][k],
                    "节点缺失或同一节点的同一通道有多条轨道",
                )?;
                seen[node][k] = true;
                let input = doc.rows(sampler.input, &[Type::Scalar], Encoding::Float)?;
                let shape = if path == Rotation {
                    Type::Vec4
                } else {
                    Type::Vec3
                };
                let values = doc.rows(sampler.output, &[shape], Encoding::Float)?;
                let cubic = interpolation == Interpolation::CubicSpline;
                check(
                    values.n == input.n * (if cubic { 3 } else { 1 }),
                    "动画输入与输出数量不一致",
                )?;
                keys_left = keys_left
                    .checked_sub(input.n)
                    .ok_or("模型超过 50 万个关键帧，请减少采样密度")?;
                let mut times = Vec::with_capacity(input.n);
                for i in 0..input.n {
                    let [t] = input.floats(i)?;
                    check(
                        t >= 0. && times.last().is_none_or(|prev| *prev < t),
                        "关键帧时间必须非负且严格递增",
                    )?;
                    times.push(t);
                }
                start = start.min(times[0]);
                end = end.max(times[input.n - 1]);
                let mut keys = Vec::with_capacity(values.n);
                for i in 0..values.n {
                    let mut v = Vec4::from(values.floats::<4>(i)?);
                    if path == Rotation && (!cubic || i % 3 == 1) {
                        v = rotation(v)?.into();
                    }
                    keys.push(v);
                }
                tracks.push(Track {
                    node,
                    path,
                    interpolation,
                    times,
                    keys,
                });
            }
            check(
                !tracks.is_empty() && end - start <= 120.,
                "单个动作应包含轨道且不超过 120 秒",
            )?;
            let seconds = if end > start {
                (end - start) as f64
            } else {
                1.
            };
            out.push(Clip {
                name,
                seconds,
                start,
                tracks,
            });
        }
        Ok(out)
    }
}

/// Palette entries 0..nodes are for rigid objects. Skins append joint entries
/// shared by all their primitives. Skinning is in world space, so the mesh
/// transform is deliberately not applied twice when a node carries a skin.
pub(super) struct Rig {
    pub active: Vec<bool>,
    pub palette: Vec<Mat4>,
    pub skin_range: Vec<std::ops::Range<usize>>,
    pub clips: Vec<Clip>,
    pub map: [Option<usize>; 15],
    order: Vec<usize>,
    parents: Vec<Option<usize>>,
    binds: Vec<(usize, Mat4)>,
    rest: Vec<Local>,
    from: Vec<Local>,
    pose: Vec<Local>,
    clock: Clock,
}
#[derive(Default)]
struct Clock {
    current: Option<usize>,
    slot: usize,
    fade_start: f64,
    fade_span: f64,
    phase: f64,
    outgoing: Option<Stride>,
    start: f64,
    last: Option<f64>,
    event: i32,
}

/// Share one footfall phase while the cadence changes. Integrating the
/// changing rate keeps the legs moving at both ends of the crossfade.
struct Stride {
    clip: usize,
    phase: f64,
    from_hz: f64,
    to_hz: f64,
}
impl Stride {
    fn at(&self, elapsed: f64, span: f64) -> f64 {
        let u = elapsed / span;
        let avg_hz = self.from_hz + (self.to_hz - self.from_hz) * u * u * (1. - 0.5 * u);
        (self.phase + elapsed * avg_hz).rem_euclid(1.)
    }
}
fn gait(i: usize) -> bool {
    matches!(i, 1 | 2 | 4 | 8 | 9)
}
fn slot(state: &str) -> usize {
    STATES.iter().position(|s| *s == state).unwrap_or(0)
}

impl Rig {
    pub fn new(doc: &Document) -> Result<Self> {
        let root = &doc.root;
        let count = root.nodes.len();
        let mut parents = vec![None; count];
        let mut rest = Vec::with_capacity(count);
        for (i, node) in root.nodes.iter().enumerate() {
            rest.push(trs(node)?);
            for child in node.children.iter().flatten() {
                let p = parents.get_mut(child.value()).ok_or("GLB 节点引用越界")?;
                check(p.replace(i).is_none(), "GLB 节点存在多个父节点")?;
            }
        }
        let mut order: Vec<_> = (0..count).filter(|&i| parents[i].is_none()).collect();
        let mut active = vec![root.scenes.is_empty(); count];
        if !root.scenes.is_empty() {
            let scene = root
                .scenes
                .get(root.scene.map_or(0, |id| id.value()))
                .ok_or("默认场景不存在")?;
            for n in &scene.nodes {
                *active.get_mut(n.value()).ok_or("场景根节点越界")? = true;
            }
        }
        for i in 0..count {
            let n = *order.get(i).ok_or("骨架节点存在循环引用")?;
            if let Some(parent) = parents[n] {
                active[n] |= active[parent];
            }
            order.extend(
                root.nodes[n]
                    .children
                    .iter()
                    .flatten()
                    .map(|child| child.value()),
            );
        }
        let mut binds = Vec::new();
        let mut skin_range = Vec::new();
        for skin in &root.skins {
            let len = skin.joints.len();
            check(
                len > 0 && len + binds.len() <= 256,
                "所有蒙皮合计最多 256 个关节",
            )?;
            let base = count + binds.len();
            skin_range.push(base..base + len);
            let inv = skin
                .inverse_bind_matrices
                .map(|id| doc.rows(id, &[Type::Mat4], Encoding::Float))
                .transpose()?;
            if let Some(inv) = inv {
                check(inv.n == len, "关节数和逆绑定矩阵数量不同")?
            }
            for (i, joint) in skin.joints.iter().enumerate() {
                check(joint.value() < count, "关节编号越界")?;
                let mat = if let Some(inv) = inv {
                    Mat4::from_cols_array(&inv.floats(i)?)
                } else {
                    Mat4::IDENTITY
                };
                binds.push((joint.value(), mat));
            }
        }
        let mut rig = Self {
            rest: rest.clone(),
            from: rest.clone(),
            pose: rest,
            order,
            parents,
            active,
            skin_range,
            palette: vec![Mat4::IDENTITY; count + binds.len()],
            binds,
            clips: Clip::load_all(doc)?,
            map: [None; 15],
            clock: Clock::default(),
        };
        rig.evaluate();
        check(
            rig.palette.iter().all(|m| m.is_finite()),
            "模型的骨架变换无效",
        )?;
        Ok(rig)
    }
    fn evaluate(&mut self) {
        for &i in &self.order {
            let p = self.pose[i];
            let local = Mat4::from_scale_rotation_translation(p.s, p.q, p.t);
            self.palette[i] = self.parents[i].map_or(local, |parent| self.palette[parent] * local);
        }
        for (i, (node, bind)) in self.binds.iter().enumerate() {
            self.palette[self.rest.len() + i] = self.palette[*node] * *bind;
        }
    }
    pub fn rebind(&mut self, names: &[String]) -> Result<()> {
        check(
            names.is_empty() || names.len() == 15,
            "需要完整的 15 项场景映射",
        )?;
        let mut map = [None; 15];
        for (i, name) in names.iter().enumerate() {
            if name.is_empty() {
                continue;
            }
            map[i] = Some(
                self.clips
                    .iter()
                    .position(|c| c.name == *name)
                    .ok_or_else(|| format!("找不到动作 {name}，请重新选择"))?,
            );
        }
        self.map = map;
        self.clock = Clock::default();
        Ok(())
    }
    pub fn duration(&self, state: &str) -> Option<f64> {
        let index = STATES.iter().position(|s| *s == state)?;
        Some(self.clips[self.map[index]?].seconds)
    }
    fn resolve(&self, slot: usize) -> Option<usize> {
        let choices: &[usize] = match slot {
            1 | 4 => &[1, 2, 8, 9, 4],
            2 | 8 => &[2, 8, 1, 9, 4],
            9 => &[8, 2, 1, 4],
            _ => &[],
        };
        self.map[slot]
            .or_else(|| choices.iter().find_map(|&i| self.map[i]))
            .or(self.map[0])
    }

    pub fn update(&mut self, p: &Pose) {
        let mut action = slot(if p.gate > 0. {
            "portal"
        } else {
            p.cue.unwrap_or(p.state)
        });
        let now = p.time.max(0.);
        let scrub = p.rig_phase >= 1.;
        let reset = scrub || self.clock.last.is_none_or(|prev| now < prev);
        let restart = p.cue.is_some() && self.clock.event != p.event;
        // Finish a click or wheel cue after the one-frame physical input ends.
        let previous = self.clock.slot;
        if !reset
            && p.cue.is_none()
            && matches!(previous, 3 | 5 | 6)
            && matches!(action, 0 | 1 | 2 | 8 | 9)
            && self.map[previous]
                .is_some_and(|i| now - self.clock.start < self.clips[i].seconds.min(3.))
        {
            action = previous;
        }
        let current = self.resolve(action);
        let c = &mut self.clock;
        let changed = current != c.current || restart;
        if reset {
            *c = Clock::default();
        } else if changed {
            self.from.copy_from_slice(&self.pose);
            // Only advance an unblended stride. A mid-transition interruption
            // starts from the exact displayed snapshot instead of a raw clip.
            let settled = c.last.is_some_and(|t| t - c.fade_start >= c.fade_span);
            let carry = settled && !restart && gait(previous) && (gait(action) || action == 0);
            let sync = gait(previous) && gait(action) && !restart;
            c.fade_span = match (previous, action) {
                (i, 0) if gait(i) => 0.20,
                (0, i) if gait(i) => 0.16,
                _ if sync => 0.16,
                _ => 0.12,
            };
            c.fade_start = now;
            c.outgoing = c.current.filter(|_| carry).map(|i| Stride {
                clip: i,
                phase: c.phase,
                from_hz: self.clips[i].seconds.recip(),
                to_hz: current
                    .filter(|_| sync)
                    .map_or(0., |j| self.clips[j].seconds.recip()),
            });
            c.start = now;
            if let Some(i) = current.filter(|_| sync) {
                let duration = self.clips[i].seconds;
                c.start -= c.phase * duration;
                if let Some(stride) = &c.outgoing {
                    // Hand the shared phase back to normal playback after the blend.
                    c.start += c.fade_span * 0.5 * (1. - duration * stride.from_hz);
                }
            }
        }
        c.last = (!scrub).then_some(now);
        c.event = p.event;
        c.slot = action;
        c.current = current;
        self.pose.copy_from_slice(&self.rest);
        let elapsed = now - c.fade_start;
        let stride = c.outgoing.as_ref().filter(|_| elapsed < c.fade_span);
        let step = stride.map(|s| s.at(elapsed, c.fade_span));
        if let Some(clip) = current.map(|i| &self.clips[i]) {
            c.phase = if scrub {
                p.rig_phase - 1.
            } else if action >= 11 && self.map[action].is_some() {
                p.free_phase
            } else if action == 10 && p.gate > 0. && self.map[10].is_some() {
                p.gate
            } else if let Some(phase) = step.filter(|_| gait(action)) {
                phase
            } else {
                ((now - c.start) / clip.seconds).rem_euclid(1.)
            };
            clip.sample(&mut self.pose, c.phase);
        }
        if elapsed < c.fade_span {
            if let (Some(stride), Some(phase)) = (stride, step) {
                self.from.copy_from_slice(&self.rest);
                self.clips[stride.clip].sample(&mut self.from, phase);
            }
            let w = (elapsed / c.fade_span) as f32;
            let w = w * w * (3. - 2. * w);
            for (pose, start) in self.pose.iter_mut().zip(&self.from) {
                pose.t = start.t.lerp(pose.t, w);
                pose.s = start.s.lerp(pose.s, w);
                pose.q = start.q.slerp(pose.q, w);
            }
        }
        self.evaluate();
    }
}
