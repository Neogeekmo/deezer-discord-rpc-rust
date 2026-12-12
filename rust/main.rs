#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod config;
#[cfg(windows)]
mod desktop;
mod discord;
mod i18n;
mod panels;
mod player;
mod policy;
mod privacy;
mod session;
mod tray;
mod updates;
#[cfg(windows)]
mod webview2;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    #[cfg(windows)]
    // SAFETY: held for the lifetime of the app so Setup can refuse a live upgrade.
    let _running = unsafe {
        windows::core::Owned::new(windows::Win32::System::Threading::CreateMutexW(
            None,
            false,
            windows::core::w!("DeezerDiscordRPC-Rust"),
        )?)
    };
    let result = app::run();
    #[cfg(windows)]
    if let Err(error) = &result {
        use windows::{
            Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
            core::{HSTRING, w},
        };
        let message = HSTRING::from(format!("{}\n{error}", i18n::t("startError")));
        // SAFETY: the string buffers outlive this synchronous dialog, with no owner window.
        unsafe {
            let _ = MessageBoxW(None, &message, w!("Deezer Discord RPC"), MB_ICONERROR);
        }
    }
    result
}
