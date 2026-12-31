//! A single reused, non-activating layered window. Win32 skips zero-alpha
//! pixels across processes. HTTRANSPARENT on its own is only thread-local.
use super::*;

const CLASS: *const u16 = w!("MouseFeat.Contact.1");

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as _,
        WM_LBUTTONDOWN | WM_LBUTTONUP => {
            let xy = GetMessagePos();
            let pt = (xy as i16 as i32, (xy >> 16) as i16 as i32);
            signal(|s| {
                s.input = true;
                if msg == WM_LBUTTONDOWN {
                    s.contact.down = Some((pt, GetMessageTime() as u32));
                } else {
                    s.contact.up = Some(pt);
                }
            });
            return 0;
        }
        WM_CANCELMODE | WM_CAPTURECHANGED | WM_KILLFOCUS => signal(|s| s.contact.cancel = true),
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

#[derive(Copy, Clone)]
pub(super) struct Silhouette {
    center: Point,
    scale: f32,
    dx: f32,
    dy: f32,
    inv_length: f32,
}
impl Silhouette {
    pub(super) fn for_pose(p: &Pose) -> Option<Self> {
        if !(0.1..=10.).contains(&p.scale) || p.portal > 0.01 || p.lift > 0.1 || p.grip > 0.1 {
            return None;
        }
        // Same orthographic tilt as Volume::camera. These two coarse regions
        // only classify opaque samples, never replace the actual silhouette.
        let (sin, cos) = (p.spine as f32).sin_cos();
        let (dx, dy) = (-26. * cos, 2. - 26. * 0.52269 * sin);
        Some(Self {
            center: (p.x.round() as i32, p.y.round() as i32),
            scale: p.scale,
            dx,
            dy,
            inv_length: (dx * dx + dy * dy).recip(),
        })
    }
    #[inline]
    fn region(self, point: Point, extra: f32) -> u32 {
        let x = (point.0 - self.center.0) as f32 / self.scale;
        let y = (point.1 - self.center.1) as f32 / self.scale;
        if x * x + (y + 3.).powi(2) <= (15. + extra).powi(2) {
            return 1;
        }
        let t = ((x * self.dx + y * self.dy) * self.inv_length).clamp(0., 1.);
        if (x - t * self.dx).powi(2) + (y - t * self.dy).powi(2) <= (13. + extra).powi(2) {
            2
        } else {
            0
        }
    }
    pub(super) fn near(self, point: Point, inside: bool) -> bool {
        // Enter before the normal crossing detector starts a sidestep.
        // Only the opaque core owns clicks, never this approach margin.
        self.region(point, if inside { 29. } else { 22. }) != 0
    }
}

#[derive(Default)]
pub(super) struct Layer {
    hwnd: HWND,
    mask: Option<Surface>,
    shown: Option<Silhouette>,
}
impl Layer {
    unsafe fn open(&mut self) -> bool {
        let instance = GetModuleHandleW(null());
        let mut class: WNDCLASSW = zeroed();
        class.lpfnWndProc = Some(proc);
        class.hInstance = instance;
        class.hCursor = LoadCursorW(null_mut(), IDC_HAND);
        class.lpszClassName = CLASS;
        if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return false;
        }
        self.hwnd = CreateWindowExW(
            EXTENDED & !WS_EX_TRANSPARENT,
            CLASS,
            w!("MouseFeat.Contact"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        !self.hwnd.is_null()
    }
    pub(super) fn hide(&mut self) {
        if self.shown.take().is_some() {
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
    pub(super) fn owns(&self, (x, y): Point) -> bool {
        self.shown.is_some() && unsafe { WindowFromPoint(POINT { x, y }) == self.hwnd }
    }
    pub(super) fn hit(&self, point: Point) -> Option<(u32, f32)> {
        let body = self.shown?;
        let mask = self.mask.as_ref()?;
        let x = point.0 - body.center.0 + mask.side / 2;
        let y = point.1 - body.center.1 + mask.side / 2;
        if !(0..mask.side).contains(&x) || !(0..mask.side).contains(&y) {
            return None;
        }
        // The mask stays resident and is updated on this same UI thread.
        let alpha = unsafe { *mask.bits.add(((y * mask.side + x) * 4 + 3) as usize) };
        (alpha != 0).then(|| (body.region(point, 0.), body.scale))
    }
    pub(super) unsafe fn update(&mut self, src: &Surface, body: Silhouette) -> bool {
        if src.opacity < 175 {
            self.hide();
            return true;
        }
        if self.hwnd.is_null() && !self.open() {
            return false;
        }
        let side = (2 * (40. * body.scale).ceil() as i32).min(src.side);
        if self.mask.as_ref().is_none_or(|s| s.side != side) {
            let Ok(mask) = Surface::new(side) else {
                return false;
            };
            self.mask = Some(mask);
        }
        let mask = self.mask.as_mut().unwrap();
        let pixels = slice::from_raw_parts(src.bits, (src.side * src.side * 4) as usize);
        let dst = slice::from_raw_parts_mut(mask.bits, (side * side * 4) as usize);
        let origin = POINT {
            x: body.center.0 - side / 2,
            y: body.center.1 - side / 2,
        };
        let base = src.side / 2 - side / 2;
        let mut visible = false;
        let threshold = (175 * 255_u32).div_ceil(u32::from(src.opacity)) as u8;
        for (y, row) in dst.chunks_exact_mut(4 * side as usize).enumerate() {
            let offset = ((base + y as i32) * src.side + base) as usize * 4;
            for (x, px) in row.chunks_exact_mut(4).enumerate() {
                let pt = (origin.x + x as i32, origin.y + y as i32);
                let hit = pixels[offset + 4 * x + 3] >= threshold && body.region(pt, 0.) != 0;
                visible |= hit;
                px.copy_from_slice(&[0, 0, 0, u8::from(hit)]);
            }
        }
        if !visible {
            self.hide();
            return true;
        }
        // One alpha level suffices for OS hit testing. No second pet draw,
        // desktop readback, focus transfer, input injection, or global hook.
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        if UpdateLayeredWindow(
            self.hwnd,
            null_mut(),
            &origin,
            &SIZE { cx: side, cy: side },
            mask.dc,
            &POINT { x: 0, y: 0 },
            0,
            &blend,
            ULW_ALPHA,
        ) == 0
        {
            return false;
        }
        if self.shown.replace(body).is_none() {
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        true
    }
}
impl Drop for Layer {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}
