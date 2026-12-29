use crate::model::{Bounds, Pose};
use crate::scene::{Input, Scene};
use std::{
    cell::Cell,
    mem::{size_of, zeroed},
    os::windows::io::AsRawHandle,
    process::{Child, Command},
    ptr::{null, null_mut},
    slice,
    time::Instant,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{
            HiDpi::*,
            Input::{KeyboardAndMouse::GetAsyncKeyState, *},
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
};

const CLASS: *const u16 = w!("MouseFeat.Resident.2");
const TRAY: u32 = WM_APP + 40;
const OPEN: u32 = WM_APP + 41;
const EDITOR: u32 = WM_APP + 42;
const STATUS: u32 = WM_APP + 43;
const EXTENDED: u32 =
    WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOPMOST;

#[derive(Clone, Copy, Default)]
struct Pending {
    clicks: i32,
    wheel: i32,
    input: bool,
    display: bool,
    readd: bool,
    open: bool,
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
        OPEN => signal(|s| s.open = true),
        TRAY => match lp as u32 {
            WM_LBUTTONDBLCLK => signal(|s| s.open = true),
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
    ) -> Result<(), String> {
        let side = self.side;
        let dst = POINT {
            x: p.x.round() as i32 - side / 2,
            y: p.y.round() as i32 - side / 2,
        };
        let pixels = slice::from_raw_parts_mut(self.bits, (side * side * 4) as usize);
        let mut pixmap = tiny_skia::PixmapMut::from_bytes(pixels, side as u32, side as u32)
            .ok_or("无效的画布大小")?;
        let alpha = scene.draw(&mut pixmap, f, p, dt, dst.x, dst.y);
        for px in pixels.chunks_exact_mut(4) {
            px.swap(0, 2)
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: if hidden { 0 } else { alpha },
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        if UpdateLayeredWindow(
            h,
            null_mut(),
            &dst,
            &SIZE { cx: side, cy: side },
            self.dc,
            &POINT { x: 0, y: 0 },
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
    refresh: u32,
    bounds: Bounds,
    dpi: f32,
}
impl Display {
    unsafe fn update(&mut self, pt: POINT, h: HWND) {
        let m = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        if m != self.monitor || self.monitor.is_null() {
            let mut info: MONITORINFOEXW = zeroed();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(m, &mut info.monitorInfo) != 0 {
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
                    && mode.dmDisplayFrequency >= 30
                {
                    mode.dmDisplayFrequency.min(240)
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
    dirty: bool,
    probe: bool,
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
            Shell_NotifyIconW(NIM_ADD, &icon);
        }
        Ok(Self {
            handle: hwnd,
            timer,
            icon,
            raw: false,
            visible: false,
            paused: false,
            over: false,
            child: None,
            studio: null_mut(),
            dirty: true,
            probe,
        })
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
        if on == self.visible {
            return;
        }
        self.visible = on;
        self.input(on);
        ShowWindow(self.handle, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
    unsafe fn open(&mut self) {
        if self.child.is_some() {
            if !self.studio.is_null() {
                PostMessageW(self.studio, STATUS, 2, 0);
                SetForegroundWindow(self.studio);
            }
            return;
        }
        let path = match std::env::current_exe() {
            Ok(p) => p.with_file_name("MouseFeat.Studio.exe"),
            Err(_) => return,
        };
        match Command::new(&path).arg("--editor").arg((self.handle as usize).to_string()).spawn(){
            Ok(c)=>self.child=Some(c),
            Err(_)=>warn("无法打开工坊。请解压完整便携包，确保 MouseFeat.Studio.exe 与 MouseFeat.exe 在同一目录。")
        }
    }
    unsafe fn set_pause(&mut self, new: bool) {
        self.paused = new;
        if !self.studio.is_null() {
            PostMessageW(self.studio, STATUS, new as usize, 0);
        }
    }
    unsafe fn menu(&mut self) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, MF_STRING, 1, w!("打开桌宠工坊"));
        AppendMenuW(
            menu,
            MF_STRING,
            2,
            if self.paused {
                w!("恢复跟随")
            } else {
                w!("暂停跟随")
            },
        );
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
        match id {
            1 => self.open(),
            2 => self.set_pause(!self.paused),
            3 => signal(|s| s.exit = true),
            _ => {}
        }
    }
    unsafe fn editor_message(&mut self, code: usize, window: HWND) {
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
            }
            2 => self.over = true,
            3 => self.over = false,
            4 => {
                self.set_pause(false);
                self.dirty = true;
            }
            5 => self.set_pause(!self.paused),
            _ => {}
        }
    }
    unsafe fn pump(&mut self) -> Pending {
        let mut msg: MSG = zeroed();
        for _ in 0..512 {
            if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                break;
            }
            if msg.message == EDITOR && msg.hwnd == self.handle {
                self.editor_message(msg.wParam, msg.lParam as HWND);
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
        }
        if e.readd && !self.probe {
            Shell_NotifyIconW(NIM_ADD, &self.icon);
        }
        if e.open {
            self.open()
        }
        if e.popup {
            self.menu();
            e.exit |= EVENTS.with(|v| v.get().exit);
        }
        e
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
                Shell_NotifyIconW(NIM_DELETE, &self.icon);
            }
            if self.raw {
                self.input(false);
            }
            CloseHandle(self.timer);
            DestroyWindow(self.handle);
        }
    }
}

pub fn run(tray: bool, probe: bool) -> Result<(), String> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let other = FindWindowW(CLASS, null());
        if !other.is_null() {
            if probe {
                return Err("请先退出其他桌宠实例".into());
            }
            if !tray {
                PostMessageW(other, OPEN, 0, 0);
            }
            return Ok(());
        }
        let mut win = Window::new(probe)?;
        let mut display = Display {
            monitor: null_mut(),
            refresh: 60,
            bounds: Bounds::default(),
            dpi: 1.,
        };
        let mut scene = Scene::load();
        win.dirty = false;
        let mut surface: Option<Surface> = None;
        let mut prev = Input::default();
        let clock = Instant::now();
        let (mut next, mut last, mut activity) = (0.0_f64, 0., 0.);
        let mut wheel = 0i32;
        let mut clicks = 0i32;
        let mut hz = 60;
        let mut raw = false;
        let mut submitted = 0u64;
        let mut timings = Vec::new();
        let mut intervals = Vec::new();
        let mut freeze_at = None;
        let mut woke = false;
        let mut frozen_frames = 0;
        if !tray && !probe {
            win.open()
        }
        loop {
            let e = win.pump();
            if e.exit {
                break;
            }
            if win.paused || win.over {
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
            if win.dirty {
                scene = Scene::load();
                win.dirty = false;
                next = 0.;
            }
            if !win.visible || e.display {
                next = 0.;
            }
            clicks = clicks.saturating_add(e.clicks);
            wheel = wheel.saturating_add(e.wheel);
            raw |= e.input && !probe;
            if raw {
                next = next.min(last + 1. / display.refresh as f64);
            }
            if now < next {
                let deadline = if hz == 0 && !raw && win.raw && !probe {
                    None
                } else {
                    Some(next - now)
                };
                win.wait(deadline, !raw && hz < display.refresh)?;
                continue;
            }
            let mut pt = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut pt) == 0 {
                win.show(false);
                win.wait(Some(0.5), true)?;
                continue;
            }
            display.update(pt, win.handle);
            let down = GetAsyncKeyState(1) < 0 || GetAsyncKeyState(2) < 0;
            let mut f = Input {
                x: pt.x,
                y: pt.y,
                dpi: display.dpi,
                bounds: display.bounds,
                clicks,
                wheel: wheel / 120,
                down,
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
            clicks = 0;
            wheel %= 120;
            raw = false;
            if f.down && !prev.down && f.clicks == 0 {
                f.clicks = 1;
            }
            let active = f.x != prev.x
                || f.y != prev.y
                || f.clicks != 0
                || f.wheel != 0
                || f.down != prev.down
                || !win.visible;
            if active {
                activity = now;
            }
            if hz == 0 && !active && !e.display && win.visible && next > 0. {
                if probe {
                    next = 20.;
                } else {
                    next = now + 0.4;
                }
                continue;
            }
            let dt = if !win.visible {
                1. / display.refresh as f64
            } else {
                now - last
            };
            let t0 = if probe { Some(Instant::now()) } else { None };
            let pose = scene.pose(f, dt);
            let side = scene.extent(pose.scale);
            if surface.as_ref().is_none_or(|s| s.side != side) {
                surface = Some(Surface::new(side)?)
            }
            surface
                .as_mut()
                .unwrap()
                .draw(win.handle, &mut scene, f, &pose, dt, probe)?;
            submitted += 1;
            if let Some(t) = t0 {
                if (0.25..4.).contains(&now) {
                    timings.push(t.elapsed().as_micros());
                    intervals.push((dt * 1e6) as u64);
                }
                if freeze_at.is_some() && now < 20. {
                    frozen_frames += 1;
                }
                if now >= 20. && pose.nap < 0.01 {
                    woke = true;
                }
            }
            win.show(true);
            hz = scene.hz(&pose, now - activity, display.refresh);
            if probe && hz == 0 && freeze_at.is_none() {
                freeze_at = Some(now);
            }
            let period = if hz == 0 { 0.4 } else { 1. / hz as f64 };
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
            if timings.is_empty() {
                return Err("No moving frames".into());
            }
            let stats = serde_json::json!({"submitted":submitted,"active":timings.len(),"median_us":timings[timings.len()/2],
                "p95_us":timings[timings.len()*95/100],"refresh":display.refresh,
                "interval_median_us":intervals[intervals.len()/2],"interval_p95_us":intervals[intervals.len()*95/100],
                "raw_input":win.raw,"freeze_at":freeze_at,"sleep_redraws":frozen_frames,"woke":woke});
            let root = std::path::PathBuf::from(std::env::var_os("MOUSEFEAT_DATA").unwrap());
            std::fs::write(root.join("probe.json"), stats.to_string())
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
