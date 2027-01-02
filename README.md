<div align="center">

# Fynvi - Jellyfin Desktop Client for Windows

**Your library. Elevated.**

A premium, open-source Jellyfin client built in Rust, featuring cinematic visuals and integrated media playback.

[**Download for Windows**](https://github.com/Eggbert76/Fynvi-Jellyfin/releases/latest) · [User guide](USER-GUIDE.md) · [Changelog](CHANGELOG.md)

[![Windows build](https://github.com/Eggbert76/Fynvi-Jellyfin/actions/workflows/windows.yml/badge.svg)](https://github.com/Eggbert76/Fynvi-Jellyfin/actions/workflows/windows.yml)
[![Release](https://img.shields.io/github/v/release/Eggbert76/Fynvi-Jellyfin)](https://github.com/Eggbert76/Fynvi-Jellyfin/releases/latest)
[![Licence: GPL-3.0](https://img.shields.io/badge/licence-GPL--3.0-blue.svg)](LICENSE)

</div>

![Fynvi home with fictional demonstration data and original placeholder artwork](docs/home.png)

Fynvi (formerly Luma) brings a responsive, cinematic library and an integrated desktop player to a self-hosted Jellyfin server. It is an independent project, not affiliated with Jellyfin.

## Experience Fynvi

- Muted inline video previews, title metadata, responsive spotlight, recently added media and recommendations.
- Movies, series, search, favourites, local watchlist, Continue Watching and episode browsing.
- Integrated libmpv playback with Direct Play, remux and transcoding negotiation, subtitle and audio selection, timeline previews where available, volume controls, next-episode countdown and estimated finish time.
- Fullscreen with auto-hiding controls, in-app and always-on-top picture-in-picture with playback controls, controller navigation and Windows taskbar controls.
- Five themes, a responsive settings hub, reduced motion, monitor-aware high-refresh scrolling, GPU presentation where supported, optional Seerr integration and Discord Rich Presence.
- Live server playback activity with playback method and progress, plus embedded Jellyfin administration for administrators.

![A film playing in Fynvi with the floating playback console](docs/player.png)

Screenshots use fictional demonstration data and original placeholder artwork. No films, television episodes or recordings are distributed.

Fynvi 4.1 adds native Seerr discovery and requests, Trakt watchlists and scrobbling, richer Discord activity, Windows media controls and corner docking. See the [connection guide](USER-GUIDE.md#connected) for optional account setup.

## Install

1. If you installed a previous AppData/MSI edition of Luma, uninstall it in Windows Settings > Apps first. Your session and preferences are retained.
2. Download the latest [Windows x64 installer](https://github.com/Eggbert76/Fynvi-Jellyfin/releases/latest). Follow the wizard to choose an installation directory (by default, `C:\Program Files\Fynvi`) and optional desktop shortcut. Administrator approval is required.
   Existing machine-wide Luma users can upgrade in place using the same installation directory. Existing profiles remain in `%LOCALAPPDATA%\Luma`; new profiles use `%LOCALAPPDATA%\Fynvi`.
3. Setup downloads and verifies the playback engine and WebView2 components before finishing. Jellyfin Media Player is not required. Launch Fynvi and connect to your Jellyfin server.

**Requirements:** Windows 10 (1809 or later) or 11 x64, a working Jellyfin server and internet access during installation. Native corner rounding requires Windows 11.

The installer is not Authenticode-signed, so Windows may show a publisher or reputation warning. Fynvi prefers Direct Play, then negotiates remux or HLS transcoding with Jellyfin when necessary. Transcoding availability depends on server settings. Some subtitle formats and HDR configurations may require additional work.

## Reliability and privacy

Fynvi 4.5 draws library grids and title pages with Direct2D where supported, loads only the artwork on screen, reconnects playback after a dropped stream and recovers damaged settings. It follows Windows display scaling and can be used from the keyboard throughout browsing. An optional preview channel offers betas. See the [changelog](CHANGELOG.md) for the full list.

Fynvi 4.3 refines the library typography, episode details, filter popovers, compact playback console and settings layout. 4.3.1 introduces three consistent materials: Optical Glass for floating controls, Frosted Surface for popovers, and Matte Surface for text-heavy content. 4.4 restores quieter 4.2-inspired controls while retaining frosted and matte surfaces, removes the CPU optical refraction pass, retries missing artwork and distinguishes failed library requests from empty results. The 4.2 foundation adds bounded networking, atomic profile writes and independently verified publisher signatures for in-app updates.

Version 2.3 adds cancellable navigation, expired-session recovery, connection testing, bracketed IPv6 support, keyboard focus navigation and bounded playback reporting. Bare server names default to HTTPS; use explicit HTTP for a trusted local server. The optional Windows proxy setting applies to Jellyfin API requests. Playback uses its own network engine. Diagnostic logs are local, allowlisted and exported only on request. Screen reader support covers the browsing screens, menus and Settings; the player's controls are not covered yet.

## Building from source

Install stable Rust targeting x86_64-pc-windows-msvc, Visual Studio C++ Build Tools and the Windows SDK.

From PowerShell:

    .\build-release.ps1
    .\installer.ps1

The release build remaps local source paths and checks the executable before packaging. The packaging script uses the pinned Inno Setup compiler in portable mode inside `target`. Install the resulting EXE from `outputs` before launching the app. Inno Setup's compiler is a separate tool with its own licence; this project uses it for non-commercial development.

On a Windows desktop, provision the pinned runtimes and run tests:

    .\runtime.ps1
    cargo test --release --locked

The Windows workflow builds the application, provisions the pinned runtimes, runs runtime and negotiation checks, and builds and smoke-tests the unsigned setup executable.

## Project

[User guide](USER-GUIDE.md) · [Changelog](CHANGELOG.md) · [Report a bug or suggest a feature](https://github.com/Eggbert76/Fynvi-Jellyfin/issues/new/choose) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

Fynvi is licensed under the [GNU General Public License v3.0](LICENSE) (GPL-3.0-only). See [third-party notices](THIRD-PARTY-NOTICES.txt) for the locked dependencies. Jellyfin, mpv and WebView2 are separate projects and remain under their own terms. The installer retrieves mpv from [shinchiro/mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261210) and the Microsoft WebView2 SDK loader and Evergreen runtime from Microsoft. They are not redistributed in the Fynvi setup executable. See [installer.iss](installer.iss) for the pinned versions and verified checksums. Fynvi does not provide media or a hosted server.
