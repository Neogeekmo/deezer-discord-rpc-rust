# Deezer Discord RPC

Play music in the Deezer web player on Windows and choose what appears on your Discord profile. Preview your activity, hide specific tracks, or keep playback private. **Sharing is off by default.**

[Windows releases](https://github.com/Neogeekmo/deezer-discord-rpc-rust/releases) · [Install](#install-on-windows) · [Updates](#updates-and-uninstall) · [Build from source](#build-from-source)

![Discord activity editor and preview showing To the Hellfire by Lorna Shore](docs/screenshots/presence.png)

## Install on Windows

1. Download `Deezer-Discord-RPC-<version>-x64-Setup.exe` from [Releases](https://github.com/Neogeekmo/deezer-discord-rpc-rust/releases). If there is no installer yet, [build one locally](#package-and-publish).
2. Run the installer. It installs for your Windows account and creates a Start menu entry. The desktop shortcut is optional. The app requires a current [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).
3. Open **Deezer Discord RPC** and sign in to Deezer with your email. Sign-in flows that require a separate browser window are blocked.
4. Open **Settings** using the gear near the top right of the player or right-click the tray icon. To share music, open the Discord desktop app, enable **Share what I’m listening to**, click **Save**, and play a track.

Closing the main window keeps music playing by default. Left-click the tray icon to bring Deezer back. Right-click for **Show Deezer**, **Mini player**, **Synced lyrics**, **Settings** and **Quit**. **Pause sharing** appears when sharing is enabled. Playback controls are also available on the taskbar thumbnail.

## Make the activity yours

- Choose an activity name and edit the two lines and cover tooltip. Insert `{title}`, `{artist}` or `{album}` at the cursor. Older templates using `{titre}` and `{artiste}` still work.
- Toggle album art, progress and links independently. Add up to two buttons linking to a track, episode, artist or album. The app skips links that lack a public Deezer ID.
- Exclude podcasts, live radio, uploads or matching words in titles, artist names and albums. Enter one phrase per line. A delay of up to 60 seconds keeps short skips off your profile.
- **Pause sharing** requests immediate removal until you resume or restart. To turn it off permanently, disable sharing and save.

The preview uses a fictional track when sharing is off or no track is available. The example stays local. Discord clients can render links and buttons differently. If nothing appears, check Discord’s activity privacy settings and make sure both apps run in the same Windows session.

## Mini player and lyrics

| Mini player | Synced lyrics |
| --- | --- |
| ![Mini player showing the album art and playback controls for To the Hellfire](docs/screenshots/mini.png) | ![Synced lyrics for To the Hellfire with timing controls](docs/screenshots/lyrics.png) |
| Keep playback controls above other windows. Use the microphone to open lyrics or the arrow to return to Deezer. | Open a UTF-8 `.lrc` file up to 256 KiB and adjust timing in half-second steps. Changing tracks clears the file. |

Online lyrics are optional. While **LRCLIB** is enabled, the lyrics window sends the title, artist, album and duration of eligible tracks to [LRCLIB](https://lrclib.net/docs). Discord filters apply only to Discord. Closing the lyrics window turns lookup off.

## Updates and uninstall

![Application settings with language selection, update checks, startup and session options](docs/screenshots/app.png)

By default the app checks this repository’s latest stable GitHub release at startup and every 24 hours while running. Change this under **Application** or use **Check now**. The check sends no listening history or Deezer credentials.

When a newer Windows installer is available, the gear and tray settings entry show the version. Choose **Download** in **Application** to open the installer link in your browser. Quit the app, then run the downloaded installer to upgrade in place. Your settings and sign-in survive upgrades.

To remove the app, choose **Quit** in the tray, then open **Windows Settings → Apps → Installed apps → Deezer Discord RPC → Uninstall**. The uninstaller removes the installed files, shortcuts and matching Windows startup entry. Choose **Yes** when prompted to also delete preferences, saved session, cookies and WebView2 caches. Choose **No** to keep them for a reinstall.

> The standalone Rust executable uses the same profile. Before moving from a standalone copy, disable **Start with Windows** in that copy, quit it, then enable startup in the installed app if needed.

## Languages

**Application → Language** follows the Windows locale by default, with English as the fallback. Select a language and save to change the app menus, settings, mini player and lyrics window. Deezer’s website has its own language setting.

The [Deezer web language selector](https://www.deezer.com/en/) is the reference for the 27 options, including regional variants.

العربية · Български · Čeština · Dansk · Deutsch · English · English (US) · Español · Español (Latinoamérica) · Français · Hrvatski · Italiano · Magyar · Nederlands · Polski · Português (Brasil) · Português (Portugal) · Română · Русский · Slovenčina · Slovenščina · Srpski · Suomi · Svenska · Türkçe · Українська · 日本語

<details>
<summary>See the right-to-left layout</summary>

![Arabic interface with a right-to-left Discord activity editor](docs/screenshots/arabic.png)

</details>

## Privacy and local data

![Privacy settings showing the in-memory blocked request log with sample entries](docs/screenshots/privacy.png)

Known tracker blocking is on by default. The log shows up to 100 recent blocked requests with time, domain and reason. It omits paths and query strings and disappears when you quit. This log covers the player’s request filter only.

- **Player.** The app embeds Deezer in WebView2. It reads playback metadata when sharing, session restore or a floating window needs it. The gear can open settings. The player has no general native command bridge. Deezer can change its player interface independently.
- **Discord.** The app sends activity to a supported local desktop client using [Discord RPC](https://docs.discord.com/developers/topics/rpc). It requests removal on pause or stale playback. A disconnected Discord client may delay removal.
- **Storage.** Preferences live in `%LOCALAPPDATA%\DeezerDiscordRPC-Rust\data\settings.json`. The adjacent `webview` and `panels` folders contain separate browser profiles. Session restore is optional and saves the last compatible page, public track ID and position. Start playback manually to resume.
- **Windows startup.** This switch immediately changes the current user's `DeezerDiscordRPC-Rust` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Most other settings require **Save**.

## Build from source

The supported target is Windows x64. Install stable Rust with the MSVC toolchain, Visual C++ Build Tools, a Windows SDK and WebView2.

```powershell
cargo build --release --locked
.\target\release\deezer-discord-rpc.exe
```

### Package and publish

From the repository root in PowerShell 7.2 or newer, run

```powershell
./packaging/package.ps1 -SmokeTest
```

The script builds the app and uses a pinned portable [Inno Setup](https://jrsoftware.org/isinfo.php) compiler under `target/tools`. The first run downloads the compiler and three additional [installer translations](https://jrsoftware.org/inno-setup/translations) and verifies their SHA-256 hashes. The setup executable and its `.sha256` file land in `dist/`. The installer is unsigned.

`-SmokeTest` exercises installation, reinstallation, keep-data removal and full cleanup with a separate application ID and dummy profile. For unattended removal, the installed `unins000.exe /VERYSILENT` keeps user data unless you add `/PURGEDATA=1`.

To publish, bump the version in `Cargo.toml`, refresh `Cargo.lock`, and push a matching stable tag such as `v0.3.0` on the release commit. The [Windows workflow](.github/workflows/build.yml) runs checks and installer tests before creating a GitHub release with the installer and checksum. Branch builds upload workflow artifacts only.

### Verify changes

```powershell
cargo fmt --all -- --check
cargo clippy --release --all-targets --locked -- -D warnings
cargo test --release --locked
```

Run the optional integration tests individually on Windows. The login and release checks contact public endpoints. The screenshot test overwrites the six README images and loads the cover from Deezer.

```powershell
cargo test --release --locked local_panels -- --ignored
cargo test --release --locked settings_button_click -- --ignored
cargo test --release --locked deezer_login_page -- --ignored
cargo test --release --locked public_release -- --ignored
cargo test --release --locked readme_screenshots -- --ignored
```

## Credits

The screenshots use [“To the Hellfire” by Lorna Shore](https://www.deezer.com/track/1378715952), its Deezer cover and a [short timed lyric excerpt](https://lrclib.net/api/get/4057298). Playback, Discord status and log entries in the screenshots are examples.

The code is available under the [MIT license](LICENSE). Icons and the public Discord application ID come from [CuteTenshii and contributors](https://github.com/CuteTenshii/deezer-discord-rpc). This independent project is unaffiliated with Deezer and Discord.
