// Windows integration is owned by the UI thread. The remote browser cannot
// select a program to launch, write registry values, or issue window messages.
use crate::{Result, app::Action};
use std::{cell::RefCell, os::windows::ffi::OsStrExt, path::Path};
use tao::{event_loop::EventLoopProxy, platform::windows::WindowExtWindows, window::Window};
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            Registry::*,
        },
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{Owned, PCWSTR, Result as WinResult, w},
};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const ENTRY: PCWSTR = w!("DeezerDiscordRPC-Rust");

fn command(path: &Path) -> Result<Vec<u16>> {
    let path = path.as_os_str().encode_wide().collect::<Vec<_>>();
    if path.len() + 2 > 260 || path.contains(&34) || path.contains(&0) {
        return Err("Chemin de lancement invalide ou trop long".into());
    }
    Ok([34].into_iter().chain(path).chain([34, 0]).collect())
}

pub fn startup() -> Result<bool> {
    let mut buffer = [0u16; 512];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: strings are static, size is the number of writable bytes.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            ENTRY,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    result.ok()?;
    Ok(buffer[..size as usize / 2] == command(&std::env::current_exe()?)?)
}

// Only invoked by an explicit change in the local Windows settings panel.
pub fn set_startup(enabled: bool) -> Result<()> {
    // SAFETY: the UTF-16 buffer includes its terminator and lives through the synchronous call.
    unsafe {
        if enabled {
            let cmd = command(&std::env::current_exe()?)?;
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                ENTRY,
                REG_SZ.0,
                Some(cmd.as_ptr().cast()),
                (cmd.len() * 2) as u32,
            )
            .ok()?;
        } else if startup()? {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, ENTRY).ok()?;
        }
    }
    if startup()? != enabled {
        return Err("Modification refusée par Windows".into());
    }
    Ok(())
}

thread_local! {
    static EVENTS: RefCell<Option<EventLoopProxy<Action>>> = const { RefCell::new(None) };
}

const BUTTONS: [&str; 3] = ["previous", "play", "next"];
fn click(word: usize) -> Option<&'static str> {
    if (word >> 16) & 65535 != THBN_CLICKED as usize {
        return None;
    }
    BUTTONS.get((word & 65535).checked_sub(100)?).copied()
}

unsafe extern "system" fn hook(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    ready: usize,
) -> LRESULT {
    let event = if msg as usize == ready {
        Some(Action::TaskbarReady)
    } else if msg == WM_COMMAND {
        click(w.0).map(|name| Action::Menu(name.into()))
    } else {
        None
    };
    if let Some(action) = event {
        let _ = EVENTS.try_with(|events| {
            if let Ok(proxy) = events.try_borrow()
                && let Some(proxy) = proxy.as_ref()
            {
                let _ = proxy.send_event(action);
            }
        });
    }
    // SAFETY: Windows passes the live HWND and message to this same-thread callback.
    unsafe {
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(hook), id);
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

pub struct Taskbar {
    hwnd: HWND,
    list: ITaskbarList3,
    icons: Vec<Owned<HICON>>,
    added: bool,
    playing: bool,
}

fn icons() -> WinResult<Vec<Owned<HICON>>> {
    [
        include_bytes!("assets/previous.png").as_slice(),
        include_bytes!("assets/play.png"),
        include_bytes!("assets/next.png"),
        include_bytes!("assets/pause.png"),
    ]
    .iter()
    .map(|bytes| {
        // SAFETY: fixed embedded PNG icon resources. Each HICON is owned and freed once.
        unsafe {
            Ok(Owned::new(CreateIconFromResourceEx(
                bytes,
                true,
                0x30000,
                24,
                24,
                LR_DEFAULTCOLOR,
            )?))
        }
    })
    .collect()
}

impl Taskbar {
    pub fn new(window: &Window, events: EventLoopProxy<Action>) -> WinResult<Self> {
        let hwnd = HWND(window.hwnd() as _);
        let icons = icons()?;
        // SAFETY: WebView2 has initialized COM on this UI thread. The hook
        // only posts events and stores no raw pointer to Rust state.
        unsafe {
            let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
            list.HrInit()?;
            let ready = RegisterWindowMessageW(w!("TaskbarButtonCreated"));
            if ready == 0 {
                return Err(windows::core::Error::from_thread());
            }
            SetWindowSubclass(hwnd, Some(hook), 1, ready as usize).ok()?;
            EVENTS.with(|slot| *slot.borrow_mut() = Some(events));
            Ok(Self {
                hwnd,
                list,
                icons,
                added: false,
                playing: false,
            })
        }
    }
    pub fn relocalize(&mut self) {
        self.playing = !self.playing;
        self.refresh(false, !self.playing);
    }
    pub fn refresh(&mut self, ready: bool, playing: bool) {
        if !ready && self.playing == playing {
            return;
        }
        self.playing = playing;
        if ready {
            self.added = false;
        }
        if !self.added && !ready {
            return;
        }
        let buttons = BUTTONS
            .map(crate::i18n::t)
            .into_iter()
            .enumerate()
            .map(|(i, label)| {
                let mut tip = [0u16; 260];
                for (dest, c) in tip.iter_mut().zip(label.encode_utf16()) {
                    *dest = c;
                }
                THUMBBUTTON {
                    dwMask: THB_ICON | THB_TOOLTIP,
                    iId: 100 + i as u32,
                    szTip: tip,
                    hIcon: *self.icons[if i == 1 && playing { 3 } else { i }],
                    ..Default::default()
                }
            })
            .collect::<Vec<_>>();
        // SAFETY: buttons and their icons live through these calls on the window thread.
        unsafe {
            if self.added {
                let _ = self.list.ThumbBarUpdateButtons(self.hwnd, &buttons);
            } else {
                self.added = self.list.ThumbBarAddButtons(self.hwnd, &buttons).is_ok();
            }
        }
    }
}

impl Drop for Taskbar {
    fn drop(&mut self) {
        // SAFETY: main window outlives Taskbar. Removal is harmless if already detached.
        unsafe {
            let _ = RemoveWindowSubclass(self.hwnd, Some(hook), 1);
        }
        EVENTS.with(|slot| *slot.borrow_mut() = None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_quotes_executable_without_arguments() {
        let cmd = command(Path::new(r"C:\My Music\deezer.exe")).unwrap();
        assert_eq!(
            String::from_utf16(&cmd).unwrap(),
            "\"C:\\My Music\\deezer.exe\"\0"
        );
        assert!(command(Path::new("bad\"name")).is_err());
    }
    #[test]
    fn toolbar_uses_real_icons_and_only_accepts_known_commands() {
        assert_eq!(icons().unwrap().len(), 4);
        for (i, key) in BUTTONS.iter().enumerate() {
            assert_eq!(
                click(((THBN_CLICKED as usize) << 16) | (100 + i)),
                Some(*key)
            );
        }
        assert_eq!(click(101), None);
    }
}
