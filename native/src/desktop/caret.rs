//! Observe foreground dialog and insertion-point geometry. No keyboard hook and no
//! text or window contents. Receive events on the resident message thread.
use super::*;
use windows_sys::Win32::UI::Accessibility::*;

unsafe extern "system" fn event(
    _: HWINEVENTHOOK,
    id: u32,
    _: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if id == EVENT_SYSTEM_FOREGROUND {
        signal(|e| e.focus = true);
    } else if object == OBJID_CARET {
        signal(|e| e.caret = true);
    }
}

unsafe fn watch(id: u32, thread: u32) -> HWINEVENTHOOK {
    SetWinEventHook(
        id,
        id,
        null_mut(),
        Some(event),
        0,
        thread,
        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
    )
}

#[derive(Default)]
pub(super) struct Caret {
    focus: HWINEVENTHOOK,
    location: HWINEVENTHOOK,
    thread: u32,
    enabled: bool,
    track_caret: bool,
    last: Option<(i32, i32)>,
}

unsafe fn release(hook: &mut HWINEVENTHOOK) {
    if !hook.is_null() {
        UnhookWinEvent(std::mem::replace(hook, null_mut()));
    }
}

impl Caret {
    // Rebind only on a foreground switch. A busy background browser cannot
    // force us to query every accessibility event on the desktop.
    pub(super) unsafe fn update(&mut self, enabled: bool, track_caret: bool, e: Pending) -> bool {
        if !enabled {
            if self.enabled {
                release(&mut self.focus);
                release(&mut self.location);
                *self = Self::default();
            }
            return false;
        }
        if self.enabled && self.track_caret == track_caret && !e.focus {
            return track_caret && e.caret;
        }
        if !self.enabled {
            self.enabled = true;
            self.focus = watch(EVENT_SYSTEM_FOREGROUND, 0);
        }
        release(&mut self.location);
        self.track_caret = track_caret;
        self.thread = if track_caret {
            GetWindowThreadProcessId(GetForegroundWindow(), null_mut())
        } else {
            0
        };
        if self.thread != 0 {
            self.location = watch(EVENT_OBJECT_LOCATIONCHANGE, self.thread);
        }
        self.last = None;
        track_caret || e.focus
    }

    unsafe fn position(&self) -> Option<(i32, i32)> {
        let mut info: GUITHREADINFO = zeroed();
        info.cbSize = size_of::<GUITHREADINFO>() as u32;
        if self.thread == 0
            || GetGUIThreadInfo(0, &mut info) == 0
            || info.hwndCaret.is_null()
            || GetWindowThreadProcessId(info.hwndCaret, null_mut()) != self.thread
        {
            return None;
        }
        let r = info.rcCaret;
        let mut pt = POINT {
            x: r.left,
            y: r.top.saturating_add(r.bottom.saturating_sub(r.top) / 2),
        };
        (ClientToScreen(info.hwndCaret, &mut pt) != 0).then_some((pt.x, pt.y))
    }

    pub(super) unsafe fn sample(&mut self, b: Bounds, focus: bool) -> Option<Option<(i32, i32)>> {
        let point = self.position().filter(|&(x, y)| {
            (b.left..b.right).contains(&(x as f64)) && (b.top..b.bottom).contains(&(y as f64))
        });
        if !focus && self.last == point {
            return None;
        }
        self.last = point;
        Some(point)
    }
}

/// Foreground changes are rare. Check only the newly active HWND, never
/// enumerate windows, read their titles, or install a mouse/keyboard hook.
pub(super) unsafe fn foreground_dialog(f: crate::scene::Input) -> Option<Bounds> {
    let hwnd = GetForegroundWindow();
    if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return None;
    }
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    let owned_popup = style & WS_POPUP != 0 && !GetWindow(hwnd, GW_OWNER).is_null();
    // Native dialogs use the predefined #32770 class. Also accept owned
    // popup windows from apps which draw custom dialogs.
    if !owned_popup && GetClassLongW(hwnd, GCW_ATOM) != 32770 {
        return None;
    }
    let mut r: RECT = zeroed();
    if GetWindowRect(hwnd, &mut r) == 0 {
        return None;
    }
    let (w, h) = ((r.right - r.left) as f64, (r.bottom - r.top) as f64);
    let b = f.bounds;
    let width = b.right - b.left;
    let height = b.bottom - b.top;
    if w < 112. * f.dpi as f64
        || h < 60. * f.dpi as f64
        || w > 0.85 * width
        || h > 0.82 * height
        || r.right as f64 <= b.left
        || r.left as f64 >= b.right
        || r.bottom as f64 <= b.top
        || r.top as f64 >= b.bottom
    {
        return None;
    }
    Some(Bounds {
        left: r.left as f64,
        top: r.top as f64,
        right: r.right as f64,
        bottom: r.bottom as f64,
    })
}

impl Drop for Caret {
    fn drop(&mut self) {
        unsafe {
            release(&mut self.focus);
            release(&mut self.location);
        }
    }
}
