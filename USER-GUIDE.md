# Fynvi 4.5.0 — User guide

## Materials

Optical Glass is reserved for floating controls; Frosted Surface is used for menus and popovers; Matte Surface is used for settings and other text-heavy content. Reduced transparency in Settings > Appearance makes the shared materials solid. Frosted surfaces use a denser fallback when backdrop sampling is unavailable (for example, the separate playback window).

## Connected

Open **Settings > Integrations**. The service switches apply across profiles on this Windows account. Keys and Trakt sessions are encrypted with Windows DPAPI and stored separately per Jellyfin server and user. Use a trusted HTTPS address for Seerr. Anyone using the same Windows login and saved profile may use its connected services.

**Seerr** — Save the server URL, then enter the API key from your Seerr settings. A server API key can carry administrative permissions. Only configure it on a trusted PC. Changing the URL requires re-entering the key. To remove it, save a blank key. Open Explore > Seerr discovery for trending titles or request status. For search, type a title in Fynvi's search box and open Explore > Seerr discovery. Selecting a matching Jellyfin title opens its details. For missing titles, choose a film or season and confirm the request. The web view remains available.

**Trakt** — Register your own application at https://trakt.tv/oauth/applications and save its client ID locally. Use the optional app secret field only if required by your own application. Choose Connect, visit the Trakt activation address displayed beside the code and approve access. Explore > Trakt offers the watchlist and film and series recommendations. A missing title can go through Seerr if configured. Scrobble playback is optional and starts with the next video. It uses provider IDs and sends play, pause and stop progress. Existing history is not imported. Disconnect clears the local token. Revoke access on Trakt to invalidate authorisation remotely.

**Discord** — Private activity hides titles, episode details, timing and artwork. Public poster lookup requires the Discord artwork switch and Seerr. Fynvi sends a public TMDB poster address to Discord. It never sends a Jellyfin artwork URL. Timing refreshes on pause, resume and periodically during playback.

**Windows** — Enable Windows media controls before starting playback to expose the title and artwork to system media surfaces. Windows determines where these appear. Play, pause, fast-forward and rewind are supported. Press I inside Fynvi to inspect playback method, resolution and HDR information where available.

**Appearance** — Artwork accents follow the poster palette when ambient lighting is available. Reduced motion skips the poster animation and corner easing. Drag an empty area of the in-app mini-player and release to dock it. The external always-on-top window remains freely positioned.

**Updates** — Download progress is shown under Updates & help. After verification, choose Install and confirm to close Fynvi. Leave Launch Fynvi selected at the end of setup to reopen it. If a check or download fails, Fynvi says why and offers Try again.

**Preview releases** — Off by default. Turn on Preview releases under Updates & help to be offered betas and release candidates as well as stable releases. Turning it off keeps the version you have until a newer stable release is published. Setup also asks before it replaces a newer version with an older one, and refuses when run silently.

**Keyboard** — Tab moves through the controls and the arrow keys move between cards, scrolling as needed. Enter or Space opens, the Menu key shows a card's actions, and Escape goes back to the card you came from. Ctrl+F searches and Ctrl+K also finds commands such as Settings.

**Accessibility** — Fynvi follows the Windows display scaling of each screen, and the Windows settings for animation, transparency and high contrast. Screen readers can read and press the controls in the browsing screens, menus and Settings. The player's controls are not available to them yet; its keyboard shortcuts work.

## Immersion

Use the play button on a Continue watching card to resume that specific title. Ctrl+R resumes the first unfinished item. The Play button on a series identifies the episode used for its format badges. Jellyfin supplies the metadata, so some badges may be absent.

In **Settings > Playback**, enable **Skip intros** or **Skip credits** to jump to the end of marked segments once per playback. Rewind to revisit them. **Automatic cinema mode** opens videos in fullscreen. These three switches start off. **Remember track languages** starts on and remembers manual choices from the audio and subtitle menus for each series or film, including subtitles off. Available languages depend on each episode or film.

Fynvi stores Windows-encrypted snapshots of Home and the first Movies, Series and Favourites pages in the profile's Library-v4 folder. Each snapshot is used for up to 24 hours and refreshed from Jellyfin as you browse. The saved list can be out of date. Press F5 to retry a failed refresh. Playback still requires your server. Close Fynvi and remove Library-v4 to clear these snapshots.

The last three eligible title pages stay in memory for up to five minutes. Switching profiles clears this history. Very large series with over 600 episodes are excluded.

## Cinema

Press F8 while browsing or choose Explore > Cinema Mode. This enlarges library cards and text and enables controller navigation while active. Use the D-pad, A to choose and B to go back. Start toggles the layout outside playback. Press Ctrl+R on Home to resume the first unfinished item. Automatic previews stay on Home.

Choose Filter beside the Movies or Series heading to sort, filter or change view. A–Z filters by starting letter. The View menu also offers List, Large and Compact. Reset clears that library's choices. These preferences are shared on this PC. Resolution and rating results depend on the server's indexed metadata. Series may have no resolution of their own.

Explore > Profiles > Add profile keeps the current sign-in for quick switching. Anyone using this Windows account can switch to its saved profiles. Each saved session uses Windows DPAPI. To remove one, switch to it and sign out. Profiles on the sign-in screen returns to another saved session.

During playback press T or open Audio or Subtitles and select Tools. Change speed, adjust subtitle timing in 0.1-second steps or select a chapter. The timer cycles through 15, 30, 45, 60 minutes and off. It pauses the current video and resets when you leave it. Chapter names and seek images depend on server data.

## Installation

Close and uninstall any old per-user MSI edition of Luma using Windows Settings > Apps > Installed apps. Your existing Jellyfin session, watchlist, preferences and artwork cache under %LOCALAPPDATA%\Luma are preserved. Fynvi reuses an existing Luma profile in place; fresh profiles use %LOCALAPPDATA%\Fynvi. For existing machine-wide installations keep the detected directory when upgrading. If the old MSI was installed under a different Windows account, uninstall it from that account.

Run Fynvi-4.5.0-Setup.exe, approve the Windows administrator prompt, and follow the setup wizard. The default installation folder is C:\Program Files\Fynvi. You can choose the destination and whether to create a desktop shortcut. Setup downloads and verifies the native playback engine and Microsoft WebView2 components before completing. Internet access is required during setup; no other Jellyfin client is needed. The installed DLLs live beside Fynvi.exe and are removed with Fynvi. The shared Microsoft Evergreen WebView2 Runtime is retained. No runtime setup prompt appears on first launch. To repair the installation, rerun the installer. Use Windows Settings > Apps > Installed apps to uninstall. Personal data stays in AppData. The old per-user runtime cache, if present, is no longer used and can be removed separately while Fynvi is closed. The installer is not Authenticode-signed. Fynvi verifies the detached publisher signature before offering an in-app update.

Enter the Jellyfin root address, for example http://192.168.1.50:8096 or http://[::1]:8096. Addresses without a scheme use HTTPS; specify http:// explicitly for a trusted local HTTP server. Replace the example with your server address. Use HTTPS outside a trusted home network. HTTP sends credentials and video unencrypted. Only connect to a trusted server. Use the final address without redirects or /web. DNS names, IPv4 and bracketed IPv6 addresses work. Reverse proxy subpaths are supported.

Fynvi saves a session token protected by Windows DPAPI under %LOCALAPPDATA%\Fynvi\session.bin (or the existing Luma profile directory). Sign out to remove it and request server logout. If the server is unavailable and you need to reset the session, close Fynvi and remove this file. No password is saved to disk by Fynvi.


## Fynvi 3.0

The floating playback console overlays the video and hides automatically in windowed and fullscreen playback. The top-left Back action continues playback in picture-in-picture. Subtitle selection defaults to on under Settings > Playback; choose a preferred language and use the track menu to select or disable a track for a video. Matching subtitle languages are remembered. External or server-burned subtitle availability depends on Jellyfin and the stream.

Use Settings > Appearance to reduce transparency, choose Home row priority, hide category groups and enable or disable adaptive spotlight lighting. Ctrl+K opens the command palette. On Home, the small activity icon opens a live popover; use View all activity to open the full activity page. Non-administrators see only permitted playback.

Glass in the library uses bounded optical backdrop refraction on floating controls and blur in large popovers. The reduced-transparency option, unsupported draw paths and active window resizing use non-refracting alternatives. The embedded video console uses a translucent layered surface, not real-time background refraction. Reduced motion and reduced transparency remain separate settings. New sign-ins are offered a one-time personalisation prompt.

## Version 2.7.2

Smooth scrolling now targets the active monitor refresh rate using a high-resolution animation clock when supported. Actual frame rates depend on GPU, CPU, Windows composition and artwork. The app falls back to ordinary timers when needed.

## Version 2.7.1

Settings expands across wide windows with a dedicated left sidebar and two-column preference groups where space allows. Smooth scrolling applies to both the library and Settings. Wheel events blend into continuing motion; reverse direction to cancel the previous travel. Reduced motion or disabling Smooth scrolling restores immediate movement.

## Version 2.7.0

Use Back during playback to dock the video inside Fynvi, or press P during full-size playback to switch to the movable, always-on-top compact window. Move the pointer over the mini-player to reveal its title, episode, play/pause, ten-second rewind and forward, mute, elapsed time and timeline. Click or drag the timeline to seek. The two top-right buttons return to the main video or stop playback. The controls fade when playback is active and no pointer movement occurs; reduced motion disables the fade animation.

## Version 2.6.2

Home plays muted previews automatically when Settings > Playback > Autoplay previews is enabled. Use the preview control at the top-right of the spotlight to start, stop, replay or retry a clip. If a preview cannot be played, Fynvi falls back to artwork. Autoplay preferences are preserved when upgrading.

Previews only play on Home. Opening a title stops its preview, and hovering over episodes keeps their images still. Select Play or Resume to start watching. Settings > Appearance > Ambient lighting uses colours from the poster or backdrop on title pages. Reduced transparency disables this effect.

## Version 2.6.0

Open the gear to find five settings categories. Appearance offers themes, accent, artwork and motion; Playback contains previews, next-episode, GPU and controller options; Integrations holds Seerr and Discord; Connection holds your server address, proxy and Jellyfin Web; Updates & help contains update checks, the optional trusted signed update folder, repair instructions and diagnostics. Server activity, Dashboard and Sign out have separate entries in the sidebar. Dashboard verifies the current Jellyfin account's administrator permission and the embedded web dashboard may still require its own sign-in. Use the wheel or Page Up and Page Down to reveal additional controls. Changes save immediately except editable service values, which have Save and Cancel buttons.

## Version 2.5.0

Fynvi is the new name for Luma. The playback header uses floating text and a soft shadow instead of a solid panel, and continues to fade on inactivity. Existing machine-wide installs keep their detected directory; the installer replaces the old application and shortcuts when upgrading in place. The existing profile is reused without copying or moving credentials.

## Version 2.4.0

Scroll responds immediately to wheel input, then settles smoothly. Reverse the wheel to change direction without waiting for the old movement. Reduced motion or disabling smooth scrolling makes scroll changes immediate. The shorter Home hero exposes Continue Watching earlier; hover or focus a spotlight thumbnail to see its title. Refresh library is in Explore (F5 still works). During playback, move the pointer to reveal the top-left title, season and episode with Back. Back returns to the library while the video continues in the dock at the bottom right. Select the expand icon to restore full-size playback, or X to stop. The separate always-on-top compact window remains available with P in full-size playback.

## Version 2.3.0

Use Test connection on the sign-in screen to check reachability. Direct connections are the default; the Windows proxy option applies to Jellyfin API requests, not necessarily video playback or the embedded dashboard. Expired saved sessions return to sign-in with the server address retained. Back, navigation and Cancel remain available when loading. Use Tab or Shift+Tab to move focus and Enter or Space to activate a focused control. Page Up and Page Down scroll. Screen-reader support is not yet complete. Updates & help can export a local diagnostic log containing only predefined event codes; no automatic upload occurs. When final playback reporting fails, Fynvi keeps the latest pending position encrypted per profile and retries on Home refresh within 24 hours only if server progress still agrees with the last reported position and the item is not marked watched. Conflicting or stale pending updates are discarded.

## Version 2.2.1

Improved restoration of the custom Windows frame after video playback.

## Version 2.2.0

Open Server activity with F7, the people icon in the wide toolbar, or Explore > Server activity. Playback refreshes every 10 seconds while visible. Administrators can see all active streams; other accounts see only their own sessions. Open the embedded Jellyfin dashboard separately from the Settings sidebar. The dashboard uses the existing Jellyfin Web profile and may require a separate sign-in. Check for updates now uses the renamed Luma-Jellyfin repository.

## Version 2.1.1

Machine-wide Windows setup installs the playback dependencies before launch. Choose the installation location and optional desktop shortcut, then finish the wizard.

## Version 2.1.0

Standalone runtime management, negotiated playback with automatic startup fallback, and Updates & help > Check now to check the public GitHub release. Updates open the official release page only when you confirm.

## Version 2.0.3

Seerr is optional and has no default server address. Configure your own address in Settings > Integrations.

## Version 2.0.2

Normal maximization respects the monitor work area, leaving the taskbar visible. Restored windows request subtle native Windows 11 rounded corners, while fullscreen video uses the full screen.

## Version 2.0.1

Right-click a card or click the three dots on Continue Watching. Use Up and Down, Enter or Escape. Remove from Continue Watching clears the saved position on your Jellyfin account. Mark as watched and Mark as unwatched are separate actions. Play all from here queues the rest of the loaded Continue Watching row. More in Jellyfin Web opens the item in the embedded web client for server-specific actions, which can require a separate sign-in. A single set of caption buttons appears during browsing and Windows handles the title bar in windowed playback.

## Version 2.0

Use the gear to choose Obsidian, Aurora, Ember, Midnight or Sakura. Appearance lets you override the accent. Reduced motion turns off the startup animation, hover scaling, animated placeholders, page and pause fades, automatic title rotation and episode hover clips. Switch off Autoplay separately to stop the main preview. The integrated title strip is for browsing. Drag empty space near the top to move the window. Playback uses standard Windows borders in windowed mode.

Open a series to browse seasons. Leave the pointer over an available episode for about half a second to play a silent inline sample. Episode previews can reveal plot details. Cast portraits and format badges depend on Jellyfin metadata. Pause outside the compact player to see the logo or title, episode, time remaining and estimated finish. These estimates assume playback resumes now.

Build the Windows x64 installer by running cargo build --release --locked and then .\installer.ps1 from PowerShell; the build script obtains a verified portable Inno Setup compiler if needed. The optional updater uses a detached publisher signature, separate from Windows Authenticode. The GitHub setup executable itself is unsigned.

## Home

On Home, a silent background video loads behind the title. A local trailer or theme video takes priority unless Jellyfin reports zero local trailers. Otherwise the preview starts 3% into a film or an available regular episode. This can use the full Direct Play bitrate. Previews never report watch progress. The filmstrip shows the selected title and its 30-second progress. Click another thumbnail or use Left and Right. While scrolling the last composed frame moves with the page. The current frame returns when scrolling settles. With autoplay enabled, rotation advances after about 30 seconds of display when idle. Stop the preview to hold a title. If no video is available the title remains on a dark background. The navigation uses a consistent dark theme surface while scrolling.

Choose Explore to pick a random unwatched film, open your local watchlist or use Seerr. The small screen layout may show a globe icon. Ctrl+F focuses search. Enter searches Jellyfin. F5 refreshes and Escape goes back. Use Page Up and Page Down or the wheel to scroll. Click a Continue Watching play button to resume immediately. Other cards open details.

Home loads recommendations from Jellyfin Similar using a recently played title. Separate film, series, new episode and favourite rows depend on what the account can access. Open a show to choose a season and browse episodes horizontally. The Cast tab opens biographies and matching titles. Similar shows recommendations. Favourite changes your Jellyfin account. Watchlist is local to this Windows profile and Jellyfin account. Badges reflect server metadata, including Atmos only when labelled in the audio streams. They do not confirm the active display mode or sound output.

## Playback

In windowed, fullscreen and mini-player modes the translucent controls slide down after 2.6 seconds of inactivity, including while paused. Move the mouse or use a playback shortcut to bring them back. Track selection and slider drags keep the controls open. With enough space and a known duration, Finishes at shows the local 24-hour finish time assuming normal playback from the current position. Drag the timeline to preview a different finish time. Double-click or press F or F11 for fullscreen. Press P to toggle a compact always-on-top player using the same window. Escape restores the window first. Q stops and returns to the library. Use Space to pause, Left and Right to skip ten seconds, Up and Down for volume and M to mute. Hover the timeline for a time and a thumbnail when the server supplies Trickplay sheets. Click or drag the timeline to seek. Drag the volume slider or use the wheel to adjust sound. Click the speaker to mute. The waveform and caption icons open the Audio and Subtitles panel. Scroll through tracks or use Left and Right to switch tabs, Up and Down to highlight a track, Enter to select and Escape to dismiss. Select Off to hide subtitles. A and J cycle tracks. I toggles playback statistics. S skips the current intro, recap or credits when the server returns a matching media segment. Skipping and thumbnail previews require server data.

At natural episode end an eight-second countdown offers Play now or Cancel if another regular episode was found. Enter starts that episode and Escape cancels. Manual stops do not advance. Fynvi requests hardware decoding and prefers Direct Play. If the server offers a remux or HLS transcode, Fynvi can use those modes and retry startup failures with a more compatible stream. If the stream is cut off part-way, Fynvi reconnects at the same position with the same volume, speed and track choices. It keeps trying for at least 30 seconds before it reports an error. HDR output is left to libmpv's automatic setting; Fynvi does not switch the display into HDR mode. External subtitle files may not appear. Playback progress is reported on start, pause changes, approximately every five seconds and stop.

The Windows taskbar preview provides back ten seconds, pause or play and forward ten seconds. With Fynvi focused, the first XInput controller uses the D-pad to navigate, A to select, B to return and shoulder buttons to page. In playback use A for pause, B to return, D-pad to seek or adjust volume, Start for fullscreen, X for skip and Y for subtitles. Native menus, sign-in and web pages may need the keyboard or mouse.

## Settings and services

The gear opens Settings. Settings includes six accent colours, preview rotation, automatic next episode, controller and GPU presentation switches, Seerr address, Discord Rich Presence and automatic update folder. On supported hardware, Direct2D draws Settings, library grids and title pages, and presents the other screens. Home, menus and preview composition still use CPU rendering. GDI handles unsupported devices, resizing and text entry.

Set your own Seerr address under More settings before opening Seerr. Type a title in search and choose Explore then Search or request in Seerr. Use Seerr requests to review availability and download progress exposed by your installation. Seerr controls login, requests, permissions and progress. Fynvi does not receive your Seerr API key or submit requests automatically. Your PC needs network access to your configured Seerr server and a trusted certificate.

Open Jellyfin Web through Settings or F6. Back to Fynvi or F6 returns from either web view. Web playback uses the server web player. The WebView2 components are installed during Windows setup. Rerun the Fynvi setup executable to repair them if required. Each web view has a separate browser profile. Sign out of each independently.

Discord Rich Presence is off by default, including when upgrading from an older version with a custom ID. Open Discord for Windows, enable activity sharing in Discord's Activity Privacy settings and turn on Settings > Integrations > Discord Rich Presence in Fynvi. Start a film or episode to share its title and pause state. The switch applies to all Fynvi profiles under this Windows account. Switch it off to clear the activity. Fynvi includes the public application ID and requires no Discord token.

Fynvi keeps settings, watchlist metadata, browser profiles and cached images under %LOCALAPPDATA%\Fynvi (or the existing %LOCALAPPDATA%\Luma profile). The artwork cache reuses files for seven days and prunes toward 256 MiB per account on the first new cache write of a session. Native sign-out clears the session token. The cache and preferences remain. Close Fynvi before removing those files. Each start also keeps a copy of readable settings as options.backup.json. If options.json is damaged, Fynvi restores that copy and keeps the damaged file as options.damaged.json. To clear settings and the watchlist completely, remove all three files.

## Optional automatic updates

For public releases, use Updates & help > Check now. Fynvi checks GitHub without sending Jellyfin credentials. Choose Download to fetch the installer. Fynvi requires both the GitHub release SHA-256 digest and a matching detached publisher signature (`Fynvi-X.Y.Z-Setup.exe.sig`) before enabling Install, and verifies them again before launch. If either is missing or invalid, use View release to inspect the release manually. For optional signed local updates: Point Automatic update folder at an absolute local or shared directory containing Fynvi-X.Y.Z.exe and its matching Fynvi-X.Y.Z.exe.sig. At launch Fynvi checks for a newer version, verifies the detached signature against the embedded publisher public key and launches a verified local copy. Keep opening the original executable. The update folder must be accessible at startup. Clear the field to disable. This signature is specific to the updater and is separate from Windows Authenticode. The current executable has no Authenticode signature.

Build with stable Rust targeting x86_64-pc-windows-msvc and the Windows SDK. Use cargo build --release --locked and cargo test --release --locked. Tests need the media and web runtimes. Set LUMA_BENCH=1 to include synthetic Home scroll timing. LUMA_SIGNED_TEST can point at a matching release executable with its adjacent signature to exercise the signature checks.

The source includes the public verification key and the signing script. The private key stays in the publisher workspace under work\publisher.dpapi protected by Windows DPAPI. Keep it private. Future standalone executable builds in that workspace can be signed with `.\sign-release.ps1 -Exe <path> -Version X.Y.Z`. For a Windows installer use `.\sign-release.ps1 -Exe <setup-path> -Version X.Y.Z -Installer` and upload the adjacent `.sig` asset alongside the installer. Optional `-KeyFile` points at the existing DPAPI-protected publisher key if it lives outside the repository. Never upload that file. Preview versions use X.Y.Z-beta.N or X.Y.Z-rc.N and must be published on GitHub as pre-releases. Before publishing, run `.\verify-release.ps1 -Installer <setup-path> -Version X.Y.Z` with the installer, its `.sig` and `Fynvi-X.Y.Z-SHA256.txt` in one folder. GitHub Actions writes the SHA-256 file with each build and repeats the verification when a release is published. This detached signature is not Windows Authenticode. A new publisher must initialise a separate key pair in a separate source tree without an existing public key before compiling the first release. Existing builds will only trust their original key.

## Artwork sources

Settings > Appearance > Prefer online posters uses current TMDB movie and series posters through Jellyfin's configured remote artwork providers or connected Seerr. Requests for poster images go to TMDB's image CDN without Jellyfin credentials. Your selected server artwork remains intact. Unavailable online images fall back to Jellyfin. Switch the option off to use server artwork only. Press F5 after updating server artwork to reload metadata and its image revision tags.

Poster artwork supplied by The Movie Database (TMDB). This product uses the TMDB API but is not endorsed or certified by TMDB.
