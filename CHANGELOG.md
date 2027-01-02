# Changelog

## 4.5.0 - Engine

Drawing and artwork
- Draw library grids, season lists and title pages with Direct2D on supported graphics hardware. Home, menus, search and the player controls keep the earlier drawing path, which also takes over if Direct2D fails.
- Compose a title page's background once instead of on every frame.
- Load only the artwork on screen, in order, and stop waiting for artwork from pages you have left.
- Decode artwork in the background, at the size it is drawn.

Playback
- Reconnect at the same position when a stream is cut off, keeping volume, speed and tracks. Fynvi tries for at least 30 seconds before it reports an error.
- Act on pause, seek and track changes as soon as they are made, and close promptly while a video is still loading.
- Remember audio and subtitle choices for films as well as series.

Reliability and security
- Repeat a library request once when the connection drops before the server replies. Changes, such as marking an item watched, are never sent twice.
- Keep a copy of settings and the local watchlist from the last good start. If the settings file is damaged, restore that copy and keep the damaged file, instead of silently starting from defaults.
- Stop a title page's remaining requests when you leave it.
- Update serde_json and serde to fix three published security advisories, including a stack overflow when parsing untrusted server responses.

Updates
- Add Preview releases, off by default, to be offered betas and release candidates.
- Say why an update check, download or verification failed, and offer Try again.
- Ask before setup replaces a newer version with an older one. Silent setup refuses.

Accessibility and display
- Follow Windows display scaling on each screen. Fynvi, its player controls and its text grow with the setting and stay sharp.
- Use the whole interface from the keyboard: arrow keys move between cards and scroll the page, the Menu key opens a card's actions, and Back returns to the card you came from. The focus outline follows each control's shape.
- Begin screen reader support. Buttons, cards, menus and messages in the browsing screens have names and can be pressed. The player is not covered yet.
- Follow the Windows settings for animation, transparency and high contrast until Fynvi's own are changed.
- Keep text and controls readable over bright artwork, and make scrollbars, switches and field outlines easier to see.
- Name icon buttons after a short pause, find commands with Ctrl+K, choose Row order and Subtitle language from a menu, and explain problems in plain words.

Development
- Check dependencies against the RustSec advisory database on every change and daily. Clippy warnings now fail the build.
- Write the SHA-256 file with each build, and check the checksum and publisher signature when a release is published.
- Add optional local timing and `measure.ps1` to compare two builds. Timing is off unless requested and records no titles, addresses or account details.

## 4.4.0 - Refinement

- Restore restrained, 4.2-inspired translucent control surfaces with softer edges. Preserve frosted popovers, matte content, reduced transparency and compact playback controls.
- Remove the per-control CPU lens sampling pass; retain bounded backdrop blur for frosted popovers.
- Retry failed or missing artwork after a bounded cooldown, without permanently pinning placeholders in the decoded image cache.
- Distinguish malformed responses and failed episode, related-title and surprise requests from valid empty results. Offer retry on title detail failures.
- Extend automated regression coverage for artwork failure, glass material contrast and malformed library responses.

## 4.3.2 - Optical

- Bounded optical backdrop refraction with curved edge displacement, adaptive smoke tint and directional specular highlights on in-app floating controls.
- Separate video layers retain a translucent fallback; frost, matte and reduced transparency remain unchanged.
- Added refraction geometry, pixel and contrast tests.

## 4.3.1 - Materials

- Dedicated Optical Glass, Frosted Surface and Matte Surface recipes with shared theme-aware colours, opacity, edge lighting and antialiased corners.
- Optical controls for navigation, search, spotlight, playback, picture-in-picture and artwork counts; frosted menus, dialogs, server activity popovers and track selectors; matte settings, library list rows and server activity page.
- Real bounded backdrop blur on in-app frosted panels where available; dense frosted fallback for the separate video window and unsupported capture paths. No new GPU shader or live video capture.
- Reduced transparency selects solid materials, including the optical playback layer; playback retains the background-free title and mini-player seek bar.
- Added all-theme material recipe and pixel fixture tests.


## 4.3.0 - Refinement

- Calmer, more legible glass materials with consistent control corners and the existing solid transparency fallback.
- Responsive Home and detail text, measured synopsis wrapping, dedicated episode title and season/episode badge, and View season at compact window sizes.
- Filter popovers separate field and value, highlight the current choice, and use Escape to dismiss or Left to return to the filter list.
- More readable settings rows, wider value buttons, bounded ultrawide layouts and wrapping descriptions.
- Compact playback console shows elapsed time, seek target and control hints.
- Empty search and library results provide useful recovery actions rather than an unexplained blank screen.
- Updated splash and Windows release build verification.

## 4.2.0 - Foundation

- Shared WinHTTP connection sessions with separated proxy/timeout policies, disabled cookies, read deadlines, capped request lanes and a bounded artwork queue across page changes.
- Home retains the last complete snapshot when a required section fails; refresh to retry instead of showing an incorrectly empty library.
- Playback negotiation includes the actual resume position; encrypted pending final progress can retry when Home reconnects, only if the server position is unchanged and the item is not marked watched.
- Atomic session, profile, preference and integration writes; interrupted updater files can be recovered.
- In-app installation requires an independent pinned publisher signature in addition to GitHub's checksum; unsigned releases remain available via the browser.
- Fix compact Continue Watching title/badge overlap; retain season/episode information in a combined caption at smaller heights.
- Additional regression tests and Clippy diagnostics in CI.

## 4.1.3 - Library polish

- Accent-tinted glass unwatched badges adapt to the selected theme, with a solid reduced-transparency alternative.
- Series library captions show the release year without repeating the item type.

## 4.1.2 - Typography and artwork

- Stronger section headings and a clearer three-line hierarchy for episode resume cards, with consistent text weights across rendering engines.
- Prefer provider-supplied TMDB posters for movies and series, with a local Jellyfin fallback. Optional connected Seerr can supply the poster when Jellyfin's remote artwork endpoint is unavailable. Artwork on the server stays unchanged.
- Jellyfin artwork cache keys include image revision tags; updated posters, logos and backdrops appear when refreshed metadata is loaded.
- Online poster lookup uses spare background artwork capacity and a daily cache. Disable it in Appearance to use only Jellyfin's artwork.

## 4.1.1 - Mini-player repaint fix

- Restore the library behind the mini-player as it moves and snaps to a corner, preventing black trails without redrawing the entire page.

## 4.1.0 — Connected

- Explore now includes native Seerr discovery, search, film and season requests, request status, Trakt watchlists and recommendations. Local TMDB matches open Jellyfin details.
- Trakt device linking and optional playback scrobbling. Windows encrypts saved service credentials per Jellyfin profile.
- Discord Rich Presence adds episode details, playback timing, an optional public poster from Seerr and a privacy switch.
- Optional Windows media keys and artwork, draggable corner docking, playback method and HDR details, artwork accents and animated poster transitions.
- Installer downloads show progress and ask before closing Fynvi to run setup.

## 4.0.2

- View season opens the current episode's season with the episode in view. Back returns to the episode.
- Detail artwork fades behind the navigation controls. Reduced transparency keeps the solid header.

## 4.0.1

- Removed the extra Resume button beside Continue watching. Use each card's play button to choose a title, or press Ctrl+R for the first unfinished item.

## 4.0.0 — Immersion

- Title pages use full-width still artwork, ambient colour, grouped playback actions and watched markers. Series badges include media information for the episode the Play button will start.
- Resume directly from the Continue watching heading. Recommendations can draw on two recent titles and exclude repeated, finished and in-progress suggestions.
- Playback settings add optional automatic intro and credit skips, fullscreen on play, and per-series audio and subtitle languages. Scrubbing can use chapter images when trickplay is missing.
- Home requests run concurrently. Encrypted local snapshots let you browse previously loaded pages while Jellyfin responds. Fynvi preloads the first Movies and Series pages after discovery and remembers recent title tabs, seasons and positions.
- On supported hardware, exposing an unchanged window can reuse the current GPU frame without another upload.

## 3.2.5

- The startup logo now stays fully visible for 1.6 seconds after the 0.8-second fade.

## 3.2.4

- The startup logo fades in over 0.8 seconds and stays visible for another 0.8 seconds. Reduced motion still skips the splash screen.

## 3.2.3

- Home updates only the preview area on supported hardware and skips redundant drawing behind loaded artwork.
- The artwork cache favours recently displayed images and uses a soft 256 MiB pixel budget.
- Series pages avoid copying the full episode list on each redraw.
- Playback does less background work while controls are hidden. Progress reporting and optional Discord activity continue.

## 3.2.2

- Discord Rich Presence now uses Fynvi's application ID. Enable sharing in Settings > Integrations. It starts off, including after upgrading from a custom ID.
- Sharing starts when the player reports playback and follows pause and resume. Turning it off clears the activity, including during picture-in-picture.

## 3.2.1

- Movies and Series now have a single Filter dropdown beside the heading. It shows how many settings differ from the defaults and keeps sorting, view options and Reset all together.
- Card hover responds immediately and eases over 85 ms using the display animation clock. Moving across a card's controls no longer restarts the lift.

## 3.2.0 — Cinema

- F8 switches to larger cards and text. Controller Start toggles Cinema Mode while browsing. The D-pad and A/B also work in popovers.
- Home favours fresh Spotlight titles across visits. Recently released, Hidden gems, filtered similar picks and genre-based Surprise me help you choose. Ctrl+R resumes the first in-progress title.
- Movies and Series remember filters, sorting and list or poster layouts. Explore, profiles and watchlists use native Fynvi popovers.
- Title pages keep still artwork, stronger ambient colour, season transitions, episode ratings and overviews where space permits.
- Press T in the player for speed, subtitle offset, sleep timer and chapters. Scrubbing shows a floating preview with Jellyfin trickplay. Pause and next-episode screens have updated artwork and timing.
- Added encrypted profile switching and a GitHub installer download with digest verification and explicit install confirmation. Discord sharing remains optional.

## 3.1.6

- Windowed playback controls now slide out of view after 2.6 seconds of inactivity, just like fullscreen. Move the mouse to bring them back. Open track menus and active slider drags keep the bar visible.

## 3.1.5

- Series posters show a blue badge with the signed-in user's unwatched episode count when Jellyfin supplies it. Larger counts expand to fit. Fully watched titles keep their existing tick.

## 3.1.4

- Choose seasons from a themed dropdown with episode counts, a tick beside the current season and a Specials entry when available.
- Scroll longer lists or use the arrow keys, Home, End and Page Up/Down. Enter selects a season. Escape or clicking outside closes the list.

## 3.1.3

- Keep video previews on Home. Opening a movie or series stops Spotlight, and hovering over episodes leaves their artwork still.
- Use higher-resolution backdrops on wide displays and carry artwork colours into the episode area when ambient lighting is enabled.
- Replace the large details panel with tab navigation and larger episode cards, with viewing status when space permits.

## 3.1.2

- Spotlight now sizes the More info button to its text and icon so the full label fits on wide and maximised windows.

## 3.1.1

- Spotlight now samples up to seven distinct movies and series from your Jellyfin library each time Home loads. Press F5 on Home for another selection. Recently Added stays in date order.
- If the random sample is unavailable, Spotlight shuffles recent titles locally.

## 3.1.0

- Home gives short Continue Watching queues larger cards and reduces Spotlight height when the row is available. Spotlight thumbnails stay in place as you change titles.
- Compact navigation leaves space for Search. Wider windows show a separate Ctrl+F hint.
- In-progress movie and episode details show a progress line and minutes remaining where space allows. The backdrop and Play button follow the selected theme.
- The floating console shows remaining time. Hover over the timeline to preview a seek time and projected finish while the current position stays visible.
- Appearance now groups library display, motion and transparency, and Home preferences separately.

## 3.0.0 - Glass

- Keep Home, Movies, Series and Favourites aligned without a redundant Back button. Search, title details, paged results and Settings retain their return controls.
- Personalise Home, use Ctrl+K for quick actions and check permitted live streams from the activity popover.
- Enjoy floating playback controls, a clearer mini-player and configurable subtitle defaults.
- Refine navigation with smooth transitions, rounded glass surfaces, theme previews and independent reduced motion and transparency preferences.
- Upgrade the existing stable installation in place. Alpha profiles stay separate.

## 3.0.0-alpha.4.1 - Navigation and edges

- Remove tab backgrounds and animate the active underline and page entrance. Respect reduced motion.
- Smooth circular glass backgrounds, shared rounded panels and the playback console outline. Retain the existing cog artwork.

## 3.0.0-alpha.4 - Glass Engine

- Navigation, search and library popovers sample the underlying frame through a reusable, downsampled two-pass blur. Reduced transparency skips sampling and uses solid controls.
- Settings uses Direct2D rounded gradients where available, theme previews and circular colour swatches with selection marks.
- The floating playback console uses a lighter translucent gradient over the separate video surface. The mini-player timeline stays clear.

## 3.0.0-alpha.3.2 - Mini-player refinement

- Remove the glass panel behind the mini-player timeline, keeping the controls and subtle video scrim.

## 3.0.0-alpha.3.1 - Glass refinement

- Keep the floating playback console and track popovers in stable native window layers; skip identical frame uploads and redraw controls only when their hover target changes. Avoid repeatedly raising the header or pause overlay and preserve seek, volume and fullscreen controls.
- Refine Settings with quieter divided preference rows, a restrained sidebar, responsive grouped appearance controls and clearer typography on large displays.
- Make the Home navigation, search box and quick controls more compact while retaining the glass aesthetic and existing actions.

## 3.0.0-alpha.3 - Glass design preview

- Shared glass materials, secondary controls, Settings cards, context popovers and toast styling; reduced-transparency preference.
- Centred floating video console with full-height video, retained seek, track menus, volume, finish time and fullscreen auto-hide; coordinated compact-player styling.
- Home activity popover with permitted streaming sessions, progress and playback method, plus the existing full activity view.
- Personalised Home section priority and visibility, adaptive artwork tint, cinematic detail shelf, quick commands via Ctrl+K and first-sign-in personalisation prompt.
- Subtitle default, preferred language, remembered language selection for matching tracks, and pause synopsis.
- Corrected hero button vertical alignment and human-readable connection errors.
- Direct2D Settings remains native; the full GPU-native library and advanced live refraction are not implemented in this preview.

## 3.0.0-alpha.1 - Rendering foundations

- Extracted shared Rust models, endpoint handling, scroll physics and portable drawing commands into fynvi-core.
- Added a direct Direct2D/DirectWrite Settings renderer, with compatibility fallback when unavailable. Existing library and video paths are retained.
- Added native scene and layout parity checks across five Settings categories and three window sizes.
- Installed separately from stable with an isolated profile, separate shortcuts and stable updates disabled.
- This is a development preview; native GPU performance and clean-machine installation need physical testing.

## 2.7.2 - High-refresh scrolling

- Scroll frames now use a monitor-aware high-resolution waitable timer, paced independently of network and playback polling. Missed frames are skipped, not queued, and the timer stops when scrolling settles.
- Direct2D presentation no longer adds an extra refresh wait. The existing software rendering fallback is retained.
- Artwork blits reuse a memory drawing context, and artwork/network updates coalesce into the next scroll frame instead of forcing an extra repaint.
- Actual frame rates remain dependent on rendering cost and Windows composition. Older or unsupported systems use ordinary timers.

## 2.7.1 - Responsive settings and fluid scrolling

- Settings now uses the available window width instead of a centred 1280-pixel column. The fixed sidebar, responsive two-column groups and larger ultrawide controls adapt to the screen.
- Replaced the short per-notch scroll easing with a time-based, subpixel critically damped motion model. Repeated wheel events preserve velocity, direction reversal discards the old travel, and Settings uses the same animation.
- Increased animation timer responsiveness and reduced repeated GDI brush allocation and text measurement work.
- Reduced motion and the smooth-scrolling switch still provide immediate scrolling.

## 2.7.0 - Picture in picture

- Redesigned the in-app video dock and always-on-top compact player with a translucent, auto-hiding control overlay and rounded dock corners.
- Added distinct expand and close controls, play/pause, ten-second seek buttons, mute, title and episode information, and a draggable timeline with elapsed time.
- Restoring the player preserves the same embedded playback window and stream. Clicking unused video space reveals controls instead of unexpectedly expanding.
- Cached mini-player painting and reduced-motion support keep the overlay responsive without redrawing the whole library.

## 2.6.2 - Spotlight refinement

- Restored manual Home preview playback and replay controls, with explicit loading and retry states and a clear artwork fallback.
- Added bounded first-frame loading, software decoding fallback and alternate episode selection when a preview fails.
- Improved hero activation while partially scrolled, rotation behavior and antialiased Home controls; reduced hover glow rendering work.

## 2.6.1 - Settings cleanup

- Removed the redundant Dashboard shortcut and its navigation path from Server activity. The dedicated Settings sidebar entry remains, with administrator permission checking.
- Server activity is now focused exclusively on playback sessions and refresh controls.

## 2.6.0 - Refined Settings

- Rebuilt Settings as a native, scrollable hub with dedicated Appearance, Playback, Integrations, Connection, and Updates & support pages.
- Theme and accent options, playback switches, Seerr, Discord and trusted update folder are visible controls instead of nested Windows menus.
- Server activity and Jellyfin Dashboard are separate direct destinations; Dashboard verifies administrator permissions before opening, without requiring the activity view.
- Update checks display status and release links in Settings; repair guidance and diagnostic export are accessible from the same page.
- Existing profiles, settings keys, and windowed/fullscreen playback behavior are preserved.

## 2.5.0 - Fynvi

- Luma is now Fynvi, with a new wordmark, app icon, installer branding and updated docs.
- Floating playback header with transparent background, shadowed title and episode text, and fading Back arrow.
- Existing Luma installation identity and profile remain compatible; new installs use Fynvi directories.

## 2.4.0 - Flow

- Immediate, time-based smooth scrolling with responsive direction changes, less work during scrolling, cached fonts and artwork scaling.
- Responsive, shorter Home hero with softer gradients, labelled spotlight thumbnails, smaller preview indicators and consistent card radii.
- Hero crossfades and artwork loading fades that respect reduced motion; Explore navigation and Refresh library (F5).
- Fading top-left playback overlay with series, season, episode and title information, alongside Back.
- In-app picture-in-picture preserves the playing video while browsing, with pause, return and close controls. The separate compact window remains available.

## 2.3.0 - Foundations

- Responsive navigation and cancellation during slow server requests; outdated results can no longer replace the current page.
- Clear expired-session recovery, connection testing and actionable retry states.
- Bounded playback progress reporting with final stop reporting and a warning when syncing fails.
- HTTPS by default for bare addresses, explicit HTTP, IPv6 and additional hostname support; optional Windows system proxy for Jellyfin API requests.
- Keyboard focus and navigation improvements, with lower idle and minimised render timer frequency.
- Aligned home hero content, a centred primary action, labelled More info and clearer finish-time wording.
- Local, opt-in diagnostic export using allowlisted event codes without account, media or endpoint details.
- Release builds remap local build paths and installer packaging checks the executable for embedded local paths.

## 2.2.1 - Window frame maintenance

- Restore the custom Luma frame reliably after playback and prevent legacy non-client painting while browsing or editing settings.

## 2.2.0 - Server activity

- Live now-playing view with user, device, playback method, pause state and progress.
- Embedded Jellyfin administrator dashboard with normal server authentication.
- Fixed update checks and installer URLs after the GitHub repository rename.

## 2.1.1 — Windows installer

- Traditional machine-wide installation wizard with an installation directory, optional desktop icon and Finish page.
- Default installation directory is Program Files\Luma; personal settings and session data remain in AppData.
- Verified playback and WebView2 components installed during setup, not on first launch.
- Upgrade from the older per-user MSI by uninstalling it first; personal data is retained.

## 2.1.0 — Standalone Edition

- Managed first-run mpv and WebView2 provisioning, with verified pinned downloads and repair from Settings.
- Negotiated Direct Play, Direct Stream and HLS transcoding startup fallback via Jellyfin.
- GitHub stable release checks from Settings, without automatic executable downloads.
- Production playback no longer searches the Jellyfin Media Player installation.

## 2.0.3 — Publication preparation

- Removed the private Seerr server default; users configure their own URL.
- Added feedback when Seerr is not configured and support for clearing its URL.
- Added project documentation, Windows CI build, issue templates and public-safe screenshots.

## 2.0.2

- Normal maximisation respects the monitor's work area.
- Restored windows request subtle native Windows 11 rounded corners.
- Fullscreen playback remains distinct from maximisation.

## 2.0.1

- Fixed duplicate window controls.
- Added context menu actions for Continue Watching, watched state and episode queues.

## 2.0.0

- Redesigned cinematic browsing and native playback controls.
- Added themes, reduced-motion options, previews, recommendations and contextual playback details.
- Introduced the per-user MSI installer.
