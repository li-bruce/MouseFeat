//! Blender exports carry their own node hierarchy and named animation tracks.
//! Import owns all validation, decoding and resource limits. Only the compact
//! mesh and tracks survive into the desktop's render loop.
use crate::model::Pose;
use tiny_skia::PixmapMut;
mod animation;
mod data;
mod mesh;
mod raster;
#[cfg(test)]
mod tests;
mod texture;
type Result<T> = std::result::Result<T, String>;
fn check(ok: bool, message: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(message.to_owned())
    }
}

pub struct Model {
    rig: animation::Rig,
    mesh: mesh::Mesh,
    yaw: f32,
    canvas: raster::Canvas,
}

impl Model {
    pub fn load(bytes: &[u8], bindings: &[String], yaw: f32) -> Result<Self> {
        let doc = data::Document::parse(bytes)?;
        let rig = animation::Rig::new(&doc)?;
        let mesh = mesh::Mesh::new(&doc, &rig)?;
        let mut model = Self {
            rig,
            mesh,
            yaw: 0.,
            canvas: raster::Canvas::default(),
        };
        model.rebind(bindings, yaw)?;
        Ok(model)
    }
    pub fn rebind(&mut self, bindings: &[String], yaw: f32) -> Result<()> {
        check(
            (-180.0..=180.0).contains(&yaw),
            "朝向角度应在 -180 到 180 度之间",
        )?;
        self.rig.rebind(bindings)?;
        self.yaw = yaw.to_radians();
        Ok(())
    }
    #[allow(dead_code)] // queried by the workbench ABI
    pub fn clips(&self) -> Vec<(String, f64)> {
        self.rig
            .clips
            .iter()
            .map(|c| (c.name.clone(), c.seconds))
            .collect()
    }
    pub fn duration(&self, state: &str) -> Option<f64> {
        self.rig.duration(state)
    }
    pub fn draw(&mut self, dst: &mut PixmapMut<'_>, p: &Pose, x: f32, y: f32, outline: bool) {
        self.rig.update(p);
        self.canvas
            .paint(dst, &self.mesh, &mut self.rig, p, x, y, outline, self.yaw);
    }
}
