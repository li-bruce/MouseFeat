//! The wire format stores bounded, editable strokes. Bake each painted
//! surface once on selection. Unpainted pets allocate no texture memory.
use super::*;
use serde::Deserialize;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Style {
    version: u8,
    eyes: String,
    nose: String,
    collar: String,
    charm: String,
    hat: String,
    strokes: Vec<Sketch>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Sketch {
    area: String,
    ink: String,
    size: u8,
    #[serde(rename = "XY")]
    points: Vec<u8>,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Hat {
    #[default]
    None,
    Flower,
    Crown,
}
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Charm {
    #[default]
    Bell,
    Bow,
    None,
}

#[derive(Default)]
pub(crate) struct Skin {
    pub(crate) slit: bool,
    pub(crate) nose: Option<Rgba>,
    pub(crate) collar: Option<Rgba>,
    pub(crate) hat: Hat,
    pub(crate) charm: Charm,
    pub(crate) face: Option<Layer>,
    pub(crate) body: Option<Layer>,
}
pub(crate) struct Layer(Pixmap);
fn color(s: &str) -> Option<Rgba> {
    (s.len() == 7 && s.starts_with('#') && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit))
        .then(|| rgb(s))
}

impl Skin {
    pub(crate) fn from_pet(pet: &Pet) -> Self {
        pet.coat
            .as_deref()
            .and_then(Self::parse)
            .unwrap_or_default()
    }
    fn parse(raw: &str) -> Option<Self> {
        if raw.len() > 32768 {
            return None;
        }
        let style: Style = serde_json::from_str(raw).ok()?;
        if style.version != 1 || style.strokes.len() > 64 {
            return None;
        }
        let mut value = Self {
            slit: match style.eyes.as_str() {
                "slit" => true,
                "round" => false,
                _ => return None,
            },
            nose: Some(color(&style.nose)?),
            collar: Some(color(&style.collar)?),
            hat: match style.hat.as_str() {
                "flower" => Hat::Flower,
                "crown" => Hat::Crown,
                "none" => Hat::None,
                _ => return None,
            },
            charm: match style.charm.as_str() {
                "bell" => Charm::Bell,
                "bow" => Charm::Bow,
                "none" => Charm::None,
                _ => return None,
            },
            ..Default::default()
        };
        let mut count = 0;
        for sketch in style.strokes {
            count += sketch.points.len();
            if count > 4096
                || sketch.points.is_empty()
                || sketch.points.len() % 2 != 0
                || sketch.points.iter().any(|v| *v > 100)
                || !(2..=24).contains(&sketch.size)
            {
                return None;
            }
            let ink = color(&sketch.ink)?;
            let layer = match sketch.area.as_str() {
                "face" => &mut value.face,
                "body" => &mut value.body,
                _ => return None,
            };
            let buffer = layer.get_or_insert_with(|| Layer(Pixmap::new(100, 100).unwrap()));
            let mut dots = sketch
                .points
                .chunks_exact(2)
                .map(|p| (p[0] as f32, p[1] as f32));
            let (x, y) = dots.next()?;
            let mut path = PathBuilder::new();
            path.move_to(x, y);
            let mut one = true;
            for (u, v) in dots {
                if (u, v) != (x, y) {
                    one = false
                }
                path.line_to(u, v);
            }
            let mut dst = buffer.0.as_mut();
            if one {
                let r = sketch.size as f32 * 0.5;
                fill(
                    &mut dst,
                    Transform::identity(),
                    &ellipse(x, y, r, r),
                    &solid(ink),
                );
            } else {
                stroke(
                    &mut dst,
                    Transform::identity(),
                    &path.finish()?,
                    ink,
                    sketch.size as f32,
                );
            }
        }
        for layer in [&mut value.face, &mut value.body].into_iter().flatten() {
            for (k, px) in layer.0.data_mut().chunks_exact_mut(4).enumerate() {
                let (x, y) = ((k % 100) as f32 - 49.5, (k / 100) as f32 - 49.5);
                if x * x + y * y > 2500. {
                    px.fill(0);
                }
            }
        }
        Some(value)
    }
}
impl Layer {
    pub(crate) fn flat(&self, dst: &mut PixmapMut<'_>, t: Transform) {
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        dst.draw_pixmap(
            0,
            0,
            self.0.as_ref(),
            &paint,
            t.pre_scale(0.02, 0.02).pre_translate(-50., -50.),
            None,
        );
    }

    // Return premultiplied colour; material shading only runs for painted texels.
    #[inline]
    pub(crate) fn sample(&self, x: f32, y: f32) -> Option<[u8; 4]> {
        if !(-1.0..1.0).contains(&x) || !(-1.0..1.0).contains(&y) {
            return None;
        }
        let u = ((x + 1.) * 50.) as usize;
        let v = ((y + 1.) * 50.) as usize;
        let k = (v.min(99) * 100 + u.min(99)) * 4;
        let bytes = &self.0.data()[k..k + 4];
        (bytes[3] > 0).then(|| [bytes[0], bytes[1], bytes[2], bytes[3]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_or_over_budget_paint_and_bakes_on_selection() {
        let mut pet: Pet =
            serde_json::from_str(include_str!("../../../pets/cat.pet.json")).unwrap();
        assert!(Skin::from_pet(&pet).face.is_none());
        let raw = r##"{"Version":1,"Eyes":"slit","Nose":"#D16F7F","Collar":"#30C09F","Charm":"bow","Hat":"flower","Strokes":[{"Area":"face","Ink":"#FF0022","Size":17,"XY":[50,50,70,80]}]}"##;
        let s = Skin::parse(raw).unwrap();
        assert_eq!(s.face.unwrap().sample(0., 0.), Some([255, 0, 34, 255]));
        assert!(s.body.is_none());
        for bad in [
            raw.replace("70,80", "70"),
            raw.replace("70,80", "70,101"),
            raw.replace("bow", "badge"),
            raw.replace("17", "30"),
            raw.repeat(300),
        ] {
            assert!(Skin::parse(&bad).is_none());
        }
        pet.coat = Some(raw.into());
        assert!(Skin::from_pet(&pet).slit);
    }
}
