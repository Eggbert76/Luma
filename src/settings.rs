//! Native settings hub. All preferences retain their existing storage keys.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Category {
    #[default]
    Appearance,
    Playback,
    Integrations,
    Server,
    Updates,
}
impl Category {
    pub const ALL: [(Self, &'static str, u32); 5] = [
        (Self::Appearance, "Appearance", 0xe790),
        (Self::Playback, "Playback", 0xe768),
        (Self::Integrations, "Integrations", 0xe943),
        (Self::Server, "Connection", 0xe968),
        (Self::Updates, "Updates & help", 0xe895),
    ];
}
#[derive(Default)]
pub struct Settings {
    pub native_active: bool,
    pub category: Category,
    pub scroll: i32,
    pub target: i32,
    pub(crate) motion: ui::ScrollMotion,
    pub clock: Option<std::time::Instant>,
    pub limit: i32,
    pub scroll_track: Option<Box4>,
    /// Where the options of a category scroll.
    pub view: Option<Box4>,
    pub dragging: bool,
    pub serial: u64,
    pub dashboard_pending: bool,
    pub dashboard_web: bool,
    pub dashboard_status: String,
    pub checking: bool,
    pub update_status: String,
    pub update_available: bool,
    pub update_failed: bool,
    pub downloaded: Option<update::Download>,
    pub downloading: bool,
    pub percent: usize,
    pub repair_help: bool,
}
impl Settings {
    pub fn select(&mut self, c: Category) {
        self.category = c;
        self.scroll = 0;
        self.target = 0;
        self.motion.reset(0);
        self.clock = None;
        self.limit = 0;
        self.scroll_track = None;
        self.dragging = false;
        self.dashboard_status.clear();
    }
    pub fn invalidate(&mut self) {
        self.serial = self.serial.wrapping_add(1);
        self.dashboard_pending = false;
        self.checking = false;
        self.downloading = false;
        self.dashboard_web = false;
        self.dragging = false;
        self.scroll_track = None;
        self.target = self.scroll;
        self.motion.reset(self.scroll);
    }
}
pub const ACCENTS: [(&str, u32); 6] = [
    ("Mint", 0x68ead1),
    ("Lilac", 0xb69bff),
    ("Ice", 0x7dcaff),
    ("Amber", 0xffb981),
    ("Rose", 0xff92b8),
    ("Silver", 0xe1e4ed),
];
fn surface() -> u32 {
    style::palette().2
}
fn border() -> u32 {
    style::mix(style::palette().1, FG, 12)
}
fn hot() -> u32 {
    style::mix(surface(), accent(), 12)
}

impl Ui {
    unsafe fn settings_nav(
        &mut self,
        d: &Brush,
        r: Box4,
        name: &str,
        glyph: u32,
        selected: bool,
        act: Act,
    ) {
        let hover = inside(r, self.mouse);
        if selected {
            style::matte(d, r, style::SMALL_CORNER, true);
        } else if hover {
            d.soft_panel(r, 0xff000000 | glass::matte_colour(true, false), 14);
        }
        if selected {
            d.panel([r[0] + 1, r[1] + 10, 3, r[3] - 20], accent(), 4);
        }
        let ink = if selected { accent() } else { FG };
        d.glyph(
            [r[0] + 8, r[1], 32, r[3]],
            glyph,
            if r[3] >= 48 { 21 } else { 17 },
            ink,
        );
        d.label(
            [r[0] + 48, r[1], r[2] - 54, r[3]],
            name,
            if r[3] >= 48 { 20 } else { 16 },
            ink,
            selected,
            false,
        );
        self.hits.push((r, act));
    }
    unsafe fn settings_heading(&self, d: &Brush, x: i32, y: i32, w: i32, title: &str, desc: &str) {
        d.label(
            [x, y, w, 49],
            title,
            if w >= 1900 { 40 } else { 32 },
            FG,
            true,
            false,
        );
        d.label(
            [x, y + 48, w, 28],
            desc,
            if w >= 1900 { 20 } else { 16 },
            DIM,
            false,
            false,
        );
    }
    unsafe fn settings_section(&self, d: &Brush, x: i32, y: i32, w: i32, title: &str) {
        d.label(
            [x, y, w, 32],
            title,
            if w >= 1200 { 21 } else { 18 },
            FG,
            true,
            false,
        );
    }
    #[allow(clippy::too_many_arguments)]
    unsafe fn settings_row(
        &mut self,
        d: &Brush,
        r: Box4,
        title: &str,
        desc: &str,
        action: Act,
        on: Option<bool>,
        label: &str,
    ) {
        let [x, y, w, h] = r;
        let hover = !self.scrolling() && inside(r, self.mouse);
        // Rows form a quiet continuous list rather than independent slabs.
        // The material is reserved for the navigation selection and controls.
        if hover {
            // The row's text sits on the page's left edge; its highlight does not.
            d.soft_panel(
                [x - 12, y, w + 12, h],
                0xff000000
                    | style::mix(
                        glass::matte_colour(false, false),
                        glass::matte_colour(true, true),
                        48,
                    ),
                12,
            );
        }
        d.panel([x, y + h - 1, w - 16, 1], border(), 0);
        let big = h >= 80;
        let reserved = if on.is_some() {
            if big {
                112
            } else {
                92
            }
        } else {
            if big {
                190
            } else {
                160
            }
        };
        let desc_size = if big { 17 } else { 14 };
        let desc_lines = if d.label_width(desc, desc_size, false) > w - reserved - 24 && h >= 74 {
            2
        } else {
            1
        };
        let title_h = if big { 32 } else { 27 };
        let desc_h = (desc_size + 6) * desc_lines;
        let text_top = y + (h - title_h - desc_h) / 2;
        d.label(
            [x, text_top, w - reserved - 24, title_h],
            title,
            if big { 24 } else { 17 },
            FG,
            true,
            false,
        );
        d.paragraph(
            [x, text_top + title_h, w - reserved - 24, desc_h],
            desc,
            desc_size,
            DIM,
        );
        if let Some(on) = on {
            let (sw, sh) = if big { (58, 32) } else { (46, 26) };
            let switch = [x + w - sw - 18, y + (h - sh) / 2, sw, sh];
            d.soft_panel(
                switch,
                0xff000000
                    | if on {
                        accent()
                    } else {
                        style::mix(surface(), FG, 40)
                    },
                sh,
            );
            let knob = sh - 8;
            d.soft_panel(
                [
                    switch[0] + 4 + if on { sw - sh } else { 0 },
                    switch[1] + 4,
                    knob,
                    knob,
                ],
                0xff000000 | if on { BG } else { FG },
                knob,
            );
        } else {
            let (bw, bh) = if big { (164, 44) } else { (142, 36) };
            let button = [x + w - bw - 18, y + (h - bh) / 2, bw, bh];
            style::matte(d, button, style::CONTROL_CORNER, hover);
            let size = if big { 17 } else { 14 };
            let size = if d.label_width(label, size, true) > bw - 12 {
                13
            } else {
                size
            };
            d.label(
                button,
                label,
                size,
                if hover { accent() } else { FG },
                true,
                true,
            );
        }
        self.hits.push(([x - 12, y, w + 12, h], action));
    }
    pub unsafe fn settings_view(&mut self, d: &Brush, width: i32, height: i32) {
        self.settings_state.scroll_track = None;
        let outer = (width / 40).clamp(24, 64);
        let span = width - outer * 2;
        let left = outer;
        let spacious = width >= 2200 && height >= 760;
        let rail = (width / 9).clamp(
            if width < 1100 { 202 } else { 222 },
            if spacious { 288 } else { 248 },
        );
        let mut x = left + rail + 38;
        let w = (span - rail - 52).min(if spacious { 1840 } else { 1240 });
        let top = 80;
        let navstep = if spacious { 52 } else { 40 };
        let split = top + 50 + 5 * navstep;
        let bottom = height - 20;
        // Matte settings canvas: solid, calm, independent of background artwork.
        style::matte_canvas(d, [0, 0, width, height], false);
        style::matte(
            d,
            [left, top, rail, height - top - 20],
            style::CARD_CORNER,
            false,
        );
        self.icon_button(d, [left, 13, 38, 38], 0xe72b, Act::Back);
        d.label([left + 51, 10, 168, 43], "Settings", 23, FG, true, false);
        d.panel([left, 64, span, 1], border(), 0);
        d.panel([left + rail + 13, top, 1, height - top - 20], border(), 0);
        d.label(
            [left + 16, top + 10, rail - 32, 26],
            "Preferences",
            13,
            DIM,
            true,
            false,
        );
        for (i, (category, label, glyph)) in Category::ALL.into_iter().enumerate() {
            self.settings_nav(
                d,
                [
                    left + 8,
                    top + 42 + i as i32 * navstep,
                    rail - 16,
                    navstep - 2,
                ],
                label,
                glyph,
                self.settings_state.category == category,
                Act::SettingsPage(category),
            );
        }
        d.panel([left + 16, split, rail - 32, 1], border(), 0);
        d.label(
            [left + 16, split + 9, rail - 32, 25],
            "Jellyfin",
            13,
            DIM,
            true,
            false,
        );
        self.settings_nav(
            d,
            [left + 8, split + 39, rail - 16, navstep - 2],
            "Server activity",
            0xe716,
            false,
            Act::ServerActivity,
        );
        self.settings_nav(
            d,
            [left + 8, split + 39 + navstep, rail - 16, navstep - 2],
            "Dashboard",
            0xe9d9,
            false,
            Act::Dashboard,
        );
        // Keep Sign out reachable even at the minimum window height.
        self.settings_nav(
            d,
            [left + 8, split + 39 + 2 * navstep, rail - 16, navstep - 2],
            "Sign out",
            0xe8ac,
            false,
            Act::Logout,
        );
        if height > 620 {
            d.label(
                [left + 16, height - 66, rail - 32, 26],
                &format!("Fynvi {}", env!("CARGO_PKG_VERSION")),
                13,
                DIM,
                false,
                false,
            );
            d.label(
                [left + 16, height - 40, rail - 32, 18],
                if self.settings_state.native_active {
                    "Direct2D native renderer"
                } else {
                    "Compatibility renderer"
                },
                12,
                DIM,
                false,
                false,
            );
        }
        if !self.hub.editing.is_empty() {
            self.hits.clear();
            self.settings_editor(d, x, top, w);
            return;
        }
        let (title, desc) = match self.settings_state.category {
            Category::Appearance => (
                "Appearance",
                "Choose colours, arrange Home and adjust motion.",
            ),
            Category::Playback => ("Playback", "Choose how previews and videos behave."),
            Category::Integrations => {
                ("Integrations", "Connect optional services to your library.")
            }
            Category::Server => (
                "Connection",
                "Manage your Jellyfin connection and server access.",
            ),
            Category::Updates => (
                "Updates & help",
                "Keep Fynvi current and troubleshoot your installation.",
            ),
        };
        let description = if self.settings_state.dashboard_pending {
            "Checking administrator permission…"
        } else if !self.settings_state.dashboard_status.is_empty() {
            &self.settings_state.dashboard_status
        } else {
            desc
        };
        self.settings_heading(d, x, top, w, title, description);
        let clip_top = top + 78;
        let saved = d.clip([x - 12, clip_top, w + 12, bottom - clip_top]);
        self.settings_state.view = Some([x - 12, clip_top, w + 12, bottom - clip_top]);
        let start = self.hits.len();
        let mut y = clip_top - self.settings_state.scroll;
        let row = if spacious {
            88
        } else if w >= 900 {
            72
        } else {
            82
        };
        let columns = 1;
        let gap = 16;
        let mut cell = (w - gap * (columns - 1)) / columns;
        let mut col = 0;
        macro_rules! flush {
            () => {
                if col != 0 {
                    y += row;
                    col = 0;
                }
            };
        }
        macro_rules! item {
            ($title:expr,$desc:expr,$act:expr,$on:expr,$label:expr) => {{
                self.settings_row(
                    d,
                    [x + col * (cell + gap), y, cell, row - 8],
                    $title,
                    $desc,
                    $act,
                    $on,
                    $label,
                );
                col += 1;
                if col == columns {
                    y += row;
                    col = 0;
                }
            }};
        }
        macro_rules! toggle {
            ($title:expr,$desc:expr,$act:expr,$on:expr) => {{
                item!($title, $desc, $act, Some($on), "");
            }};
        }
        match self.settings_state.category {
            Category::Appearance => {
                let paired = w >= 1000;
                let tile_h = if spacious { 104 } else { 68 };
                let palette_width = if paired { (w - 24) / 2 } else { w };
                self.settings_section(d, x, y, palette_width, "Theme");
                style::themes(self, d, x, y + 36, palette_width, tile_h);
                let ax = if paired { x + palette_width + 24 } else { x };
                if !paired {
                    y += tile_h + 54;
                }
                self.settings_section(d, ax, y, palette_width, "Accent colour");
                y += 36;
                let step = palette_width / 6;
                for (i, (name, c)) in ACCENTS.into_iter().enumerate() {
                    let r = [ax + i as i32 * step, y, step - 8, tile_h];
                    let selected = accent() == c;
                    let dot = if spacious { 35 } else { 24 };
                    let cx = r[0] + r[2] / 2;
                    let cy = y + if spacious { 32 } else { 19 };
                    if selected || inside(r, self.mouse) {
                        let radius = dot + 10;
                        d.soft_panel(
                            [cx - radius / 2, cy - radius / 2, radius, radius],
                            if selected {
                                0xff000000 | c
                            } else {
                                0xff000000 | hot()
                            },
                            radius,
                        );
                        let inner = radius - 4;
                        d.soft_panel(
                            [cx - inner / 2, cy - inner / 2, inner, inner],
                            0xff000000 | style::palette().1,
                            inner,
                        );
                    }
                    let circle = [cx - dot / 2, cy - dot / 2, dot, dot];
                    d.soft_panel(circle, 0xff000000 | c, dot);
                    if selected {
                        d.glyph(circle, 0xe73e, if spacious { 17 } else { 13 }, 0x10121a);
                    }
                    d.label(
                        [
                            r[0],
                            y + if spacious { 57 } else { 34 },
                            r[2],
                            if spacious { 34 } else { 26 },
                        ],
                        name,
                        if spacious { 18 } else { 13 },
                        if selected { c } else { FG },
                        selected,
                        true,
                    );
                    self.hits.push((r, Act::Accent(i)));
                }
                y += tile_h + 32;
                // Wide screens display two complete preference groups, rather
                // than alternating unrelated rows across a huge grid.
                let two_groups = w >= 1500;
                let group_top = y;
                let origin = x;
                if two_groups {
                    cell = (w - 30) / 2;
                }
                self.settings_section(d, x, y, cell, "Library display");
                y += 36;
                toggle!(
                    "Featured titles",
                    "Show the cinematic spotlight on Home.",
                    Act::Toggle(1),
                    self.prefs[1]
                );
                toggle!(
                    "Large artwork",
                    "Use larger cards throughout the library.",
                    Act::Toggle(2),
                    self.prefs[2]
                );
                toggle!(
                    "Prefer online posters",
                    "Use available TMDB posters without changing Jellyfin.",
                    Act::ConfigToggle("online_posters"),
                    self.hub.enabled("online_posters")
                );
                toggle!(
                    "Ambient lighting",
                    "Use artwork colours on Home and title pages.",
                    Act::ConfigToggle("ambient"),
                    self.hub.enabled("ambient")
                );
                toggle!(
                    "Artwork accents",
                    "Tint detail controls using the poster palette.",
                    Act::ConfigToggle("dynamic_accent"),
                    self.hub.enabled("dynamic_accent")
                );
                flush!();
                y += 14;
                self.settings_section(d, x, y, cell, "Motion & transparency");
                y += 36;
                toggle!(
                    "Smooth scrolling",
                    "Continuous wheel scrolling and subtle hover animation.",
                    Act::Toggle(3),
                    self.prefs[3]
                );
                toggle!(
                    "Reduced motion",
                    "Reduce animations and automatic spotlight rotation.",
                    Act::Reduce,
                    style::reduced()
                );
                toggle!(
                    "Reduced transparency",
                    "Use solid surfaces instead of glass.",
                    Act::Transparency,
                    style::opaque()
                );
                flush!();
                let library_end = y;
                if two_groups {
                    x += cell + 30;
                    y = group_top;
                } else {
                    y += 10;
                }
                self.settings_section(d, x, y, cell, "Personalise Home");
                y += 36;
                item!(
                    "Row order",
                    "Choose the priority of your Home sections.",
                    Act::HomeOrder,
                    None,
                    style::home_order_name(&self.hub.config)
                );
                toggle!(
                    "Continue watching",
                    "Display in-progress titles.",
                    Act::ConfigToggle("home_resume"),
                    self.hub.enabled("home_resume")
                );
                toggle!(
                    "Next up and new episodes",
                    "Display upcoming and newly added episodes.",
                    Act::ConfigToggle("home_episodes"),
                    self.hub.enabled("home_episodes")
                );
                toggle!(
                    "Recently added",
                    "Display recently added titles.",
                    Act::ConfigToggle("home_recent"),
                    self.hub.enabled("home_recent")
                );
                toggle!(
                    "Recommendations and other rows",
                    "Display watchlist, recommendations and library discovery.",
                    Act::ConfigToggle("home_other"),
                    self.hub.enabled("home_other")
                );
                x = origin;
                y = y.max(library_end);
            }
            Category::Playback => {
                self.settings_section(d, x, y, w, "Subtitle preferences");
                y += 36;
                toggle!(
                    "Subtitles by default",
                    "Automatically select a subtitle track when available.",
                    Act::ConfigToggle("subtitles"),
                    self.hub.enabled("subtitles")
                );
                item!(
                    "Subtitle language",
                    "Prefer this language when a matching track exists.",
                    Act::SubtitleLanguage,
                    None,
                    style::subtitle_language(&self.hub.config).0
                );
                flush!();
                y += 10;
                self.settings_section(d, x, y, w, "Previews");
                y += 36;
                toggle!(
                    "Autoplay previews",
                    "Play muted trailers or short clips on Home.",
                    Act::Toggle(4),
                    self.prefs[4]
                );
                toggle!(
                    "Preview labels",
                    "Display the preview type where available.",
                    Act::Toggle(0),
                    self.prefs[0]
                );
                toggle!(
                    "Rotate spotlight",
                    "Advance featured titles automatically when idle.",
                    Act::ConfigToggle("rotate"),
                    self.hub.enabled("rotate")
                );
                flush!();
                y += 10;
                self.settings_section(d, x, y, w, "Player");
                y += 36;
                toggle!(
                    "Autoplay next episode",
                    "Continue to the next episode when playback ends.",
                    Act::ConfigToggle("next"),
                    self.hub.enabled("next")
                );
                toggle!(
                    "Skip intros",
                    "Automatically skip marked intros once per episode.",
                    Act::ConfigToggle("auto_intro"),
                    self.hub.enabled("auto_intro")
                );
                toggle!(
                    "Skip credits",
                    "Jump past marked credits, preserving post-credit scenes.",
                    Act::ConfigToggle("auto_credits"),
                    self.hub.enabled("auto_credits")
                );
                toggle!(
                    "Automatic cinema mode",
                    "Start video playback in fullscreen.",
                    Act::ConfigToggle("auto_cinema"),
                    self.hub.enabled("auto_cinema")
                );
                toggle!(
                    "Remember track languages",
                    "Reuse audio and subtitle choices for each series or film.",
                    Act::ConfigToggle("series_tracks"),
                    self.hub.enabled("series_tracks")
                );
                toggle!(
                    "GPU presentation",
                    "Use accelerated presentation where supported.",
                    Act::ConfigToggle("gpu"),
                    self.hub.enabled("gpu")
                );
                toggle!(
                    "Controller input",
                    "Allow compatible game controllers to navigate.",
                    Act::ConfigToggle("controller"),
                    self.hub.enabled("controller")
                );
            }
            Category::Integrations => {
                self.settings_section(d, x, y, w, "Connected services");
                y += 36;
                let seerr = txt(&self.hub.config, "seerr").to_string();
                item!(
                    "Seerr",
                    if seerr.is_empty() {
                        "Not configured — request movies and shows."
                    } else {
                        &seerr
                    },
                    Act::EditSetting("seerr"),
                    None,
                    "Configure"
                );
                item!(
                    "Seerr API key",
                    "For discovery and requests. Stored encrypted per profile.",
                    Act::EditSetting("seerr_key"),
                    None,
                    "Set key"
                );
                flush!();
                y += 12;
                self.settings_section(d, x, y, w, "Trakt");
                y += 36;
                item!(
                    "Client ID",
                    "Use your own Trakt app ID.",
                    Act::EditSetting("trakt_id"),
                    None,
                    "Configure"
                );
                item!(
                    "App secret",
                    "Optional for clients that require it.",
                    Act::EditSetting("trakt_secret"),
                    None,
                    "Configure"
                );
                let link = self.hub.services.link.clone();
                item!(
                    "Link account",
                    if link.is_empty() {
                        "Get a device code and approve it on Trakt."
                    } else {
                        &link
                    },
                    Act::Service("connect", Value::Null),
                    None,
                    "Connect"
                );
                item!(
                    "Disconnect",
                    "Remove the local Trakt session.",
                    Act::Service("disconnect", Value::Null),
                    None,
                    "Unlink"
                );
                toggle!(
                    "Scrobble playback",
                    "Share play, pause and watched progress with Trakt.",
                    Act::ConfigToggle("trakt_sync"),
                    self.hub.enabled("trakt_sync")
                );
                flush!();
                y += 12;
                self.settings_section(d, x, y, w, "Playback activity");
                y += 36;
                toggle!(
                    "Discord Rich Presence",
                    "Share the title and pause state with the Discord desktop app.",
                    Act::ConfigToggle("discord"),
                    self.hub.enabled("discord")
                );
                toggle!(
                    "Private activity",
                    "Show only Fynvi and playback state in Discord.",
                    Act::ConfigToggle("discord_private"),
                    self.hub.enabled("discord_private")
                );
                toggle!(
                    "Discord artwork",
                    "Look up public posters via your configured Seerr server.",
                    Act::ConfigToggle("discord_art"),
                    self.hub.enabled("discord_art")
                );
                toggle!(
                    "Windows media controls",
                    "Show titles and artwork in Windows, including the lock screen.",
                    Act::ConfigToggle("windows_media"),
                    self.hub.enabled("windows_media")
                );
            }
            Category::Server => {
                let base = self
                    .api
                    .as_ref()
                    .map(|a| a.base.clone())
                    .unwrap_or_default();
                self.settings_section(d, x, y, w, "Current server");
                y += 36;
                d.panel([x, y, w, 80], surface(), 16);
                d.panel([x + 18, y + 18, 10, 10], accent(), 10);
                d.label(
                    [x + 38, y + 8, w - 56, 28],
                    "Signed in to Jellyfin",
                    17,
                    FG,
                    true,
                    false,
                );
                d.label([x + 18, y + 40, w - 36, 30], &base, 15, DIM, false, false);
                y += 94;
                toggle!(
                    "Windows system proxy",
                    "Use Windows proxy settings for Jellyfin API requests.",
                    Act::ToggleProxy,
                    self.hub.config["system_proxy"] == true
                );
                item!(
                    "Jellyfin Web",
                    "Open the server's web interface inside Fynvi.",
                    Act::WebHome,
                    None,
                    "Open"
                );
                item!(
                    "Server activity",
                    "View active playback and streaming methods.",
                    Act::ServerActivity,
                    None,
                    "Open"
                );
                item!(
                    "Jellyfin dashboard",
                    "Administrator access is checked before opening.",
                    Act::Dashboard,
                    None,
                    if self.settings_state.dashboard_pending {
                        "Checking…"
                    } else {
                        "Open"
                    }
                );
                flush!();
                if !self.settings_state.dashboard_status.is_empty() {
                    d.label(
                        [x, y, w, 32],
                        &self.settings_state.dashboard_status,
                        14,
                        ALERT,
                        false,
                        false,
                    );
                    y += 36;
                }
            }
            Category::Updates => {
                self.settings_section(d, x, y, w, "Software update");
                y += 36;
                let current = format!("Fynvi {}", env!("CARGO_PKG_VERSION"));
                let status = if self.settings_state.checking {
                    if self.settings_state.downloading {
                        format!(
                            "Downloading · {}%   /   SHA-256 verification follows",
                            self.settings_state.percent
                        )
                    } else {
                        "Checking GitHub for updates…".to_string()
                    }
                } else if self.settings_state.update_status.is_empty() {
                    if self.hub.enabled("preview_updates") {
                        "Check GitHub for stable and preview releases."
                    } else {
                        "Check the official stable GitHub release."
                    }
                    .into()
                } else {
                    self.settings_state.update_status.clone()
                };
                item!(
                    &current,
                    &status,
                    Act::CheckUpdate,
                    None,
                    if self.settings_state.checking {
                        "Checking…"
                    } else if self.settings_state.update_failed
                        && !self.settings_state.update_available
                    {
                        "Try again"
                    } else {
                        "Check now"
                    }
                );
                if self.settings_state.downloading {
                    flush!();
                    d.panel([x, y, w, 4], border(), 4);
                    d.panel(
                        [
                            x,
                            y,
                            (w * self.settings_state.percent as i32 / 100).max(1),
                            4,
                        ],
                        accent(),
                        4,
                    );
                    y += 14;
                }
                if self.settings_state.update_available {
                    item!("Windows installer","Checked against GitHub’s SHA-256. Windows may warn about the unsigned publisher.",Act::DownloadUpdate,None,if self.settings_state.downloaded.is_some(){"Install"}else if self.settings_state.downloading{"Downloading…"}else if self.settings_state.update_failed{"Try again"}else{"Download"});
                    item!(
                        "New version available",
                        "Open the official release page in your browser.",
                        Act::ReleasePage,
                        None,
                        "View release"
                    );
                }
                toggle!(
                    "Preview releases",
                    "Also offer betas, which may be less reliable. Turning this off keeps the installed version.",
                    Act::ConfigToggle("preview_updates"),
                    self.hub.enabled("preview_updates")
                );
                let folder = txt(&self.hub.config, "updates").to_string();
                item!(
                    "Trusted update folder",
                    if folder.is_empty() {
                        "Optional signed local release source (advanced)."
                    } else {
                        &folder
                    },
                    Act::EditSetting("updates"),
                    None,
                    "Configure"
                );
                flush!();
                y += 10;
                self.settings_section(d, x, y, w, "Installation & diagnostics");
                y += 36;
                item!(
                    "Repair installation",
                    "Reinstall missing playback and WebView2 components.",
                    Act::Repair,
                    None,
                    "Instructions"
                );
                if self.settings_state.repair_help {
                    flush!();
                    d.panel([x, y, w, 76], surface(), 14);
                    d.label([x+16,y+6,w-32,60],"Rerun the same Fynvi installer. Your settings and Jellyfin session are retained.",15,DIM,false,false);
                    y += 84;
                }
                item!(
                    "Export diagnostics",
                    "Save local, privacy-safe event codes for support.",
                    Act::Diagnostics,
                    None,
                    "Export"
                );
                item!(
                    "Refresh library",
                    "Reload the current page from Jellyfin.",
                    Act::Reload,
                    None,
                    "Refresh"
                );
                flush!();
                y += 12;
                self.settings_section(d, x, y, w, "Artwork credits");
                y += 36;
                d.label([x, y, w, 74], "Poster artwork supplied by The Movie Database (TMDB). This product uses the TMDB API but is not endorsed or certified by TMDB.", 15, DIM, false, false);
                y += 82;
            }
        }
        flush!();
        let _ = col;
        d.unclip(saved);
        // Don't allow clipped controls to consume clicks in the fixed header.
        let mut items = self.hits.split_off(start);
        items.retain_mut(|(r, _)| {
            let lower = (r[1] + r[3]).min(bottom);
            r[1] = r[1].max(clip_top);
            r[3] = (lower - r[1]).max(0);
            r[3] > 0
        });
        self.hits.extend(items);
        self.settings_state.limit = (y + self.settings_state.scroll - bottom).max(0);
        if self.settings_state.scroll > self.settings_state.limit {
            self.settings_state.scroll = self.settings_state.limit;
            self.settings_state.motion.reset(self.settings_state.scroll);
        }
        self.settings_state.target = self
            .settings_state
            .target
            .clamp(0, self.settings_state.limit);
        if self.settings_state.limit > 0 {
            let view = bottom - clip_top;
            let thumb = (view * view / (view + self.settings_state.limit)).max(26);
            let ty =
                clip_top + (view - thumb) * self.settings_state.scroll / self.settings_state.limit;
            d.panel([x + w + 6, clip_top, 4, view], border(), 4);
            d.panel([x + w + 6, ty, 4, thumb], style::mix(surface(), FG, 40), 4);
            self.settings_state.scroll_track = Some([x + w + 2, clip_top, 12, view]);
        }
    }
    pub fn settings_drag(&mut self, y: i32) {
        if let Some([_, top, _, height]) = self.settings_state.scroll_track {
            let limit = self.settings_state.limit;
            let thumb = (height * height / (height + limit)).max(26);
            self.settings_state.scroll =
                ((y - top - thumb / 2) * limit / (height - thumb).max(1)).clamp(0, limit);
            self.settings_state.target = self.settings_state.scroll;
            self.settings_state.motion.reset(self.settings_state.scroll);
            self.key_focus = None;
        }
    }
    unsafe fn settings_editor(&mut self, d: &Brush, x: i32, y: i32, w: i32) {
        let (title,description,hint)=match self.hub.editing.as_str(){
            "trakt_id"=>("Trakt client ID","Create a personal application at trakt.tv/oauth/applications. Changing ID unlinks Trakt.","Client ID"),
"trakt_secret"=>("Trakt app secret","Only for your own app if required. Stored encrypted for this profile.","Leave blank to clear"),
"seerr_key"=>("Seerr API key","Use a trusted HTTPS server. Your API key can grant administrator access.","Leave blank to remove the key"),
"seerr"=>("Seerr server","Enter the root URL of your Seerr instance.","https://seerr.example.org"),
            _=>("Trusted update folder","Enter an absolute folder path for publisher-signed releases. Leave blank to disable.","C:\\Fynvi\\Releases"),
        };
        self.settings_heading(d, x, y, w, title, description);
        style::matte(d, [x, y + 96, w, 190], style::CARD_CORNER, false);
        d.label([x + 18, y + 106, w - 36, 27], hint, 14, DIM, false, false);
        d.panel([x + 18, y + 140, w - 36, 48], TRACK, 12);
        d.panel([x + 19, y + 141, w - 38, 46], PANEL, 10);
        scale::place(
            self.edits[0],
            null_mut(),
            x + 30,
            y + 152,
            w - 60,
            24,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if IsWindowVisible(self.edits[0]) == 0 {
            ShowWindow(self.edits[0], SW_SHOW);
        }
        self.button(
            d,
            [x + 18, y + 205, 120, 42],
            "Save",
            Act::EditDone(true),
            true,
        );
        self.button(
            d,
            [x + 148, y + 205, 120, 42],
            "Cancel",
            Act::EditDone(false),
            false,
        );
        d.label(
            [x + 18, y + 253, w - 36, 26],
            &self.status,
            14,
            ALERT,
            false,
            false,
        );
    }
    pub unsafe fn open_settings_dashboard(&mut self) {
        if self.settings_state.dashboard_pending {
            return;
        }
        if let Some(api) = self.api.clone() {
            self.settings_state.dashboard_pending = true;
            self.settings_state.dashboard_status.clear();
            let serial = self.settings_state.serial;
            let tx = self.tx.clone();
            thread::spawn(move || {
                let permission = api.get("/Users/Me").and_then(|v| {
                    v["Policy"]["IsAdministrator"]
                        .as_bool()
                        .ok_or("Could not verify administrator permission.".into())
                });
                let _ = tx.send(Msg::DashboardAccess(serial, permission));
            });
        }
    }
    pub unsafe fn settings_action(&mut self, act: &Act) -> bool {
        if !self.hub.editing.is_empty() {
            if let Act::EditDone(ok) = act {
                self.status.clear();
                self.hub_action(Act::EditDone(*ok));
                if *ok && self.hub.editing.is_empty() {
                    self.hub.fx.toast("Settings saved");
                }
            } else if matches!(act, Act::Back) {
                self.hub_action(Act::EditDone(false));
            }
            return true;
        }
        match *act {
            Act::SettingsPage(c) => {
                if c != self.settings_state.category && !style::reduced() {
                    self.hub.fx.transition = Some(std::time::Instant::now());
                }
                self.settings_state.invalidate();
                self.settings_state.dashboard_status.clear();
                self.settings_state.select(c);
                self.status.clear();
            }
            Act::Dashboard => self.open_settings_dashboard(),
            Act::Accent(i) => {
                self.hub.config["colour"] = json!(i);
                style::apply(&self.hub.config);
                self.hub.save();
            }
            Act::Transparency => {
                self.hub.config["opaque"] = json!(!style::opaque());
                style::apply(&self.hub.config);
                self.hub.save();
            }
            Act::HomeOrder | Act::SubtitleLanguage => {
                let order = matches!(act, Act::HomeOrder);
                let (key, names) = if order {
                    ("home_order", style::HOME_ORDERS.to_vec())
                } else {
                    let names = style::SUB_LANGS.iter().map(|l| l.0).collect();
                    ("subtitle_language", names)
                };
                let now = num(&self.hub.config, key).rem_euclid(names.len() as i64);
                // Open beside the setting, however it was chosen.
                self.focus.anchor = self
                    .hits
                    .iter()
                    .find(|(_, a)| match a {
                        Act::HomeOrder => order,
                        Act::SubtitleLanguage => !order,
                        _ => false,
                    })
                    .map(|(r, _)| *r);
                self.choices(
                    (0..)
                        .zip(names)
                        .map(|(i, name)| (name.to_owned(), Act::Choose(key, i)))
                        .collect(),
                );
                self.focus.anchor = None;
                self.select_choice(now as usize);
            }
            Act::Choose(key, i) => {
                if key == "subtitle_language" {
                    self.hub.config["subtitle_memory"] = Value::Null;
                }
                self.hub.config[key] = json!(i);
                self.hub.save();
            }
            Act::ConfigToggle(key) => {
                self.hub.config[key] = json!(!self.hub.enabled(key));
                if key == "preview_updates" {
                    // Results from the other channel no longer apply.
                    let s = &mut self.settings_state;
                    s.invalidate();
                    s.update_available = false;
                    s.update_failed = false;
                    s.downloaded = None;
                    s.update_status.clear();
                }
                if let Some(d) = self.deck.as_mut() {
                    if key == "windows_media" && !self.hub.enabled(key) {
                        d.controls.transport = None;
                    }
                    if key == "trakt_sync" && !self.hub.enabled(key) {
                        d.controls.trakt = None;
                    }
                }
                if matches!(key, "discord" | "discord_private" | "discord_art") {
                    if let Some(d) = self.deck.as_mut() {
                        d.sync_presence(&self.hub);
                    }
                }
                self.hub.save();
            }
            Act::EditSetting(key) => {
                self.settings_state.invalidate();
                self.status.clear();
                self.hub.editing = key.into();
                SetWindowTextW(self.edits[0], w("").as_ptr());
                SendMessageW(
                    self.edits[0],
                    0xcc,
                    if matches!(key, "seerr_key" | "trakt_secret") {
                        0x2022
                    } else {
                        0
                    },
                    0,
                );
                let hint = match key {
                    "seerr_key" | "trakt_id" | "trakt_secret" => "Paste a new value",
                    "seerr" => "https://seerr.example.org",
                    _ => "Absolute folder path",
                };
                SendMessageW(self.edits[0], 0x1501, 1, w(hint).as_ptr() as _);
                SetWindowTextW(self.edits[0], w(txt(&self.hub.config, key)).as_ptr());
                ShowWindow(self.edits[0], SW_SHOW);
                SetFocus(self.edits[0]);
                SendMessageW(self.edits[0], 0xb1, 0, -1);
            }
            Act::CheckUpdate => {
                if update::manual() {
                    self.settings_state.update_status = update::MANUAL.into();
                    self.settings_state.checking = false;
                    return true;
                }
                if !self.settings_state.checking {
                    self.settings_state.checking = true;
                    self.settings_state.update_available = false;
                    self.settings_state.update_failed = false;
                    self.settings_state.downloaded = None;
                    self.settings_state.downloading = false;
                    let serial = self.settings_state.serial;
                    let tx = self.tx.clone();
                    let preview = self.hub.enabled("preview_updates");
                    thread::spawn(move || {
                        let _ = tx.send(Msg::PublicUpdate(serial, update::public_status(preview)));
                    });
                }
            }
            Act::DownloadUpdate
                if !self.settings_state.checking && self.settings_state.update_available =>
            {
                if self.settings_state.downloaded.is_some() {
                    self.hub.ctx.popup = Some(context::Popup::Sheet(context::Sheet::new(
                        "Install update",
                        "Fynvi closes and the verified installer opens. Select Launch Fynvi at the end to start it again.",
                        vec![("Close and install", Some(Act::InstallUpdate)), ("Not now", None)],
                    )));
                } else {
                    self.settings_state.percent = 0;
                    self.settings_state.downloading = true;
                    self.settings_state.update_failed = false;
                    self.settings_state.checking = true;
                    let serial = self.settings_state.serial;
                    let tx = self.tx.clone();
                    let preview = self.hub.enabled("preview_updates");
                    thread::spawn(move || {
                        let _ = tx.send(Msg::Downloaded(
                            serial,
                            update::download(preview, |n, total| {
                                let _ = tx.send(Msg::Progress(
                                    serial,
                                    n.saturating_mul(100) / total.max(1),
                                ));
                            }),
                        ));
                    });
                }
            }
            Act::InstallUpdate => {
                let Some(ref installer) = self.settings_state.downloaded else {
                    return true;
                };
                if self.deck.is_some() {
                    self.hub.fx.toast("Close playback before installing");
                    return true;
                }
                match installer.install() {
                    Ok(()) => {
                        PostMessageW(GetParent(self.edits[0]), WM_CLOSE, 0, 0);
                        self.settings_state.update_status = "Setup opened.".into();
                    }
                    Err((reason, keep)) => {
                        self.settings_state.update_status = reason.into();
                        if !keep {
                            self.settings_state.update_failed = true;
                            self.settings_state.downloaded = None;
                        }
                    }
                }
            }
            Act::DownloadUpdate => {}
            Act::ReleasePage => update::open_release(self.hub.enabled("preview_updates")),
            Act::Repair => {
                self.settings_state.repair_help = !self.settings_state.repair_help;
            }
            Act::Diagnostics => match crate::diagnostics::export() {
                Ok(path) => {
                    self.hub.fx.toast("Diagnostics exported");
                    let _ = windows::Win32::UI::Shell::ShellExecuteW(
                        None,
                        windows::core::w!("open"),
                        windows::core::PCWSTR(w(&path.to_string_lossy()).as_ptr()),
                        windows::core::PCWSTR::null(),
                        windows::core::PCWSTR::null(),
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    );
                }
                Err(_) => self.hub.fx.toast("Could not export diagnostics"),
            },
            _ => return false,
        }
        true
    }
    pub fn settings_update_result(&mut self, serial: u64, result: Res<(String, bool)>) {
        if serial != self.settings_state.serial || !self.settings_state.checking {
            return;
        }
        self.settings_state.checking = false;
        match result {
            Ok((tag, newer)) => {
                self.settings_state.update_available = newer;
                self.settings_state.update_status = if newer {
                    format!("{tag} is available.")
                } else {
                    "You’re up to date.".into()
                };
            }
            Err(reason) => {
                self.settings_state.update_failed = true;
                self.settings_state.update_status = reason;
            }
        }
    }
    pub unsafe fn dashboard_result(&mut self, serial: u64, result: Res<bool>) {
        if serial != self.settings_state.serial
            || !self.settings_state.dashboard_pending
            || !self.settings
            || self.activity.open
        {
            return;
        }
        self.settings_state.dashboard_pending = false;
        match result {
            Ok(true) => {
                if let Some(api) = &self.api {
                    let parent = GetParent(self.edits[0]);
                    let mut r = RECT::default();
                    scale::client(parent, &mut r);
                    self.preview.clear();
                    self.hub.seerr = false;
                    self.web_home = web::Web::open(
                        parent,
                        &activity::dashboard_url(&api.base),
                        [0, 46, r.right, r.bottom - 46],
                        false,
                    );
                    self.settings_state.dashboard_web = self.web_home.is_some();
                    if !self.settings_state.dashboard_web {
                        self.settings_state.dashboard_status = WEB_MISSING.into();
                    }
                }
            }
            Ok(false) => {
                self.settings_state.dashboard_status =
                    "Dashboard requires a Jellyfin administrator account.".into()
            }
            Err(_) => {
                self.settings_state.dashboard_status =
                    "Could not verify permissions. Check your connection and retry.".into()
            }
        }
    }
}
