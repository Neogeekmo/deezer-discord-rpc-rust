# Deezer Discord RPC

<p align="center">
  <a href="https://github.com/Neogeekmo/deezer-discord-rpc-rust/issues"><img alt="Open issues" src="https://img.shields.io/github/issues/Neogeekmo/deezer-discord-rpc-rust?style=for-the-badge&amp;color=dfb317"></a>
  <a href="https://github.com/Neogeekmo/deezer-discord-rpc-rust/actions/workflows/build.yml?query=branch%3Amain"><img alt="Windows x64 build" src="https://img.shields.io/github/actions/workflow/status/Neogeekmo/deezer-discord-rpc-rust/build.yml?style=for-the-badge&amp;label=windows%20x64"></a>
  <a href="https://github.com/Neogeekmo/deezer-discord-rpc-rust/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/Neogeekmo/deezer-discord-rpc-rust?style=for-the-badge&amp;color=blue"></a>

Play music in the built-in Deezer web player on Windows. By default, the app shares the current track on your Discord profile as `Title - Artist`.

[Install on Windows](#install-on-windows) · [Change what you share](#discord-sharing) · [Mini player and lyrics](#mini-player-and-lyrics) · [Build from source](#build-from-source)

![Discord sharing enabled with the activity name “To the Hellfire - Lorna Shore”](docs/screenshots/presence.png)

## Install on Windows

You’ll need 64-bit Windows, the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) and the Discord desktop app.

1. Download the installer from [Releases](https://github.com/Neogeekmo/deezer-discord-rpc-rust/releases). If there’s no release yet, sign in to GitHub and open the latest successful [Windows build on `main`](https://github.com/Neogeekmo/deezer-discord-rpc-rust/actions/workflows/build.yml?query=branch%3Amain). Under **Artifacts**, download and unzip `windows-x64`.
2. Run `Deezer-Discord-RPC-<version>-x64-Setup.exe`. The installer adds a Start menu entry for your Windows account and offers a desktop shortcut.
3. Open Discord and launch **Deezer Discord RPC**. Sign in to Deezer with your email and play a track. The player blocks sign-in methods that open a separate browser window.

Closing the window keeps music playing by default. Click the tray icon to bring Deezer back or right-click it and choose **Quit** to exit. You can also control playback from the taskbar thumbnail.

## Discord sharing

Click the gear in the player or choose **Settings** from the tray. Open **Discord presence** to preview changes before you save them. When sharing is off or there’s no current track, the preview uses a fictional song that stays on your device.

- Change the activity name, the two lines below it and the cover tooltip. Click `{title}`, `{artist}` or `{album}` to insert it at the cursor. Older templates using `{titre}` and `{artiste}` still work.
- Show or hide the cover, progress bar and links independently. Add up to two buttons for a track, episode, artist or album. Links need a public Deezer ID and may look different across Discord clients.
- Hide podcasts, live radio or uploads. Under **Sharing filters**, enter one phrase per line to match titles, artists or albums. A delay of up to 60 seconds keeps quick skips off your profile.

To listen privately without stopping the music, right-click the tray icon and choose **Pause sharing**. Sharing resumes when you choose **Resume sharing** or restart the app. To keep it off across restarts, turn off **Share what I’m listening to** and click **Save**.

If your profile stays blank, check that sharing is on in both apps and that they’re running in the same Windows session. Upgrades keep your previous settings, including any decision to turn sharing off.

## Appearance

Open **Settings → Application → Playback bar and settings** to choose **Liquid Glass** or **Deezer**. The settings window previews your choice immediately. Click **Save** to apply it to the playback bar without reloading the page. The app remembers it across restarts.

Liquid Glass is the default. It gives the settings window a translucent background and tints the bottom playback bar with the current cover. The rest of Deezer keeps its original appearance. The mini player and synced lyrics keep their separate floating designs with either choice.

## Mini player and lyrics

| Mini player | Synced lyrics |
| --- | --- |
| ![Mini player showing the album art and playback controls for To the Hellfire](docs/screenshots/mini.png) | ![Synced lyrics for To the Hellfire with timing controls](docs/screenshots/lyrics.png) |
| Drag the cover or title to move the floating player. Use the microphone to open lyrics or the arrow to return to Deezer. | Open a UTF-8 `.lrc` file up to 256 KiB and adjust timing in half-second steps. Changing tracks clears the file. |

Hover over the mini player or press **Tab** to reveal the window controls. Drag the progress bar or focus it and use the arrow keys to seek within a song. For live streams, the player hides the timeline.

Drag the cover or title to move the lyrics window. Use the lower-right corner to resize it. **Esc** closes the focused floating window and leaves playback running.

Right-click the tray icon to open either window. The lyrics window looks up the current song on Deezer as soon as it has a track ID. **Karaoke** highlights words as you listen. When only line timings are available, the app estimates word timing. Turn Karaoke off for a static highlight on the current line. Lyrics without timestamps appear as scrollable text.

If Deezer has no synced lyrics or doesn't respond, the window automatically checks [LRCLIB](https://lrclib.net/docs). While the window is open, this sends the song title, artist and, when available, album and duration to LRCLIB, even for songs hidden on Discord. Uploads, podcasts and live radio are excluded. Turn off **LRCLIB** to use only Deezer and local files. The app remembers both switches. **Try again** repeats a failed search.

## Updates and uninstall

Starting with v0.3.3, the app checks GitHub at startup and every 24 hours while running. When it finds a newer stable release, it downloads the Windows installer in the background and verifies its size and SHA-256 against the GitHub release. The app sends no listening history or Deezer credentials. Turn off automatic checks and downloads under **Settings → Application** to use **Check now** instead.

Look for a small purple arrow on the gear. Click it to see the version and download progress. You can keep listening until you're ready. Save or cancel any pending changes, then choose **Restart and install**. The app closes, installs the update silently and reopens with your settings and Deezer session intact. If the download fails, use **Check now** to retry.

Upgrading from v0.3.2 or earlier? Quit the app from the tray and run the [latest installer](https://github.com/Neogeekmo/deezer-discord-rpc-rust/releases/latest) once to get the built-in updater.

<details>
<summary>View application settings</summary>

![Application settings with language selection, update checks, startup and session options](docs/screenshots/app.png)

</details>

To uninstall, choose **Quit** in the tray, then open **Windows Settings → Apps → Installed apps → Deezer Discord RPC → Uninstall**. The uninstaller removes the app, shortcuts and matching Windows startup entry. Choose **Yes** to delete your preferences, saved session, cookies and WebView2 caches too. Choose **No** to keep them for a reinstall.

> The standalone executable uses the same profile. If you’re switching to the installer, turn off **Start with Windows** in the standalone copy before you quit it. You can turn it back on in the installed app.

## Languages

The app uses your Windows language when available and falls back to English. Choose one of 27 options under **Application → Language** and click **Save** to change the menus, settings, mini player and lyrics window. [Deezer’s website](https://www.deezer.com/en/) has its own language setting.

العربية · Български · Čeština · Dansk · Deutsch · English · English (US) · Español · Español (Latinoamérica) · Français · Hrvatski · Italiano · Magyar · Nederlands · Polski · Português (Brasil) · Português (Portugal) · Română · Русский · Slovenčina · Slovenščina · Srpski · Suomi · Svenska · Türkçe · Українська · 日本語

<details>
<summary>See the right-to-left layout</summary>

![Arabic interface with a right-to-left Discord activity editor](docs/screenshots/arabic.png)

</details>

## Privacy and local data

The player blocks known trackers by default. Under **Privacy**, you can see the last 100 requests the player blocked. The log shows the time, domain and reason for each block. It omits paths and query strings and clears when you quit.

<details>
<summary>View a sample log</summary>

![Privacy settings showing the blocked request log with sample entries](docs/screenshots/privacy.png)

</details>

- **Deezer** runs in WebView2. The app reads playback details for Discord sharing, session restore and the two floating windows. The player page can open settings through the gear but can’t run arbitrary app commands.
- **Discord** receives your activity through [Discord RPC](https://docs.discord.com/developers/topics/rpc) on your PC. The app asks Discord to clear it when you pause playback or sharing, or when playback data goes stale. If Discord disconnects, removal may take longer.
- **Settings** live in `%LOCALAPPDATA%\DeezerDiscordRPC-Rust\data\settings.json`. The adjacent `webview` and `panels` folders contain separate browser profiles. Optional session restore saves the last supported page, public track ID and position. Press play to resume.
- **Start with Windows** immediately updates the `DeezerDiscordRPC-Rust` entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Most other changes take effect when you click **Save**.

## Build from source

On Windows x64, install stable Rust with the MSVC toolchain, Visual C++ Build Tools, a Windows SDK and WebView2. From the repository root, build and run the app with PowerShell.

```powershell
cargo build --release --locked
.\target\release\deezer-discord-rpc.exe
```

### Package and publish

To build and test the installer, run this script in PowerShell 7.2 or newer.

```powershell
./packaging/package.ps1 -SmokeTest
```

The script writes the unsigned installer and its `.sha256` file to `dist/`. On the first run it downloads a pinned portable [Inno Setup](https://jrsoftware.org/isinfo.php) compiler and three [installer translations](https://jrsoftware.org/inno-setup/translations) to `target/tools` and verifies their SHA-256 hashes.

`-SmokeTest` uses a separate application ID and dummy profile to test installation, silent upgrade, restart and both uninstall options. Only an explicit silent update with `/UPDATE=1` relaunches the player. For unattended removal, `unins000.exe /VERYSILENT` keeps user data unless you add `/PURGEDATA=1`.

When publishing a stable GitHub release, use a tag like `v0.4.0` on `main`. The workflow also accepts `0.4.0`, but older versions of the app require the `v` prefix to detect updates. You can also push the tag from the release commit on `main` using PowerShell.

```powershell
$tag = 'v0.4.0'
git tag $tag && git push --atomic origin main "refs/tags/$tag"
```

The [Windows workflow](.github/workflows/build.yml) sets the version in `Cargo.toml` and `Cargo.lock` from the tag before testing and building the app and installer. These changes stay on the runner. You don't need to edit or commit either file.

The workflow tests the installer and publishes it with its checksum. If a release already exists for that tag, the workflow attaches the files without overwriting existing assets. Branch builds use the version in the repository and upload workflow artifacts only.

### Verify changes

```powershell
cargo fmt --all -- --check
cargo clippy --release --all-targets --locked -- -D warnings
cargo test --release --locked
```

Run the optional integration tests individually on Windows. The login and release checks contact public endpoints. The installer test downloads and verifies the latest public package without running it. The screenshot test overwrites the six README images and loads the cover from Deezer.

```powershell
cargo test --release --locked local_panels -- --ignored
cargo test --release --locked settings_button_click -- --ignored
cargo test --release --locked deezer_login_page -- --ignored
cargo test --release --locked public_release -- --ignored
cargo test --release --locked public_installer -- --ignored
cargo test --release --locked readme_screenshots -- --ignored
```

## Credits

The screenshots use [“To the Hellfire” by Lorna Shore](https://www.deezer.com/track/1378715952), its Deezer cover and a [short timed lyric excerpt](https://lrclib.net/api/get/4057298). Playback, Discord status and log entries in the screenshots are examples.

The code is available under the [MIT license](LICENSE). Rich Presence uses the public application ID of [Neogeekmo](https://github.com/Neogeekmo)’s Deezer RPC app. This independent project is unaffiliated with Deezer and Discord.
