//! Opt-in chase gestures use a local hit test only on completed clicks.
//! No polling, window text, cross-process buffers or stored screen images.
use super::*;
use windows_sys::Win32::UI::Controls::LVM_GETSELECTEDCOUNT;

unsafe fn class_name(window: HWND) -> String {
    let mut name = [0u16; 96];
    let n = GetClassNameW(window, name.as_mut_ptr(), name.len() as i32);
    String::from_utf16_lossy(&name[..n.max(0) as usize]).to_ascii_lowercase()
}

// On the shell desktop the wallpaper can be a photograph. Only ask whether
// Explorer has selected an icon; never fetch item data. Fail closed on timeout.
unsafe fn desktop_clear(window: HWND, name: &str) -> bool {
    let mut shell_pid = 0;
    let mut pid = 0;
    if GetWindowThreadProcessId(GetShellWindow(), &mut shell_pid) == 0
        || GetWindowThreadProcessId(window, &mut pid) == 0
        || shell_pid != pid
    {
        return false;
    }
    match name {
        "progman" | "workerw" | "shelldll_defview" => true,
        "syslistview32" if class_name(GetParent(window)) == "shelldll_defview" => {
            let mut selected = 0;
            SendMessageTimeoutW(
                window,
                LVM_GETSELECTEDCOUNT,
                0,
                0,
                SMTO_BLOCK | SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                4,
                &mut selected,
            ) != 0
                && selected == 0
        }
        _ => false,
    }
}

fn excluded(name: &str) -> bool {
    name.is_empty()
        || name.starts_with('#')
        || [
            "button",
            "edit",
            "toolbar",
            "taskbar",
            "traywnd",
            "combobox",
            "listbox",
            "listview",
            "treeview",
            "tabcontrol",
            "scrollbar",
            "menu",
            "hyperlink",
            "static",
        ]
        .iter()
        .any(|fragment| name.contains(fragment))
}

fn uniform(bgra: &[u8]) -> bool {
    let mut low = [255u8; 3];
    let mut high = [0u8; 3];
    for pixel in bgra.chunks_exact(4) {
        for channel in 0..3 {
            low[channel] = low[channel].min(pixel[channel]);
            high[channel] = high[channel].max(pixel[channel]);
            if high[channel] - low[channel] > 12 {
                return false;
            }
        }
    }
    !bgra.is_empty()
}

unsafe fn plain_patch(x: i32, y: i32, radius: i32) -> bool {
    let side = 2 * radius + 1;
    let Ok(surface) = Surface::new(side) else {
        return false;
    };
    let dc = GetDC(null_mut());
    if dc.is_null() {
        return false;
    }
    // SRCCOPY alone excludes the layered pet and pointer prop. At most
    // 49x49 pixels live for this call, and are discarded before returning.
    let copied = BitBlt(
        surface.dc,
        0,
        0,
        side,
        side,
        dc,
        x - radius,
        y - radius,
        SRCCOPY,
    );
    ReleaseDC(null_mut(), dc);
    copied != 0
        && GdiFlush() != 0
        && uniform(slice::from_raw_parts(
            surface.bits,
            (side * side * 4) as usize,
        ))
}

pub(super) unsafe fn at(edge: Edge, f: &Input) -> bool {
    let (x, y) = (edge.x, edge.y);
    let mut cursor: CURSORINFO = zeroed();
    cursor.cbSize = size_of::<CURSORINFO>() as u32;
    if x.abs_diff(f.x) > 6
        || y.abs_diff(f.y) > 6
        || GetCursorInfo(&mut cursor) == 0
        || cursor.flags != CURSOR_SHOWING
        || cursor.hCursor.is_null()
        || cursor.hCursor != LoadCursorW(null_mut(), IDC_ARROW)
    {
        return false;
    }
    let hwnd = WindowFromPoint(POINT { x, y });
    if hwnd.is_null() {
        return false;
    }
    let root = GetAncestor(hwnd, GA_ROOT);
    let name = class_name(hwnd);
    let root_name = class_name(root);
    if matches!(root_name.as_str(), "progman" | "workerw") {
        return desktop_clear(hwnd, &name);
    }
    if root.is_null() || root != GetForegroundWindow() || excluded(&name) || excluded(&root_name) {
        return false;
    }
    let mut gui: GUITHREADINFO = zeroed();
    gui.cbSize = size_of::<GUITHREADINFO>() as u32;
    if GetGUIThreadInfo(0, &mut gui) == 0
        || gui.flags & (GUI_INMENUMODE | GUI_INMOVESIZE | GUI_POPUPMENUMODE | GUI_SYSTEMMENUMODE)
            != 0
    {
        return false;
    }
    if !gui.hwndCaret.is_null() {
        let mut caret = POINT {
            x: gui.rcCaret.left,
            y: gui.rcCaret.top,
        };
        if ClientToScreen(gui.hwndCaret, &mut caret) == 0
            || (caret.x.abs_diff(x) <= (96. * f.dpi) as u32
                && caret.y.abs_diff(y) <= (48. * f.dpi) as u32)
        {
            return false;
        }
    }
    let radius = (16. * f.dpi).round().clamp(16., 24.) as i32;
    let mut pt = POINT { x, y };
    let mut rect: RECT = zeroed();
    let b = f.bounds;
    if (x as f64) < b.left + radius as f64
        || (x as f64) >= b.right - radius as f64
        || (y as f64) < b.top + radius as f64
        || (y as f64) >= b.bottom - radius as f64
        || ScreenToClient(hwnd, &mut pt) == 0
        || GetClientRect(hwnd, &mut rect) == 0
        || pt.x < radius
        || pt.y < radius
        || pt.x >= rect.right - radius
        || pt.y >= rect.bottom - radius
    {
        return false;
    }
    plain_patch(x, y, radius)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_edges_and_control_surfaces_are_not_empty_clicks() {
        let mut pixels = [242u8; 33 * 33 * 4];
        pixels[3] = 0;
        pixels[8] = 235;
        assert!(uniform(&pixels));
        pixels[11 * 33 * 4] = 180;
        assert!(!uniform(&pixels));
        assert!(uniform(&[0u8; 49 * 49 * 4]));
        assert!(!uniform(&[]));
        for name in [
            "button",
            "richedit50w",
            "comboboxex32",
            "#32768",
            "shell_traywnd",
        ] {
            assert!(excluded(name));
        }
        assert!(!excluded("chrome_renderwidgethosthwnd"));
    }
}
