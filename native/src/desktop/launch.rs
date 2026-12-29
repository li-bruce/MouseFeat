//! The 2D and 3D shortcuts are workspace selectors, not extra residents.
//! Only a small integer crosses the window boundary. Never forward raw CLI
//! arguments or external paths to the editor.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(super) enum Workspace {
    Current = 0,
    Two = 2,
    Three = 3,
}

impl Workspace {
    pub(super) fn from_args() -> Self {
        std::env::args_os()
            .filter_map(|arg| match arg.to_str()? {
                "--2d" => Some(Self::Two),
                "--3d" => Some(Self::Three),
                _ => None,
            })
            .last()
            .unwrap_or(Self::Current)
    }

    pub(super) fn from_message(code: usize) -> Option<Self> {
        match code {
            0 => Some(Self::Current),
            2 => Some(Self::Two),
            3 => Some(Self::Three),
            _ => None,
        }
    }

    pub(super) fn flag(self) -> Option<&'static str> {
        match self {
            Self::Current => None,
            Self::Two => Some("--2d"),
            Self::Three => Some("--3d"),
        }
    }

    // Coalesce launches while WPF is loading. The most recent explicit
    // choice wins. A tray double-click just brings the chosen page forward.
    pub(super) fn queue(self, pending: &mut Option<Self>) {
        if self != Self::Current || pending.is_none() {
            *pending = Some(self);
        }
    }
}

// A bare FindWindow followed by CreateWindow can race on simultaneous cold
// starts. Hold the lock only until the resident HWND is available.
pub(super) struct Startup(HANDLE);

impl Startup {
    pub(super) unsafe fn acquire() -> Result<Self, String> {
        let handle = CreateMutexW(null(), 0, w!("Local\\MouseFeat.Start.1"));
        if handle.is_null() {
            return Err(last("无法检查桌宠启动状态"));
        }
        match WaitForSingleObject(handle, 5000) {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self(handle)),
            _ => {
                CloseHandle(handle);
                Err("桌宠启动超时，请稍后再试。".into())
            }
        }
    }
}

impl Drop for Startup {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Workspace;

    #[test]
    fn only_known_workspaces_cross_the_editor_boundary() {
        for item in [Workspace::Current, Workspace::Two, Workspace::Three] {
            assert_eq!(Workspace::from_message(item as usize), Some(item));
        }
        assert_eq!(Workspace::from_message(1), None);
        assert_eq!(Workspace::from_message(usize::MAX), None);
        assert_eq!(Workspace::Current.flag(), None);
        assert_eq!(Workspace::Two.flag(), Some("--2d"));
        assert_eq!(Workspace::Three.flag(), Some("--3d"));
    }

    #[test]
    fn last_workspace_request_survives_a_tray_activation() {
        let mut pending = None;
        Workspace::Two.queue(&mut pending);
        Workspace::Three.queue(&mut pending);
        Workspace::Current.queue(&mut pending);
        assert_eq!(pending.take(), Some(Workspace::Three));
        Workspace::Current.queue(&mut pending);
        assert_eq!(pending, Some(Workspace::Current));
    }
}
