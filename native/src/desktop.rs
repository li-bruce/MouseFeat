mod blank;
mod caret;
mod launch;
mod pacing;
mod touch;
mod viewport;
use crate::control::{Action, Controls, Edge, Mode};
use crate::model::{Bounds, Pose};
use crate::scene::{Input, Scene};
use launch::{Startup, Workspace};
use pacing::Pacer;
use std::{
    cell::Cell,
    mem::{size_of, zeroed},
    os::windows::io::AsRawHandle,
    process::{Child, Command},
    ptr::{null, null_mut},
    slice,
    time::Instant,
};
use viewport::Viewport;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount, Threading::*},
        UI::{
            HiDpi::*,
            Input::{
                KeyboardAndMouse::{
                    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL,
                    MOD_NOREPEAT,
                },
                *,
            },
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
};

const CLASS: *const u16 = w!("MouseFeat.Resident.2");
const WORKSPACES: *const u16 = w!("MouseFeat.Workspaces.1");
const POINTER_CLASS: *const u16 = w!("MouseFeat.Target.3");
const KEYS: &[(u8, &str)] = &[
    (b'M', "互动模式"),
    (b'P', "暂停跟随"),
    (b'K', "原地停留"),
    (b'F', "自在玩"),
    (b'T', "切换道具"),
    (b'R', "阅读避让"),
    (b'1', "黑猫追激光"),
    (b'2', "鱼群追饵"),
    (b'0', "退出互动"),
    (b'O', "打开桌宠工坊"),
];
const TRAY: u32 = WM_APP + 40;
const OPEN: u32 = WM_APP + 41;
const EDITOR: u32 = WM_APP + 42;
const STATUS: u32 = WM_APP + 43;
const EXTENDED: u32 =
    WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOPMOST;

#[derive(Clone, Copy, Default)]
struct Pending {
    contact: touch::Contact,
    clicks: i32,
    wheel: i32,
    edges: [Edge; 16],
    len: usize,
    overflow: bool,
    input: bool,
    display: bool,
    focus: bool,
    caret: bool,
    readd: bool,
    open: Option<Workspace>,
    popup: bool,
    exit: bool,
}
thread_local! {
    static EVENTS:Cell<Pending>=Cell::new(Pending::default());
    static RESTART:Cell<u32>=const{Cell::new(0)};
}
fn signal(f: impl FnOnce(&mut Pending)) {
    EVENTS.with(|p| {
        let mut val = p.get();
        f(&mut val);
        p.set(val);
    });
}

// The thread that owns the window also owns the render state. Keep the callback
// reentrant: nested tray-menu dispatch only appends flags, never borrows the renderer.
unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => return HTTRANSPARENT as isize,
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_CLOSE | WM_ENDSESSION => {
            signal(|s| s.exit = true);
            return 0;
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => signal(|s| s.display = true),
        OPEN => {
            if let Some(workspace) = Workspace::from_message(wp) {
                signal(|s| workspace.queue(&mut s.open));
            }
        }
        TRAY => match lp as u32 {
            WM_LBUTTONDBLCLK => signal(|s| Workspace::Current.queue(&mut s.open)),
            WM_RBUTTONUP => signal(|s| s.popup = true),
            _ => {}
        },
        WM_INPUT => {
            let mut packet: RAWINPUT = zeroed();
            let mut bytes = size_of::<RAWINPUT>() as u32;
            let read = GetRawInputData(
                lp as HRAWINPUT,
                RID_INPUT,
                (&mut packet as *mut RAWINPUT).cast(),
                &mut bytes,
                size_of::<RAWINPUTHEADER>() as u32,
            );
            if read == size_of::<RAWINPUT>() as u32 && packet.header.dwType == RIM_TYPEMOUSE {
                let m = packet.data.mouse.Anonymous.Anonymous;
                let flags = m.usButtonFlags as u32;
                signal(|s| {
                    s.input = true;
                    if flags
                        & (RI_MOUSE_LEFT_BUTTON_DOWN
                            | RI_MOUSE_LEFT_BUTTON_UP
                            | RI_MOUSE_RIGHT_BUTTON_DOWN
                            | RI_MOUSE_MIDDLE_BUTTON_DOWN)
                        != 0
                    {
                        if s.len < s.edges.len() {
                            let xy = GetMessagePos();
                            s.edges[s.len] = Edge {
                                flags,
                                time: GetMessageTime() as u32,
                                x: xy as i16 as i32,
                                y: (xy >> 16) as i16 as i32,
                            };
                            s.len += 1;
                        } else {
                            s.overflow = true
                        }
                    }
                    if flags & (RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN) != 0 {
                        s.clicks = s.clicks.saturating_add(1)
                    }
                    if flags & RI_MOUSE_WHEEL != 0 {
                        s.wheel = s.wheel.saturating_add(m.usButtonData as i16 as i32)
                    }
                });
            }
        }
        _ if msg != 0 && RESTART.with(Cell::get) == msg => signal(|s| s.readd = true),
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn warn(s: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(s).as_ptr(),
            w!("MouseFeat"),
            MB_OK | MB_ICONWARNING,
        );
    }
}
fn last(msg: &str) -> String {
    format!("{msg} ({})", std::io::Error::last_os_error())
}

// A single top-down DIB is both the animation canvas and the source of UpdateLayeredWindow.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    side: i32,
    opacity: u8,
    view: Viewport,
}
impl Surface {
    unsafe fn new(side: i32) -> Result<Self, String> {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return Err(last("无法分配绘图设备"));
        }
        let mut bi: BITMAPINFO = zeroed();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = side;
        bi.bmiHeader.biHeight = -side;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;
        let mut p = null_mut();
        let bitmap = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut p, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return Err(last("无法分配透明画布"));
        }
        let old = SelectObject(dc, bitmap);
        if old.is_null() {
            DeleteObject(bitmap);
            DeleteDC(dc);
            return Err(last("无法绑定透明画布"));
        }
        Ok(Self {
            dc,
            bitmap,
            old,
            bits: p.cast(),
            view: Viewport::default(),
            opacity: 0,
            side,
        })
    }
    unsafe fn draw(
        &mut self,
        h: HWND,
        scene: &mut Scene,
        f: Input,
        p: &Pose,
        dt: f64,
        hidden: bool,
        pointer: bool,
    ) -> Result<(), String> {
        let side = self.side;
        let mut dst = POINT {
            x: (if pointer { f.x } else { p.x.round() as i32 }) - side / 2,
            y: (if pointer { f.y } else { p.y.round() as i32 }) - side / 2,
        };
        let pixels = slice::from_raw_parts_mut(self.bits, (side * side * 4) as usize);
        let mut pixmap = tiny_skia::PixmapMut::from_bytes(pixels, side as u32, side as u32)
            .ok_or("无效的画布大小")?;
        let alpha = if pointer {
            scene.draw_pointer(&mut pixmap, f, p, dt, dst.x, dst.y)
        } else {
            scene.draw(&mut pixmap, f, p, dt, dst.x, dst.y)
        };
        let bounds = crate::surface::windows_pixels(pixels, side as usize);
        self.opacity = if hidden { 0 } else { alpha };
        let (x, y, w, height) = self.view.fit(bounds, side, dt);
        dst.x += x;
        dst.y += y;
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: self.opacity,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        if UpdateLayeredWindow(
            h,
            null_mut(),
            &dst,
            &SIZE { cx: w, cy: height },
            self.dc,
            &POINT { x, y },
            0,
            &blend,
            ULW_ALPHA,
        ) == 0
        {
            return Err(last("桌宠窗口无法更新"));
        }
        Ok(())
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
struct Display {
    monitor: HMONITOR,
    primary: bool,
    refresh: u32,
    bounds: Bounds,
    dpi: f32,
}
impl Display {
    unsafe fn update(&mut self, pt: POINT, h: HWND, pinned: bool) {
        // A parked pet stays on its display even when the pointer leaves.
        // Keep the real cursor position for the click-through safety mask.
        let m = if pinned {
            MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
        };
        if m != self.monitor || self.monitor.is_null() {
            let mut info: MONITORINFOEXW = zeroed();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(m, &mut info.monitorInfo) != 0 {
                self.primary = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
                let r = info.monitorInfo.rcMonitor;
                self.bounds = Bounds {
                    left: r.left as f64,
                    right: r.right as f64,
                    top: r.top as f64,
                    bottom: r.bottom as f64,
                };
                let mut mode: DEVMODEW = zeroed();
                mode.dmSize = size_of::<DEVMODEW>() as u16;
                self.refresh = if EnumDisplaySettingsW(
                    info.szDevice.as_ptr(),
                    ENUM_CURRENT_SETTINGS,
                    &mut mode,
                ) != 0
                    && (2..=2000).contains(&mode.dmDisplayFrequency)
                {
                    mode.dmDisplayFrequency
                } else {
                    60
                };
                self.monitor = m;
            }
        }
        self.dpi = GetDpiForWindow(h).clamp(96, 480) as f32 / 96.;
    }
}

struct Window {
    handle: HWND,
    timer: HANDLE,
    icon: NOTIFYICONDATAW,
    raw: bool,
    visible: bool,
    paused: bool,
    over: bool,
    child: Option<Child>,
    studio: HWND,
    pending_workspace: Option<Workspace>,
    probe: bool,
    ctl: Controls,
    keys: u32,
    changed: bool,
    target: HWND,
    touch: touch::Touch,
    hello: bool,
}
impl Window {
    unsafe fn new(probe: bool) -> Result<Self, String> {
        let instance = GetModuleHandleW(null());
        let mut class: WNDCLASSW = zeroed();
        class.lpfnWndProc = Some(window_proc);
        class.hInstance = instance;
        class.lpszClassName = CLASS;
        if RegisterClassW(&class) == 0 {
            return Err(last("无法注册桌宠窗口"));
        }
        class.lpszClassName = POINTER_CLASS;
        if RegisterClassW(&class) == 0 {
            return Err(last("无法注册道具窗口"));
        }
        let hwnd = CreateWindowExW(
            EXTENDED,
            CLASS,
            w!("MouseFeat"),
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
        if hwnd.is_null() {
            return Err(last("无法创建桌宠窗口"));
        }
        let mut timer = CreateWaitableTimerExW(
            null(),
            null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            0x100002,
        );
        if timer.is_null() {
            timer = CreateWaitableTimerExW(null(), null(), 0, 0x100002);
        }
        if timer.is_null() {
            DestroyWindow(hwnd);
            return Err(last("无法创建帧计时器"));
        }
        RESTART.with(|s| s.set(RegisterWindowMessageW(w!("TaskbarCreated"))));
        let mut icon: NOTIFYICONDATAW = zeroed();
        icon.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        icon.hWnd = hwnd;
        icon.uID = 1;
        icon.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        icon.uCallbackMessage = TRAY;
        icon.hIcon = LoadIconW(instance, 1 as _);
        if icon.hIcon.is_null() {
            icon.hIcon = LoadIconW(null_mut(), IDI_APPLICATION)
        }
        for (v, c) in icon
            .szTip
            .iter_mut()
            .zip("MouseFeat · 双击打开桌宠工坊".encode_utf16())
        {
            *v = c;
        }
        if !probe {
            // Older residents ignore the OPEN argument. Advertise support
            // before releasing the startup lock, without a blocking IPC call.
            if SetPropW(hwnd, WORKSPACES, hwnd) == 0 {
                let err = last("无法注册工坊入口");
                CloseHandle(timer);
                DestroyWindow(hwnd);
                return Err(err);
            }
            Shell_NotifyIconW(NIM_ADD, &icon);
        }
        let mut win = Self {
            handle: hwnd,
            timer,
            icon,
            raw: false,
            visible: false,
            paused: false,
            over: false,
            child: None,
            studio: null_mut(),
            pending_workspace: None,
            probe,
            ctl: Controls::load(&crate::scene::data_root()),
            keys: 0,
            changed: false,
            target: null_mut(),
            touch: touch::Touch::default(),
            hello: false,
        };
        if !probe {
            win.keys(true);
        }
        Ok(win)
    }
    unsafe fn keys(&mut self, enable: bool) {
        for i in 0..KEYS.len() {
            if self.keys & (1 << i) != 0 {
                UnregisterHotKey(self.handle, i as i32 + 1);
            }
        }
        self.keys = 0;
        if enable && self.ctl.config.hotkeys {
            for (i, &(key, _)) in KEYS.iter().enumerate() {
                if RegisterHotKey(
                    self.handle,
                    i as i32 + 1,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    key as u32,
                ) != 0
                {
                    self.keys |= 1 << i
                }
            }
        }
    }
    unsafe fn status(&mut self) {
        if self.probe {
            return;
        }
        let mode = match self.ctl.mode {
            Mode::Off => "普通跟随",
            Mode::Pet => "互动已开启",
            Mode::Laser => "黑猫追激光",
            Mode::Fish => "鱼群追饵",
        };
        let mut title = format!("MouseFeat · {mode}");
        if self.paused {
            title += " · 已暂停"
        } else if self.ctl.freestyle {
            title += " · 自在玩"
        } else if self.ctl.parked {
            title += " · 已固定 · 自在玩"
        }
        if self.ctl.reading {
            title += " · 阅读避让";
        }
        if self.touch.configured {
            title += if self.touch.enabled() {
                " · 身体互动 · Esc 暂停"
            } else {
                " · 身体穿透"
            };
        }
        if self.ctl.mode != Mode::Off && !self.ctl.fixed() {
            title += " · ";
            title += match self.ctl.pointer.as_str() {
                "none" => "无道具",
                "laser" => "激光点",
                "wand" => "逗猫棒",
                "bait" => "鱼饵",
                _ => "自定义道具",
            };
        }
        self.icon.szTip.fill(0);
        for (v, c) in self
            .icon
            .szTip
            .iter_mut()
            .take(127)
            .zip(title.encode_utf16())
        {
            *v = c;
        }
        Shell_NotifyIconW(NIM_MODIFY, &self.icon);
    }
    unsafe fn shortcut(&mut self, key: u8) {
        if self.probe {
            return;
        }
        match key {
            b'P' => {
                self.set_pause(!self.paused);
                return;
            }
            b'O' => {
                self.open(Workspace::Current);
                return;
            }
            b'M' if self.ctl.mode != Mode::Off => self.ctl.switch(Mode::Off),
            b'M' => self.ctl.switch(Mode::Pet),
            b'0' => self.ctl.switch(Mode::Off),
            b'1' => self.ctl.switch(Mode::Laser),
            b'2' => self.ctl.switch(Mode::Fish),
            b'F' => self.ctl.toggle_free(),
            b'K' => self.ctl.toggle_pin(),
            b'T' if !self.ctl.fixed() => self.ctl.cycle(),
            b'R' => self.ctl.reading = !self.ctl.reading,
            _ => return,
        }
        self.ctl.clear_events();
        if key == b'0' {
            self.touch.suspend(true);
        }
        signal(|s| {
            s.len = 0;
            s.clicks = 0;
            s.wheel = 0;
        });
        self.changed = true;
        if matches!(key, b'K' | b'F')
            || (matches!(key, b'1' | b'2' | b'T' | b'M') && self.ctl.mode != Mode::Off)
        {
            self.set_pause(false);
        }
        self.status();
    }
    unsafe fn draw_target(
        &mut self,
        surface: &mut Option<Surface>,
        scene: &mut Scene,
        f: Input,
        p: &Pose,
        dt: f64,
    ) -> Result<(), String> {
        if !scene.has_pointer() {
            if !self.target.is_null() {
                DestroyWindow(self.target);
                self.target = null_mut();
            }
            *surface = None;
            return Ok(());
        }
        if self.target.is_null() {
            self.target = CreateWindowExW(
                EXTENDED,
                POINTER_CLASS,
                w!("MouseFeat.Pointer"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if self.target.is_null() {
                return Err(last("无法创建道具窗口"));
            }
        }
        let side = 2 * (50. * f.dpi).ceil() as i32;
        if surface.as_ref().is_none_or(|s| s.side != side) {
            *surface = Some(Surface::new(side)?)
        }
        surface
            .as_mut()
            .unwrap()
            .draw(self.target, scene, f, p, dt, self.probe, true)?;
        if IsWindowVisible(self.target) == 0 {
            ShowWindow(self.target, SW_SHOWNOACTIVATE);
        }
        Ok(())
    }
    unsafe fn input(&mut self, on: bool) {
        let d = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
            hwndTarget: if on { self.handle } else { null_mut() },
        };
        self.raw = RegisterRawInputDevices(&d, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0 && on;
    }
    unsafe fn show(&mut self, on: bool) {
        if !on {
            self.touch.reset();
        }
        if on == self.visible {
            return;
        }
        if !on && !self.target.is_null() {
            ShowWindow(self.target, SW_HIDE);
        }
        self.visible = on;
        self.input(on);
        ShowWindow(self.handle, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
    unsafe fn open(&mut self, workspace: Workspace) {
        if self.child.is_some() {
            if self.studio.is_null()
                || PostMessageW(self.studio, STATUS, 2, workspace as isize) == 0
            {
                // The editor is still starting, or its HWND just went away.
                workspace.queue(&mut self.pending_workspace);
            } else {
                SetForegroundWindow(self.studio);
            }
            return;
        }
        let path = match std::env::current_exe() {
            Ok(p) => p.with_file_name("MouseFeat.Studio.exe"),
            Err(_) => return,
        };
        match Command::new(&path)
            .arg("--editor")
            .arg((self.handle as usize).to_string())
            .args(workspace.flag())
            .spawn()
        {
            Ok(c) => self.child = Some(c),
            Err(_) => warn("无法打开工坊。请解压完整便携包，确保 MouseFeat.Studio.exe 与 MouseFeat.exe 在同一目录。"),
        }
    }
    unsafe fn set_pause(&mut self, new: bool) {
        self.paused = new;
        self.ctl.clear_events();
        self.status();
        if !self.studio.is_null() {
            PostMessageW(self.studio, STATUS, new as usize, 0);
        }
    }
    unsafe fn menu(&mut self) {
        self.touch.reset();
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        for (i, &(key, title)) in KEYS.iter().enumerate() {
            if matches!(key, b'K' | b'1' | b'O') {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            let checked = match key {
                b'M' => self.ctl.mode != Mode::Off,
                b'K' => self.ctl.parked,
                b'F' => self.ctl.freestyle,
                b'R' => self.ctl.reading,
                b'1' => self.ctl.mode == Mode::Laser,
                b'2' => self.ctl.mode == Mode::Fish,
                _ => false,
            };
            let label = match key {
                b'P' if self.paused => "恢复跟随",
                b'K' if self.ctl.fixed() => "继续跟随",
                b'F' if self.ctl.fixed() => "结束自在玩",
                _ => title,
            };
            let suffix = if self.keys & (1 << i) != 0 {
                format!("\tCtrl+Alt+{}", key as char)
            } else if self.ctl.config.hotkeys {
                "\t快捷键冲突".into()
            } else {
                String::new()
            };
            AppendMenuW(
                menu,
                MF_STRING | if checked { MF_CHECKED } else { 0 },
                100 + i,
                wide(&(label.to_owned() + &suffix)).as_ptr(),
            );
        }
        if self.touch.configured {
            let checked = if self.touch.suspended { 0 } else { MF_CHECKED };
            AppendMenuW(menu, MF_STRING | checked, 4, w!("身体互动\tEsc 暂停"));
            if self.touch.enabled() {
                AppendMenuW(menu, MF_STRING, 5, w!("向墨团打招呼"));
            }
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 3, w!("退出 MouseFeat"));
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(self.handle);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            self.handle,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(self.handle, WM_NULL, 0, 0);
        if id == 3 {
            signal(|s| s.exit = true)
        } else if id == 4 {
            self.touch.suspend(!self.touch.suspended);
            self.changed = true;
            self.status();
        } else if id == 5 && self.touch.enabled() {
            self.hello = true;
            self.changed = true;
        } else if id >= 100 {
            if let Some(&(key, _)) = KEYS.get(id as usize - 100) {
                self.shortcut(key)
            }
        }
    }
    unsafe fn editor_message(&mut self, code: usize, window: HWND, scene: &mut Scene) {
        let Some(child) = &self.child else { return };
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if child.id() != pid {
            return;
        }
        match code {
            1 => {
                self.studio = window;
                self.set_pause(self.paused);
                if let Some(target) = self.pending_workspace.take() {
                    self.open(target);
                }
            }
            2 => self.over = true,
            3 => self.over = false,
            4 | 6 | 9 => {
                // Apply in queue order, even while Studio hides the overlay.
                // A subsequent Ctrl+Alt+0 must win over this saved scene.
                // Explicit enable/disable saves update options.json as well:
                // read both files through the same path used on a cold start.
                if code != 4 {
                    self.ctl = Controls::load(&crate::scene::data_root());
                    self.keys(true);
                }
                *scene = Scene::load(&mut self.ctl, self.probe);
                self.touch.suspend(false);
                if code == 9 {
                    self.status();
                } else {
                    self.set_pause(false);
                }
                self.changed = true;
            }
            5 => self.set_pause(!self.paused),
            10 => {
                let config = crate::control::Config::load(&crate::scene::data_root());
                self.ctl.apply_globals(config);
                self.keys(true);
                self.changed = true;
                self.status();
            }
            11 => self.shortcut(b'F'),
            7 | 8 => {
                let config = crate::control::Config::load(&crate::scene::data_root());
                self.ctl.apply_globals(config);
                self.keys(true);
                self.shortcut(if code == 7 { b'1' } else { b'2' });
            }
            _ => {}
        }
    }
    unsafe fn pump(&mut self, scene: &mut Scene) -> Pending {
        let mut msg: MSG = zeroed();
        for _ in 0..512 {
            if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                break;
            }
            if msg.message == EDITOR && msg.hwnd == self.handle {
                self.editor_message(msg.wParam, msg.lParam as HWND, scene);
            } else if msg.message == WM_HOTKEY
                && msg.hwnd == self.handle
                && (1..=KEYS.len()).contains(&msg.wParam)
            {
                let i = msg.wParam - 1;
                if self.keys & (1 << i) != 0 {
                    self.shortcut(KEYS[i].0)
                }
            } else if msg.message == WM_QUIT {
                signal(|s| s.exit = true)
            } else {
                DispatchMessageW(&msg);
            }
        }
        let mut e = EVENTS.with(Cell::take);
        if self
            .child
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(Some(_))))
        {
            self.child = None;
            self.studio = null_mut();
            self.over = false;
            if let Some(target) = self.pending_workspace.take() {
                let mut pending = Some(target);
                if let Some(newer) = e.open {
                    newer.queue(&mut pending);
                }
                e.open = pending;
            }
        }
        if e.readd && !self.probe {
            Shell_NotifyIconW(NIM_ADD, &self.icon);
        }
        if let Some(target) = e.open.filter(|_| !e.exit && !self.probe) {
            self.open(target)
        }
        if e.popup {
            self.menu();
            e.exit |= EVENTS.with(|v| v.get().exit);
        }
        e
    }

    // While pinned, evaluate only a possible unlock and the cursor safety
    // mask. Crossing the rest of the desktop never wakes the animator.
    unsafe fn poll_pin(&mut self, scene: &Scene, e: &mut Pending) -> bool {
        let mut pt = POINT { x: 0, y: 0 };
        let now = GetTickCount();
        if e.input || self.ctl.unlock_wait(now).is_some() {
            if e.overflow || GetCursorPos(&mut pt) == 0 {
                self.ctl.clear_events();
                e.input = false;
            } else {
                self.ctl.update_with_chase(
                    &e.edges[..e.len],
                    now,
                    pt.x,
                    pt.y,
                    e.wheel / 120,
                    None,
                    |_| false,
                );
            }
            e.input &= scene.pin_mask_changed(pt.x, pt.y);
        }
        // Edges handled here must not also reach the normal input path.
        e.len = 0;
        e.clicks = 0;
        e.wheel = 0;
        e.overflow = false;
        if !self.ctl.fixed() {
            self.status();
            return true;
        }
        false
    }

    // A null deadline means true suspension: no polling, no timer, no render callbacks.
    unsafe fn wait(&self, seconds: Option<f64>, wake_on_mouse: bool) -> Result<(), String> {
        let mut handles = [null_mut(); 2];
        let mut n = 0;
        if let Some(delay) = seconds {
            if delay <= 0. {
                return Ok(());
            }
            let due = -((delay * 1e7) as i64).max(1);
            if SetWaitableTimer(self.timer, &due, 0, None, null(), 0) == 0 {
                return Err(last("帧调度失败"));
            }
            handles[n] = self.timer;
            n += 1;
        } else {
            CancelWaitableTimer(self.timer);
        }
        if let Some(child) = &self.child {
            handles[n] = child.as_raw_handle();
            n += 1;
        }
        let mask = if wake_on_mouse {
            QS_ALLINPUT
        } else {
            QS_ALLINPUT & !QS_RAWINPUT
        };
        if MsgWaitForMultipleObjectsEx(
            n as u32,
            handles.as_ptr(),
            INFINITE,
            mask,
            MWMO_INPUTAVAILABLE,
        ) == WAIT_FAILED
        {
            return Err(last("等待消息失败"));
        }
        Ok(())
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            if !self.studio.is_null() {
                PostMessageW(self.studio, STATUS, 3, 0);
            }
            if !self.probe {
                RemovePropW(self.handle, WORKSPACES);
                Shell_NotifyIconW(NIM_DELETE, &self.icon);
            }
            if self.raw {
                self.input(false);
            }
            self.keys(false);
            if !self.target.is_null() {
                DestroyWindow(self.target);
            }
            CloseHandle(self.timer);
            DestroyWindow(self.handle);
        }
    }
}

pub fn run(tray: bool, probe: bool) -> Result<(), String> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let workspace = Workspace::from_args();
        let startup = Startup::acquire()?;
        let other = FindWindowW(CLASS, null());
        if !probe && std::env::args_os().any(|a| a == "--exit") {
            if !other.is_null() && PostMessageW(other, WM_CLOSE, 0, 0) == 0 {
                return Err("无法通知旧版桌宠退出".into());
            }
            return Ok(());
        }
        if !other.is_null() {
            if probe {
                return Err("请先退出其他桌宠实例".into());
            }
            if !tray {
                if GetPropW(other, WORKSPACES).is_null() {
                    return Err("当前桌宠不支持分开的 2D 和 3D 工坊。请先保存编辑，从托盘退出旧版，再打开新版。".into());
                }
                let mut pid = 0;
                if GetWindowThreadProcessId(other, &mut pid) != 0 {
                    AllowSetForegroundWindow(pid);
                }
                if PostMessageW(other, OPEN, workspace as usize, 0) == 0 {
                    return Err(last("无法通知现有桌宠打开工坊"));
                }
            }
            return Ok(());
        }
        let mut win = Window::new(probe)?;
        drop(startup);
        let mut scene = Scene::load(&mut win.ctl, probe);
        // A saved interactive profile does not imply consent to intercept
        // clicks after login. Re-arm it from the tray or by applying in Studio.
        win.touch.suspend(true);
        win.touch.configured = !probe && scene.allows_touch();
        if !probe && std::env::args_os().any(|a| a == "--paused") {
            win.set_pause(true);
        } else {
            win.status();
        }
        let mut display = Display {
            monitor: null_mut(),
            primary: false,
            refresh: 60,
            bounds: Bounds::default(),
            dpi: 1.,
        };
        let mut surface: Option<Surface> = None;
        let mut pointer_surface = None;
        let mut edges = [Edge::default(); 32];
        let mut edge_count = 0usize;
        let mut prev = Input::default();
        let clock = Instant::now();
        let (mut next, mut last, mut activity) = (0.0_f64, 0., 0.);
        let mut wheel = 0i32;
        let mut clicks = 0i32;
        let mut hz = 60;
        let mut pacer = Pacer::new(hz, false);
        let mut probe_pixels = 0u64;
        let mut probe_canvas = 0u64;
        let mut raw = false;
        let mut watch = caret::Caret::default();
        let mut caret_pending = false;
        let mut focus_pending = false;
        let mut hidden = false;
        let mut submitted = 0u64;
        let mut timings = Vec::new();
        let mut intervals = Vec::new();
        let mut freeze_at = None;
        // The existing sleep benchmark expects a completely motionless idle.
        // Opt in to exercising the actual timer wake-ups in an isolated run.
        let probe_activity = probe && std::env::args_os().any(|a| a == "--probe-activity");
        let mut free_times = Vec::new();
        let mut timer_wakes = 0;
        let mut woke = false;
        let mut frozen_frames = 0;
        if !tray && !probe {
            win.open(workspace)
        }
        loop {
            let mut e = win.pump(&mut scene);
            if e.exit {
                break;
            }
            let previous = (win.touch.configured, win.touch.suspended);
            let allowed =
                !probe && !win.paused && !win.over && !win.ctl.fixed() && scene.allows_touch();
            let reset_touch = win.changed || e.popup;
            if win.touch.poll(&mut e, allowed, reset_touch) || reset_touch && scene.touch_busy() {
                scene.cancel_touch();
                win.ctl.clear_events();
                edge_count = 0;
                clicks = 0;
                next = 0.;
            }
            if previous != (win.touch.configured, win.touch.suspended) {
                win.status();
            }
            if win.changed {
                edge_count = 0;
                clicks = 0;
                wheel = 0;
                next = 0.;
                raw = false;
            }
            let observe = !probe
                && (win.ctl.reading || scene.curious() || win.touch.hovering())
                && !win.paused
                && !win.over
                && !win.ctl.fixed();
            if watch.update(observe, win.ctl.reading, e) {
                caret_pending = true;
                focus_pending |= e.focus;
            }
            if !observe {
                caret_pending = false;
                focus_pending = false;
            }
            if win.paused || win.over {
                hidden = true;
                edge_count = 0;
                win.ctl.clear_events();
                win.show(false);
                wheel = 0;
                clicks = 0;
                raw = false;
                win.wait(None, true)?;
                continue;
            }
            let now = clock.elapsed().as_secs_f64();
            if e.display {
                display.monitor = null_mut();
            }
            if !win.visible || e.display {
                next = 0.;
            }
            let mut changed = std::mem::take(&mut win.changed);
            if win.ctl.fixed() && !changed && !probe && win.poll_pin(&scene, &mut e) {
                changed = true;
                raw = false;
                next = 0.;
                wheel = 0;
                clicks = 0;
                edge_count = 0;
            }
            if changed {
                activity = now;
            }
            if e.overflow || e.len > edges.len() - edge_count {
                // Do not infer a hold if a burst overflowed either bounded edge buffer.
                win.ctl.clear_events();
                edge_count = 0;
            } else if win.ctl.mode != Mode::Off && !changed {
                let count = e.len;
                edges[edge_count..edge_count + count].copy_from_slice(&e.edges[..count]);
                edge_count += count;
            }
            clicks = clicks.saturating_add(if changed { 0 } else { e.clicks });
            wheel = wheel.saturating_add(if changed { 0 } else { e.wheel });
            raw |= (e.input || caret_pending) && !probe;
            if raw {
                next = next.min(last + pacer.period(display.refresh));
            }
            if let Some(at) = scene.next_free_action() {
                next = next.min(at);
            }
            if now < next {
                let deadline = if hz == 0 && !raw && win.raw && !probe {
                    // No polling: wake once at the scheduled idle action, or
                    // sleep indefinitely when disabled or reading.
                    scene.next_free_action().map(|at| at - now)
                } else {
                    Some(next - now)
                };
                let deadline = if let Some(delay) = win.ctl.unlock_wait(GetTickCount()) {
                    Some(delay.min(deadline.unwrap_or(delay)))
                } else {
                    deadline
                };
                // Do not bind global Escape or monitor keyboard input. While
                // the hit layer is live also notice Esc on a sleeping frame.
                let deadline = if win.touch.hovering() {
                    Some(deadline.unwrap_or(0.025).min(0.025))
                } else {
                    deadline
                };
                win.wait(deadline, !raw && hz < pacer.limit())?;
                continue;
            }
            let mut pt = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut pt) == 0 {
                win.show(false);
                win.wait(Some(0.5), true)?;
                continue;
            }
            let prior = display.monitor;
            display.update(pt, win.handle, win.visible && win.ctl.fixed());
            if prior != display.monitor || changed {
                pacer = Pacer::new(display.refresh, display.primary);
            }
            let left = GetAsyncKeyState(1) < 0;
            let right = GetAsyncKeyState(2) < 0;
            let mut f = Input {
                x: pt.x,
                y: pt.y,
                dpi: display.dpi,
                bounds: display.bounds,
                clicks,
                wheel: wheel / 120,
                down: left || right,
            };
            if probe {
                // Diagnostic run, isolated synthetic inputs and an invisible surface.
                let travel = if now < 4. {
                    (now * 3.1).sin() * 320.
                } else {
                    (4.0f64 * 3.1).sin() * 320.
                };
                f = Input {
                    x: 780 + travel as i32,
                    y: 550,
                    dpi: 1.25,
                    bounds: Bounds {
                        left: 0.,
                        top: 0.,
                        right: 1920.,
                        bottom: 1080.,
                    },
                    ..Default::default()
                };
                if now >= 20. {
                    f.x -= 200;
                }
                if now >= 21. {
                    break;
                }
            }
            let physical = f;
            let touch_event = !probe
                && (win.touch.steer(&mut f, prev, left, right) || raw && win.touch.hovering());
            clicks = 0;
            wheel %= 120;
            raw = false;
            if f.down && !prev.down && f.clicks == 0 {
                f.clicks = 1;
            }
            let mut command = false;
            if win.ctl.mode != Mode::Off && !win.ctl.fixed() {
                let old = win.ctl.parked;
                let old_pointer = win.ctl.pointer_revision;
                let rules = if probe || win.ctl.parked {
                    None
                } else {
                    scene.chase_rules()
                };
                win.ctl.update_with_chase(
                    &edges[..edge_count],
                    GetTickCount(),
                    f.x,
                    f.y,
                    f.wheel,
                    rules,
                    |edge| blank::at(edge, &f),
                );
                if win.ctl.parked != old || old_pointer != win.ctl.pointer_revision {
                    win.status();
                    command = true;
                }
                command |= win.ctl.action != Action::None || edge_count > 0;
            }
            edge_count = 0;
            let foreground_changed = std::mem::take(&mut focus_pending);
            let caret_event = if std::mem::take(&mut caret_pending) {
                if win.ctl.reading {
                    watch.sample(f.bounds, foreground_changed)
                } else {
                    None
                }
            } else {
                None
            };
            let moving = f.x != prev.x || f.y != prev.y;
            let local =
                moving && prior == display.monitor && !win.ctl.fixed() && scene.quiet_pointer(f);
            let mask_only = local || win.ctl.fixed() && moving && scene.pin_mask_changed(f.x, f.y);
            let event = foreground_changed
                || changed
                || touch_event
                || command
                || !win.visible
                || (!win.ctl.fixed() && (f.clicks != 0 || f.wheel != 0 || f.down != prev.down));
            // Keep the real pointer protected without raising the animation
            // cadence or cancelling a scheduled nap on a hand tremor.
            let active = event || (!win.ctl.fixed() && moving && !local);
            if active {
                activity = now;
            }
            let free_due = scene.next_free_action().is_some_and(|at| at <= now);
            if local
                && hz < display.refresh
                && !active
                && !free_due
                && caret_event.is_none()
                && !e.display
                && scene.can_hold_frame(f)
            {
                // Raw input brought the deadline forward, but the previous
                // cutout is still safe. Preserve the original idle cadence.
                let due = if hz == 0 {
                    now + 0.4
                } else {
                    last + pacer.period(hz)
                };
                if now < due {
                    next = due;
                    continue;
                }
            }
            if hz == 0
                && !free_due
                && !active
                && !mask_only
                && caret_event.is_none()
                && !e.display
                && win.visible
                && next > 0.
            {
                if probe {
                    next = 20.;
                } else {
                    next = now + 0.4;
                }
                continue;
            }
            let dt = if !win.visible || changed || hz == 0 {
                pacer.period(display.refresh)
            } else {
                now - last
            };
            let t0 = Instant::now();
            let pending_before = scene.resolving_boundary();
            scene.control(&mut win.ctl, probe);
            if !probe && (win.ctl.fixed() || !scene.allows_touch()) {
                win.touch.reset();
            }
            scene.set_touch_enabled(win.touch.hovering());
            if std::mem::take(&mut win.hello) && win.touch.enabled() {
                scene.request_hello(now);
            }
            if let Some(code) = win.touch.take() {
                scene.touch_event(code);
            }
            if std::mem::take(&mut hidden) {
                scene.resume();
            }
            if foreground_changed && scene.curious() && !win.ctl.fixed() {
                scene.new_dialog(caret::foreground_dialog(f), now);
            }
            if let Some(position) = caret_event {
                scene.caret(position, foreground_changed);
            }
            let pose = if probe && !probe_activity {
                scene.pose(f, dt)
            } else {
                // A roaming pet advances its own bounded leg, never the hidden follower.
                let steps = if scene.roaming() || scene.touch_busy() {
                    1
                } else {
                    pacer.physics_steps(hz, dt)
                };
                let step = dt / f64::from(steps);
                let mut input = f;
                for _ in 1..steps {
                    scene.pose(input, step);
                    // Only the first step is allowed to consume input edges.
                    input.clicks = 0;
                    input.wheel = 0;
                }
                scene.resident_pose(
                    input,
                    step,
                    now,
                    event || caret_event.is_some() || e.display,
                )
            };
            if pending_before && !scene.resolving_boundary() && !scene.quiet_pointer(f) {
                // Confirmation itself can start the next approach, even
                // without a second mouse event to wake the frame budget.
                activity = now;
            }
            let side = scene.extent(pose.scale);
            if surface.as_ref().is_none_or(|s| s.side != side) {
                surface = Some(Surface::new(side)?)
            }
            surface
                .as_mut()
                .unwrap()
                .draw(win.handle, &mut scene, physical, &pose, dt, probe, false)?;
            win.draw_target(&mut pointer_surface, &mut scene, physical, &pose, dt)?;
            win.touch.present(surface.as_ref().unwrap(), &pose);
            submitted += 1;
            let work = t0.elapsed().as_micros();
            if probe {
                probe_pixels += surface.as_ref().unwrap().view.area();
                probe_canvas += (side * side) as u64;
                if (0.25..4.).contains(&now) {
                    timings.push(work);
                    intervals.push((dt * 1e6) as u64);
                }
                if probe_activity && crate::leisure::slot(pose.state).is_some() {
                    free_times.push(work);
                    if free_due && hz == 0 {
                        timer_wakes += 1;
                    }
                } else if freeze_at.is_some() && now < 20. && (!probe_activity || hz == 0) {
                    frozen_frames += 1;
                }
                if now >= 20. && pose.nap < 0.01 {
                    woke = true;
                }
            }
            win.show(true);
            // A single move into the release band may be the last OS event.
            // Advance its short confirmation timer even on a sleeping overlay.
            let mut demand = scene.hz(&pose, now - activity, display.refresh);
            if scene.resolving_boundary() {
                demand = demand.max(30.min(display.refresh));
            }
            if demand == display.refresh && hz > 0 && dt < 0.25 {
                pacer.observe(now, dt, work.min(u32::MAX as u128) as u32);
            } else {
                pacer.clear_samples(now);
            }
            hz = demand.min(pacer.limit());
            if probe && hz == 0 && freeze_at.is_none() {
                freeze_at = Some(now);
            }
            let period = if hz == 0 { 0.4 } else { pacer.period(hz) };
            if next > now || next + period <= now {
                next = now;
            }
            next += period;
            last = now;
            prev = f;
        }
        if probe {
            timings.sort_unstable();
            intervals.sort_unstable();
            free_times.sort_unstable();
            if timings.is_empty() {
                return Err("No moving frames".into());
            }
            let stats = serde_json::json!({"submitted":submitted,"active":timings.len(),"median_us":timings[timings.len()/2],
                "free_frames":free_times.len(),"free_p95_us":free_times.get(free_times.len()*95/100),
                "timer_wakes":timer_wakes,"mesh":scene.uses_mesh(),
                "p95_us":timings[timings.len()*95/100],"refresh":display.refresh,
                "interval_median_us":intervals[intervals.len()/2],"interval_p95_us":intervals[intervals.len()*95/100],
                "budget_hz":pacer.limit(),"downshifts":pacer.changes(),"submitted_pixels":probe_pixels,"canvas_pixels":probe_canvas,
                "raw_input":win.raw,"freeze_at":freeze_at,"sleep_redraws":frozen_frames,"woke":woke});
            let root = std::path::PathBuf::from(std::env::var_os("MOUSEFEAT_DATA").unwrap());
            std::fs::write(root.join("probe.json"), stats.to_string())
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
