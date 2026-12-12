#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod config;
#[cfg(windows)]
mod desktop;
mod discord;
mod panels;
mod player;
mod policy;
mod privacy;
mod session;
mod tray;
#[cfg(windows)]
mod webview2;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let result = app::run();
    #[cfg(windows)]
    if let Err(error) = &result {
        use windows::{
            Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
            core::{HSTRING, w},
        };
        let message = HSTRING::from(format!(
            "Impossible de démarrer Deezer Discord RPC.\n{error}"
        ));
        // SAFETY: the string buffers outlive this synchronous dialog, with no owner window.
        unsafe {
            let _ = MessageBoxW(None, &message, w!("Deezer Discord RPC"), MB_ICONERROR);
        }
    }
    result
}
