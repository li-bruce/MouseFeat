//! Read only Explorer desktop item bounds. Never ask for item names, file
//! handles, images or desktop pixels. All MSAA calls run off the render thread.
use std::{
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, Receiver, TryRecvError},
    },
    task::Poll,
    time::{Duration, Instant},
};
use windows_sys::{
    core::{w, GUID},
    Win32::{
        Foundation::{HWND, POINT},
        System::{
            Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
            Variant::{VARIANT, VT_I4},
        },
        UI::{Accessibility::AccessibleObjectFromWindow, WindowsAndMessaging::*},
    },
};

#[derive(Debug, Copy, Clone, PartialEq)]
pub(super) struct Item {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Copy)]
pub(super) struct Desktop(usize);

impl Desktop {
    fn find() -> Option<Self> {
        unsafe {
            let shell = GetShellWindow();
            if shell.is_null() {
                return None;
            }
            let mut owner = 0;
            GetWindowThreadProcessId(shell, &mut owner);
            let mut worker: HWND = null_mut();
            // Explorer hosts the desktop view on Progman or one of the
            // WorkerW windows depending on Windows version and wallpaper.
            for _ in 0..32 {
                let host = if worker.is_null() { shell } else { worker };
                let view = FindWindowExW(host, null_mut(), w!("SHELLDLL_DefView"), null());
                if !view.is_null() {
                    let list = FindWindowExW(view, null_mut(), w!("SysListView32"), null());
                    let mut pid = 0;
                    if !list.is_null() && IsWindowVisible(list) != 0 {
                        GetWindowThreadProcessId(list, &mut pid);
                        if owner != 0 && owner == pid {
                            return Some(Self(list as usize));
                        }
                    }
                }
                worker = FindWindowExW(null_mut(), worker, w!("WorkerW"), null());
                if worker.is_null() {
                    break;
                }
            }
        }
        None
    }

    pub fn visible(self, x: f64, y: f64) -> bool {
        let point = POINT {
            x: x.round() as i32,
            y: y.round() as i32,
        };
        unsafe { WindowFromPoint(point) == self.0 as HWND }
    }

    fn collect(self) -> Vec<Item> {
        let mut items = Vec::new();
        unsafe {
            if CoInitializeEx(null(), COINIT_MULTITHREADED as u32) < 0 {
                return items;
            }
            let mut ptr = null_mut();
            if AccessibleObjectFromWindow(
                self.0 as HWND,
                OBJID_CLIENT as u32,
                &IID_ACCESSIBLE,
                &mut ptr,
            ) >= 0
                && !ptr.is_null()
            {
                let obj = ptr.cast::<Accessible>();
                let table = &*(*obj).vtable;
                let mut count = 0;
                if (table.child_count)(obj, &mut count) == 0 {
                    let start = Instant::now();
                    let mut child: VARIANT = std::mem::zeroed();
                    child.Anonymous.Anonymous.vt = VT_I4;
                    for id in 1..=count.min(512) {
                        if start.elapsed() > Duration::from_millis(220) {
                            break;
                        }
                        child.Anonymous.Anonymous.Anonymous.lVal = id;
                        let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
                        if (table.location)(obj, &mut x, &mut y, &mut w, &mut h, child) == 0
                            && (14..=600).contains(&w)
                            && (14..=800).contains(&h)
                        {
                            items.push(Item { x, y, w, h });
                        }
                    }
                }
                (table.release)(obj);
            }
            CoUninitialize();
        }
        items
    }
}

// windows-sys provides the COM entry point but not IAccessible. Match the
// oleacc.h vtable up to accLocation. All child IDs are scalar VT_I4 values.
const IID_ACCESSIBLE: GUID = GUID::from_u128(0x618736e0_3c3d_11cf_810c_00aa00389b71);
#[repr(C)]
struct Accessible {
    vtable: *const AccessibleVtable,
}
#[repr(C)]
struct AccessibleVtable {
    query_addref: [usize; 2],
    release: unsafe extern "system" fn(*mut Accessible) -> u32,
    dispatch_and_parent: [usize; 5],
    child_count: unsafe extern "system" fn(*mut Accessible, *mut i32) -> i32,
    child_through_select: [usize; 13],
    location: unsafe extern "system" fn(
        *mut Accessible,
        *mut i32,
        *mut i32,
        *mut i32,
        *mut i32,
        VARIANT,
    ) -> i32,
}

pub(super) struct Probe {
    receiver: Receiver<Vec<Item>>,
    desktop: Desktop,
    started: Instant,
}

// Dropping a timed-out request must never queue more workers behind a hung shell.
static BUSY: AtomicBool = AtomicBool::new(false);

impl Probe {
    pub fn poll(current: &mut Option<Self>, x: f64, y: f64) -> Poll<Option<(Desktop, Vec<Item>)>> {
        if let Some(probe) = current.take() {
            if probe.started.elapsed() < Duration::from_millis(850) {
                match probe.receiver.try_recv() {
                    Ok(items) if probe.desktop.visible(x, y) => {
                        return Poll::Ready(Some((probe.desktop, items)))
                    }
                    Err(TryRecvError::Empty) => {
                        *current = Some(probe);
                        return Poll::Pending;
                    }
                    _ => {}
                }
            }
            return Poll::Ready(None);
        }
        let Some(desktop) = Desktop::find().filter(|desktop| desktop.visible(x, y)) else {
            return Poll::Ready(None);
        };
        if BUSY.swap(true, Ordering::AcqRel) {
            return Poll::Ready(None);
        }
        let (sender, receiver) = sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("icon-bounds".into())
            .spawn(move || {
                let _ = sender.send(desktop.collect());
                BUSY.store(false, Ordering::Release);
            });
        if worker.is_err() {
            BUSY.store(false, Ordering::Release);
            return Poll::Ready(None);
        }
        *current = Some(Self {
            receiver,
            desktop,
            started: Instant::now(),
        });
        Poll::Pending
    }
}
