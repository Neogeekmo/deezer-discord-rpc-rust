// The pipe name alone does not establish who receives listening data.
use std::{os::windows::io::AsRawHandle, path::Path};

use tokio::net::windows::named_pipe::NamedPipeClient;
use windows::{
    Win32::{
        Foundation::{HANDLE, LUID},
        Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_STATISTICS, TokenStatistics},
        System::{
            Pipes::GetNamedPipeServerProcessId,
            Threading::{
                GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        },
    },
    core::{Owned, PWSTR, Result},
};

fn login_id(process: HANDLE) -> Result<LUID> {
    let mut handle = HANDLE::default();
    let mut stats = TOKEN_STATISTICS::default();
    let mut returned = 0;
    // SAFETY: the OS returns an owned token on success. The output buffer
    // has the exact size and alignment of a fixed TOKEN_STATISTICS record.
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut handle)?;
        let token = Owned::new(handle);
        GetTokenInformation(
            *token,
            TokenStatistics,
            Some((&raw mut stats).cast()),
            size_of::<TOKEN_STATISTICS>() as u32,
            &mut returned,
        )?;
    }
    Ok(stats.AuthenticationId)
}

fn same_login_image(pipe: &NamedPipeClient) -> Result<Option<String>> {
    let mut pid = 0;
    let mut path = vec![0u16; 32768];
    let mut length = path.len() as u32;
    // SAFETY: the borrowed pipe is live throughout. Only the handle returned
    // by OpenProcess is owned. GetCurrentProcess returns a pseudo-handle.
    unsafe {
        GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut pid)?;
        let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?);
        if login_id(*process)? != login_id(GetCurrentProcess())? {
            return Ok(None);
        }
        QueryFullProcessImageNameW(
            *process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )?;
    }
    Ok(String::from_utf16(&path[..length as usize]).ok())
}

fn known_client(image: &str) -> bool {
    let Some(name) = Path::new(image).file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    [
        "Discord.exe",
        "DiscordPTB.exe",
        "DiscordCanary.exe",
        "DiscordDevelopment.exe",
        "Vesktop.exe",
    ]
    .iter()
    .any(|allowed| name.eq_ignore_ascii_case(allowed))
}

pub(super) fn accepted(pipe: &NamedPipeClient) -> bool {
    // Refuse unknown peers before the handshake. An image name is a
    // compatibility check, not a publisher signature.
    matches!(same_login_image(pipe), Ok(Some(path)) if known_client(&path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};

    #[test]
    fn exact_client_basename_is_required() {
        assert!(known_client(r"C:\Apps\Discord.exe"));
        assert!(known_client(r"C:\Apps\discordptb.EXE"));
        assert!(known_client(r"C:\Apps\Vesktop.exe"));
        assert!(!known_client(r"C:\Apps\Discord.exe\helper.exe"));
        assert!(!known_client(r"C:\Apps\NotDiscord.exe"));
    }

    #[tokio::test]
    async fn private_test_pipe_identifies_our_own_test_process_and_rejects_it() {
        let path = format!(r"\\.\pipe\deezer-self-test-{}", std::process::id());
        let server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&path)
            .unwrap();
        let client = ClientOptions::new().open(&path).unwrap();
        server.connect().await.unwrap();
        let image = same_login_image(&client).unwrap().unwrap();
        assert_eq!(
            Path::new(&image).file_name(),
            std::env::current_exe().unwrap().file_name()
        );
        assert!(!accepted(&client));
    }
}
