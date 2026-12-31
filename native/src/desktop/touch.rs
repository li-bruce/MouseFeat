//! Opt-in contact with the resident 3D cat. The visible pet and pointer
//! windows always stay click-through. Only a tiny alpha-tested hit layer
//! can own a press, and only a press that started there can become a stroke.
use super::*;

mod hit;
use hit::{Layer, Silhouette};

type Point = (i32, i32);
const LEFT: u32 = RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_LEFT_BUTTON_UP;

#[derive(Default, Clone, Copy)]
pub(super) struct Contact {
    down: Option<(Point, u32)>,
    up: Option<Point>,
    cancel: bool,
}

struct Stroke {
    region: u32,
    origin: Point,
    scale: f32,
    reach: f32,
}

impl Stroke {
    fn move_to(&mut self, point: Point) {
        let dx = self.origin.0.abs_diff(point.0) as f32;
        let dy = self.origin.1.abs_diff(point.1) as f32;
        // The fur can be stroked in both directions. A return to the
        // starting point must not turn the gesture back into a tap.
        self.reach = self.reach.max((dx * dx + dy * dy) / self.scale.powi(2));
    }
    fn finish(self) -> Option<u32> {
        match self.reach {
            d if d > 70. * 70. => None,
            d if d >= 6. * 6. => Some(self.region + 2),
            _ => Some(self.region),
        }
    }
}

#[derive(Default)]
pub(super) struct Touch {
    pub(super) configured: bool,
    pub(super) suspended: bool,
    layer: Layer,
    last: Option<Silhouette>,
    anchor: Option<Point>,
    stroke: Option<Stroke>,
    // A cancelled physical press cannot turn into a new chase or tap.
    discard_left: bool,
    // Following a foreground switch the old target cannot silently reclaim
    // an unmoved cursor. A fresh approach is required.
    wait_for_exit: bool,
    pending: Option<u32>,
    last_down: Option<u32>,
}

impl Touch {
    pub(super) fn enabled(&self) -> bool {
        self.configured && !self.suspended
    }
    pub(super) fn hovering(&self) -> bool {
        self.anchor.is_some()
    }
    pub(super) fn reset(&mut self) {
        self.discard_left |= self.stroke.take().is_some();
        self.pending = None;
        self.anchor = None;
        self.last = None;
        self.layer.hide();
    }
    pub(super) fn suspend(&mut self, suspended: bool) {
        self.suspended = suspended;
        self.wait_for_exit = false;
        self.reset();
    }
    fn begin(&mut self, point: Point, time: u32) {
        if self.stroke.is_some() || self.discard_left {
            return;
        }
        if let Some((region, scale)) = self.layer.hit(point) {
            // Window and raw edges occasionally straddle two pump batches.
            // A late duplicate after the real release is not a second tap.
            if self
                .last_down
                .is_some_and(|last| time.wrapping_sub(last) < 45)
            {
                self.discard_left = true;
                return;
            }
            self.last_down = Some(time);
            self.stroke = Some(Stroke {
                region,
                scale,
                origin: point,
                reach: 0.,
            });
        }
    }
    fn end(&mut self, point: Point) {
        self.discard_left = false;
        if let Some(mut stroke) = self.stroke.take() {
            stroke.move_to(point);
            // Raw and window messages can report the same physical release.
            // Consume it exactly once, even when the frame deadline is later.
            self.pending = self.pending.or_else(|| stroke.finish());
        }
    }
    // Keep right / middle / wheel bindings independent. A contact must not
    // also be interpreted as a global tap, blank-space boost, or chase drag.
    fn edges(&mut self, e: &mut Pending) {
        let mut kept = 0;
        let mut contact = e.contact;
        for i in 0..e.len {
            let mut edge = e.edges[i];
            let point = (edge.x, edge.y);
            if edge.flags & RI_MOUSE_LEFT_BUTTON_DOWN != 0 {
                // RAWINPUT can arrive before WM_LBUTTONDOWN. Consult the
                // actual hit window at the edge position, never a new frame.
                if contact.down.is_some_and(|(p, _)| p == point) || self.layer.owns(point) {
                    self.begin(point, edge.time);
                } else {
                    self.layer.hide();
                }
                contact.down = None;
            }
            if edge.flags & LEFT != 0 && (self.stroke.is_some() || self.discard_left) {
                if edge.flags & RI_MOUSE_LEFT_BUTTON_DOWN != 0
                    && edge.flags & RI_MOUSE_RIGHT_BUTTON_DOWN == 0
                {
                    e.clicks = (e.clicks - 1).max(0);
                }
                if edge.flags & RI_MOUSE_LEFT_BUTTON_UP != 0 {
                    self.end(point);
                    contact.up = None;
                }
                edge.flags &= !LEFT;
            }
            if edge.flags != 0 {
                e.edges[kept] = edge;
                kept += 1;
            }
        }
        e.len = kept;
        if let Some((point, time)) = contact.down {
            self.begin(point, time);
        }
        if let Some(point) = contact.up {
            self.end(point);
        }
    }
    pub(super) unsafe fn poll(&mut self, e: &mut Pending, allowed: bool, reset: bool) -> bool {
        let was_enabled = self.enabled();
        self.configured = allowed;
        let esc = self.enabled() && GetAsyncKeyState(0x1b) < 0;
        let cancel = reset
            || e.focus && self.hovering()
            || e.display
            || e.overflow
            || e.contact.cancel
            || esc;
        if esc {
            self.suspended = true;
        }
        if cancel || !self.enabled() {
            if (e.focus || e.contact.cancel) && self.hovering() {
                self.wait_for_exit = true;
            }
            if was_enabled || self.hovering() {
                self.reset();
            }
            e.contact = Contact::default();
        }
        if self.hovering() || self.discard_left {
            self.edges(e);
            if let Some(stroke) = &mut self.stroke {
                let mut point = POINT { x: 0, y: 0 };
                if GetCursorPos(&mut point) != 0 {
                    stroke.move_to((point.x, point.y));
                }
            }
        }
        was_enabled && (cancel || !self.enabled())
    }
    /// Freeze only the follower's target. The pointer overlay keeps its real
    /// position, and an outside press always continues to the original app.
    pub(super) fn steer(&mut self, f: &mut Input, prev: Input, left: bool, right: bool) -> bool {
        let before = self.hovering();
        let actual = (f.x, f.y);
        if !left {
            self.discard_left = false;
            if self.stroke.is_some() {
                self.end(actual);
            }
        }
        f.down = right || (left && self.stroke.is_none() && !self.discard_left);
        let near = self.last.is_some_and(|s| s.near(actual, before));
        if self.last.is_some() && !near {
            self.wait_for_exit = false;
        }
        if self.enabled()
            && !f.down
            && !self.discard_left
            && !self.wait_for_exit
            && (near || self.stroke.is_some())
        {
            (f.x, f.y) = *self.anchor.get_or_insert((prev.x, prev.y));
        } else {
            self.anchor = None;
            self.layer.hide();
        }
        before != self.hovering() || self.pending.is_some()
    }
    pub(super) fn take(&mut self) -> Option<u32> {
        self.pending.take()
    }
    pub(super) unsafe fn present(&mut self, surface: &Surface, p: &Pose) {
        if !self.enabled() {
            return;
        }
        self.last = Silhouette::for_pose(p);
        if let Some(body) = self.last.filter(|_| self.hovering()) {
            if !self.layer.update(surface, body) {
                // Never leave an invisible blocker on allocation or GDI errors.
                self.suspend(true);
            }
        } else {
            self.layer.hide();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contact() -> Touch {
        let p = Pose {
            x: -345.,
            y: 421.,
            scale: 1.5,
            ..Default::default()
        };
        Touch {
            configured: true,
            last: Silhouette::for_pose(&p),
            ..Default::default()
        }
    }

    fn press(region: u32) -> Stroke {
        Stroke {
            region,
            origin: (-345, 421),
            scale: 1.5,
            reach: 0.,
        }
    }

    #[test]
    fn release_is_once_per_stroke_in_model_units() {
        for region in 1..=2 {
            let mut t = contact();
            t.stroke = Some(press(region));
            t.end((-337, 421));
            t.end((-289, 450));
            assert_eq!(t.take(), Some(region));
            assert_eq!(t.take(), None);
            t.stroke = Some(press(region));
            t.stroke.as_mut().unwrap().move_to((-354, 421));
            t.end((-345, 421));
            assert_eq!(t.take(), Some(region + 2));
            t.stroke = Some(press(region));
            t.end((-238, 421));
            assert_eq!(t.take(), None);
        }
    }

    #[test]
    fn outer_drag_passes_through_and_hover_has_hysteresis() {
        let mut t = contact();
        let prev = Input {
            x: -410,
            y: 421,
            ..Default::default()
        };
        let mut f = Input {
            x: -345,
            y: 421,
            ..prev
        };
        assert!(!t.steer(&mut f, prev, true, false));
        assert!(f.down && !t.hovering());
        assert!(t.steer(&mut f, prev, false, false));
        for x in [-343, -340, -310, -302, -339, -345] {
            f.x = x;
            assert!(!t.steer(&mut f, prev, false, false));
            assert_eq!((f.x, f.y), (prev.x, prev.y));
        }
        f.x = -267;
        assert!(t.steer(&mut f, prev, false, false));
        assert_eq!(f.x, -267);
    }

    #[test]
    fn cancelled_press_cannot_generate_a_drag_or_replay_click() {
        let mut t = contact();
        t.stroke = Some(press(1));
        t.suspend(true);
        let mut f = Input::default();
        t.steer(&mut f, Input::default(), true, false);
        assert!(!f.down);
        t.end((-345, 421));
        assert_eq!(t.take(), None);
        t.steer(&mut f, Input::default(), true, false);
        assert!(f.down);
    }

    #[test]
    fn contact_edges_preserve_other_commands() {
        let mut t = contact();
        t.stroke = Some(press(2));
        let mut e = Pending {
            len: 2,
            clicks: 1,
            ..Default::default()
        };
        e.edges[0].flags = RI_MOUSE_MIDDLE_BUTTON_DOWN;
        e.edges[1] = Edge {
            flags: RI_MOUSE_LEFT_BUTTON_UP | RI_MOUSE_RIGHT_BUTTON_DOWN,
            x: -345,
            y: 421,
            ..Default::default()
        };
        t.edges(&mut e);
        assert_eq!(e.len, 2);
        assert_eq!(e.edges[0].flags, RI_MOUSE_MIDDLE_BUTTON_DOWN);
        assert_eq!(e.edges[1].flags, RI_MOUSE_RIGHT_BUTTON_DOWN);
        assert_eq!(e.clicks, 1);
        assert_eq!(t.take(), Some(2));
    }
}
