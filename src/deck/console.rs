use super::*;
#[derive(Clone)]
pub struct Track {
    audio: bool,
    id: i64,
    name: String,
    description: String,
    language: String,
}
impl Track {
    pub fn new(
        audio: bool,
        id: i64,
        lang: &str,
        title: &str,
        codec: &str,
        channels: &str,
        forced: bool,
    ) -> Self {
        let language = match lang.to_ascii_lowercase().as_str() {
            "en" | "eng" => "English",
            "de" | "ger" | "deu" => "German",
            "es" | "spa" => "Spanish",
            "fr" | "fre" | "fra" => "French",
            "ita" | "it" => "Italian",
            "ja" | "jpn" => "Japanese",
            "ko" | "kor" => "Korean",
            "pt" | "por" => "Portuguese",
            "hi" | "hin" => "Hindi",
            "ar" | "ara" => "Arabic",
            "zh" | "chi" | "zho" => "Chinese",
            "nl" | "nld" | "dut" => "Dutch",
            "ru" | "rus" => "Russian",
            "pl" | "pol" => "Polish",
            "sv" | "swe" => "Swedish",
            "da" | "dan" => "Danish",
            "fi" | "fin" => "Finnish",
            "no" | "nor" => "Norwegian",
            "und" | "" => "",
            _ => lang,
        };
        let title = title.trim();
        let name = if !language.is_empty() {
            language.to_owned()
        } else if !title.is_empty() {
            title.to_owned()
        } else {
            format!("Track {id}")
        };
        let mut tags = vec![];
        if forced {
            tags.push("Forced".to_owned())
        }
        if !audio || !channels.is_empty() {
            let layout = match channels {
                "1" => "Mono",
                "2" => "Stereo",
                "6" => "5.1",
                "8" => "7.1",
                _ => "",
            };
            if audio && !layout.is_empty() {
                tags.push(layout.to_owned())
            }
        }
        if !codec.is_empty() {
            tags.push(match codec {
                "subrip" => "SRT".into(),
                "hdmv_pgs_subtitle" => "PGS".into(),
                "eac3" => "Dolby Digital Plus".into(),
                "ac3" => "Dolby Digital".into(),
                _ => codec.to_uppercase(),
            })
        }
        if !title.is_empty() && !name.eq_ignore_ascii_case(title) {
            tags.push(title.into());
        }
        if tags.is_empty() {
            tags.push(format!("Track {id}"))
        }
        Self {
            audio,
            id,
            name,
            description: tags.join("   ·   "),
            language: lang.to_ascii_lowercase(),
        }
    }
}
pub struct Console {
    pub level: i32,
    pub drag: u8,
    pub panel: Option<bool>,
    tools: bool,
    pub(super) muted: bool,
    aid: i64,
    sid: i64,
    cursor: usize,
    offset: usize,
    pub(super) overlay: HWND,
    pub(super) glass: HWND,
    layered: bool,
    presented: Option<(i32, u64)>,
    pub(super) bar_rect: Box4,
    sheet_rect: Box4,
    sheet_presented: Option<u64>,
    #[cfg(test)]
    presents: usize,
    bar: Option<window::Surface>,
    sheet: Option<window::Surface>,
    pub(super) keyboard: bool,
    pub(super) updates: Option<Sender<Msg>>,
}
impl Default for Console {
    fn default() -> Self {
        Self {
            level: 100,
            drag: 0,
            panel: None,
            tools: false,
            muted: false,
            aid: 0,
            sid: 0,
            cursor: 0,
            offset: 0,
            overlay: null_mut(),
            glass: null_mut(),
            layered: true,
            presented: None,
            bar_rect: [0; 4],
            sheet_rect: [0; 4],
            sheet_presented: None,
            #[cfg(test)]
            presents: 0,
            bar: None,
            sheet: None,
            keyboard: false,
            updates: None,
        }
    }
}
impl Console {
    pub(super) fn with_updates(updates: Sender<Msg>) -> Self {
        let mut c = Self::default();
        c.updates = Some(updates);
        c
    }
}
impl Drop for Console {
    fn drop(&mut self) {
        unsafe {
            if !self.glass.is_null() {
                DestroyWindow(self.glass);
            }
            if !self.overlay.is_null() {
                DestroyWindow(self.overlay);
            }
        }
    }
}
pub(super) unsafe extern "system" fn pane_proc(h: HWND, m: u32, p: usize, l: isize) -> isize {
    match m {
        WM_NCHITTEST => HTTRANSPARENT as isize,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let mem = GetWindowLongPtrW(h, GWLP_USERDATA) as HDC;
            if !mem.is_null() {
                let mut r = RECT::default();
                scale::client(h, &mut r);
                scale::blit(dc, 0, 0, r.right, r.bottom, mem, 0, 0, SRCCOPY);
            }
            EndPaint(h, &ps);
            0
        }
        _ => DefWindowProcW(h, m, p, l),
    }
}
pub(super) const AUDIO: usize = 1001;
pub(super) const SUB: usize = 1002;
unsafe fn frame_hash(surface: &mut window::Surface, a: i32, b: i32) -> u64 {
    GdiFlush();
    let mut hash = 0xcbf29ce484222325u64;
    for y in 0..scale::px(b) {
        for pixel in surface.row(y, scale::px(a)) {
            hash = (hash ^ (*pixel & 0xffffff) as u64).wrapping_mul(0x100000001b3);
        }
    }
    hash
}
fn hover_target(width: i32, p: (i32, i32)) -> (usize, i32) {
    let l = layout(width);
    if inside(l.seek, p) {
        return (1, p.0);
    }
    if inside(l.volume, p) {
        return (2, 0);
    }
    if let Some((_, key)) = l.buttons.iter().find(|(r, _)| inside(*r, p)) {
        return (*key, 0);
    }
    (0, 0)
}
impl Deck {
    pub(super) fn console_hover_changed(&self, old: (i32, i32), new: (i32, i32)) -> bool {
        let local = |p: (i32, i32)| (p.0 - console_x(self.size.0), p.1 - self.size.1);
        hover_target(console_width(self.size.0), local(old))
            != hover_target(console_width(self.size.0), local(new))
    }
}
struct Layout {
    volume: Box4,
    seek: Box4,
    buttons: Vec<(Box4, usize)>,
    center: i32,
}
pub(super) fn console_width(w: i32) -> i32 {
    (w - 24).max(344).min(w).min(1320)
}
pub(super) fn console_x(w: i32) -> i32 {
    (w - console_width(w)) / 2
}
pub(super) const GLASS_GAP: i32 = 14;
fn layout(a: i32) -> Layout {
    let mini = a < 880;
    let center = if mini {
        92
    } else {
        (a / 2).min(a - 232 - (a / 9).clamp(88, 165) - 52 - 145)
    };
    let mut buttons = vec![([center - 25, 33, 50, 50], 32)];
    if mini {
        buttons.push(([12, 36, 44, 44], 81));
    }
    if !mini {
        buttons.extend([
            ([center - 85, 36, 44, 44], 37),
            ([center + 41, 36, 44, 44], 39),
        ]);
    }
    let mut right = a - 12;
    for key in [(70), (80), (SUB), (AUDIO), (73)] {
        if mini && (key == 70 || key == 73) {
            continue;
        }
        right -= if mini { 37 } else { 44 };
        buttons.push(([right, 36, if mini { 36 } else { 42 }, 44], key));
    }
    let span = if mini {
        (right - 178).clamp(40, 116)
    } else {
        (a / 9).clamp(88, 165)
    };
    let volume = [right - span - if mini { 10 } else { 52 }, 37, span, 42];
    buttons.push(([volume[0] - 42, 36, 38, 44], 77));
    Layout {
        volume,
        seek: [20, 0, a - 40, 29],
        buttons,
        center,
    }
}
fn fraction(x: i32, r: Box4) -> f64 {
    ((x - r[0]) as f64 / r[2].max(1) as f64).clamp(0., 1.)
}
impl Deck {
    pub fn sync(&mut self, level: i32, mute: bool, aid: i64, sid: i64) {
        if self.console.drag != 1 {
            self.console.level = level;
            self.console.muted = mute;
        }
        self.console.aid = aid;
        self.console.sid = sid;
    }
    pub(super) fn set_volume(&mut self, v: i32) {
        self.console.level = v;
        let _ = self.tx.send(format!("set volume {v}"));
        if self.console.muted && v > 0 {
            self.console.muted = false;
            let _ = self.tx.send("set mute no".into());
        }
    }
    pub(super) fn slide(&mut self, x: i32) {
        let n = (fraction(
            x - console_x(self.size.0),
            layout(console_width(self.size.0)).volume,
        ) * 100.)
            .round() as i32;
        if n != self.console.level || self.console.muted {
            self.set_volume(n);
        }
    }
    pub(super) fn tools(&mut self) {
        self.console.tools = true;
        self.console.panel = Some(false);
        self.console.cursor = 0;
        self.console.offset = 0;
        self.console.keyboard = false;
    }
    pub(super) fn rate(&self) -> f64 {
        [1., 1.25, 1.5, 1.75, 2., 0.5, 0.75][self.controls.rate]
    }
    fn choices(&self, audio: bool) -> Vec<Track> {
        if self.console.tools {
            let row = |name: String, description: String| Track {
                audio: false,
                id: -500,
                name,
                description,
                language: String::new(),
            };
            let sleep = self.controls.sleep.map_or("Off".into(), |t| {
                format!(
                    "{} min",
                    t.saturating_duration_since(std::time::Instant::now())
                        .as_secs()
                        .div_ceil(60)
                )
            });
            let mut v = vec![
                row(
                    format!("Speed     {}×", self.rate()),
                    "Cycle playback speed".into(),
                ),
                row(
                    format!(
                        "Subtitles earlier    {:+.1} s",
                        self.controls.delay as f32 / 10.
                    ),
                    "Move back by 0.1 seconds".into(),
                ),
                row(
                    "Subtitles later".into(),
                    "Move forward by 0.1 seconds".into(),
                ),
                row(
                    "Reset timing".into(),
                    "Normal speed and subtitle sync".into(),
                ),
                row(
                    format!("Sleep timer     {sleep}"),
                    "Pause after 15, 30, 45, 60 min or off".into(),
                ),
            ];
            v.extend(self.controls.chapters.iter().map(|(time, label)| {
                row(label.clone(), format!("Chapter   ·   {}", clock(*time)))
            }));
            return v;
        }
        let mut rows = vec![];
        if !audio {
            rows.push(Track {
                audio,
                id: 0,
                name: "Off".into(),
                description: "Hide subtitles".into(),
                language: String::new(),
            });
        }
        rows.extend(
            self.controls
                .tracks
                .iter()
                .filter(|t| t.audio == audio)
                .cloned(),
        );
        rows
    }
    fn active(&self, audio: bool) -> i64 {
        if audio {
            self.console.aid
        } else {
            self.console.sid
        }
    }
    fn geometry(&self) -> (Box4, usize, i32) {
        let (a, b) = self.size;
        let width = (a - 24).clamp(220, 390);
        let row = if b < 320 { 44 } else { 57 };
        let max = ((b - 104) / row).clamp(1, 7) as usize;
        let len = self.choices(self.console.panel.unwrap_or(false)).len();
        let rows = max.min(len.max(1));
        let height = 84 + rows as i32 * row;
        (
            [
                a - console_x(a) - width,
                (b - height - 8).max(0),
                width,
                height,
            ],
            rows,
            row,
        )
    }
    fn open_panel(&mut self, audio: bool) {
        self.console.tools = false;
        self.console.panel = Some(audio);
        self.console.keyboard = false;
        let rows = self.choices(audio);
        let idx = rows
            .iter()
            .position(|r| r.id == self.active(audio))
            .unwrap_or(0);
        self.console.cursor = idx;
        self.console.offset = idx
            .saturating_sub(self.geometry().1 / 2)
            .min(rows.len().saturating_sub(self.geometry().1));
    }
    fn choose(&mut self, i: usize) {
        if self.console.tools && self.console.panel.is_some() {
            match i {
                0 => self.controls.rate = (self.controls.rate + 1) % 7,
                1 => self.controls.delay = (self.controls.delay - 1).max(-300),
                2 => self.controls.delay = (self.controls.delay + 1).min(300),
                3 => {
                    self.controls.rate = 0;
                    self.controls.delay = 0;
                }
                4 => {
                    let now = std::time::Instant::now();
                    let remaining = self
                        .controls
                        .sleep
                        .map_or(0, |t| t.saturating_duration_since(now).as_secs());
                    self.controls.sleep = match remaining {
                        0 => Some(900),
                        1..=900 => Some(1800),
                        901..=1800 => Some(2700),
                        1801..=2700 => Some(3600),
                        _ => None,
                    }
                    .map(|s| now + std::time::Duration::from_secs(s));
                    return;
                }
                _ => {
                    if let Some((t, _)) = self.controls.chapters.get(i - 5) {
                        let _ = self.tx.send(format!("seek {} absolute", *t as f64 / 1e7));
                        self.console.panel = None;
                    }
                    return;
                }
            }
            if i == 0 || i == 3 {
                let _ = self.tx.send(format!("set speed {}", self.rate()));
            }
            if i != 0 {
                let _ = self.tx.send(format!(
                    "set sub-delay {:.1}",
                    self.controls.delay as f64 / 10.
                ));
            }
            return;
        }
        let Some(audio) = self.console.panel else {
            return;
        };
        if let Some(track) = self.choices(audio).get(i) {
            if !audio && track.id == 0 {
                if let Some(tx) = &self.console.updates {
                    let _ = tx.send(Msg::TrackChoice(false, "off".into()));
                }
            }
            if track.id > 0
                && !track.language.is_empty()
                && track.language.len() <= 8
                && track
                    .language
                    .chars()
                    .all(|c| c.is_ascii_alphabetic() || c == '-')
            {
                if let Some(tx) = &self.console.updates {
                    let _ = tx.send(Msg::TrackChoice(audio, track.language.clone()));
                }
            }
            let _ = self.tx.send(format!(
                "set {} {}",
                if audio { "aid" } else { "sid" },
                if track.id == 0 {
                    "no".into()
                } else {
                    track.id.to_string()
                }
            ));
            self.console.panel = None;
        }
    }
    pub(super) fn handle_panel(&mut self, k: usize) -> bool {
        let Some(audio) = self.console.panel else {
            return false;
        };
        match k {
            27 | 8 | 84 => self.console.panel = None,
            37 | 39 => self.open_panel(k == 37),
            13 | 32 => self.choose(self.console.cursor),
            38 | 40 => {
                let max = self.choices(audio).len().saturating_sub(1);
                let rows = self.geometry().1;
                self.console.keyboard = true;
                let i = if k == 38 {
                    self.console.cursor.saturating_sub(1)
                } else {
                    (self.console.cursor + 1).min(max)
                };
                self.console.cursor = i;
                self.console.offset = self.console.offset.min(i).max((i + 1).saturating_sub(rows));
            }
            _ => {
                self.console.panel = None;
                return false;
            }
        }
        true
    }
    pub unsafe fn wheel(&mut self, delta: i16) {
        if let Some(audio) = self.console.panel {
            let max = self.choices(audio).len().saturating_sub(self.geometry().1);
            self.console.offset = if delta > 0 {
                self.console.offset.saturating_sub(1)
            } else {
                (self.console.offset + 1).min(max)
            };
            self.console.keyboard = false;
            self.motion();
        } else {
            self.key(if delta > 0 { 38 } else { 40 });
        }
    }
    pub unsafe fn press(&mut self, x: i32, y: i32) {
        self.motion();
        self.pointer = (x, y);
        self.console.keyboard = false;
        if self.console.panel.is_some() || self.hidden {
            return;
        }
        let p = (x - console_x(self.size.0), y - self.size.1);
        let l = layout(console_width(self.size.0));
        self.console.drag = if inside(l.volume, p) {
            1
        } else if inside(l.seek, p) && self.duration > 0 {
            2
        } else {
            0
        };
        if self.console.drag != 0 {
            self.motion();
            SetCapture(GetParent(self.host));
            if self.console.drag == 1 {
                self.slide(x);
            }
        }
    }
    pub(super) unsafe fn release_pointer(&mut self, x: i32, y: i32) -> bool {
        self.pointer = (x, y);
        let drag = std::mem::take(&mut self.console.drag);
        if drag != 0 {
            if GetCapture() == GetParent(self.host) {
                ReleaseCapture();
            }
            if drag == 1 {
                self.slide(x)
            } else {
                self.seek_to(x)
            }
            return true;
        }
        if let Some(audio) = self.console.panel {
            let ([l, t, w, h], _, row) = self.geometry();
            if inside([l, t, w, h], (x, y)) {
                let (px, py) = (x - l, y - t);
                if py < 64 {
                    if px > w - 60 {
                        self.console.panel = None
                    } else {
                        let step = (w - 60) / 3;
                        if px >= 12 + 2 * step {
                            self.tools()
                        } else {
                            self.open_panel(px < 12 + step)
                        }
                    }
                } else if py < h - 16 {
                    self.choose(self.console.offset + ((py - 64) / row) as usize);
                }
                return true;
            }
            self.console.panel = None;
            if y < self.size.1 {
                return true;
            }
            let k = layout(console_width(self.size.0))
                .buttons
                .into_iter()
                .find(|(r, _)| inside(*r, (x - console_x(self.size.0), y - self.size.1)))
                .map(|t| t.1);
            if k == Some(if audio { AUDIO } else { SUB }) {
                return true;
            }
        }
        false
    }
    fn seek_to(&self, x: i32) {
        let _ = self.tx.send(format!(
            "seek {:.4} absolute-percent",
            fraction(
                x - console_x(self.size.0),
                layout(console_width(self.size.0)).seek
            ) * 100.
        ));
    }
    pub(super) unsafe fn bar_click(&mut self, x: i32, y: i32) {
        if self.motion() {
            return;
        }
        let l = layout(console_width(self.size.0));
        let local = (x - console_x(self.size.0), y);
        if inside(l.seek, local) && self.duration > 0 {
            self.seek_to(x);
            return;
        }
        if inside(l.volume, local) {
            self.slide(x);
            return;
        }
        if self.segment().is_some()
            && inside([l.center - 215, 39, 122, 38], local)
            && self.size.0 >= 880
        {
            self.key(83);
            return;
        }
        for (r, k) in l.buttons {
            if inside(r, local) {
                if k == AUDIO || k == SUB {
                    self.open_panel(k == AUDIO)
                } else {
                    self.key(k)
                }
                return;
            }
        }
    }
}

unsafe fn rail(d: &Brush, x: i32, y: i32, w: i32, p: f64, hot: bool) {
    let h = if hot { 7 } else { 5 };
    let fill = (p * w as f64).round() as i32;
    d.panel([x, y - h / 2, w, h], TRACK, h);
    if fill > 0 {
        d.panel([x, y - h / 2, fill, h], accent(), h);
    }
    if hot {
        let halo = style::mix(style::palette().2, accent(), 20);
        d.panel([x + fill - 10, y - 10, 20, 20], halo, 20);
    }
    let r = if hot { 7 } else { 5 };
    d.panel(
        [x + fill - r, y - r, 2 * r, 2 * r],
        if hot { FG } else { accent() },
        2 * r,
    );
}
impl Console {
    pub(super) fn rescaled(&mut self) {
        self.presented = None;
        self.sheet_presented = None;
        self.bar_rect = [0; 4];
        self.sheet_rect = [0; 4];
    }
}
impl Deck {
    unsafe fn draw_panel(&mut self, parent: HWND, dc: HDC) {
        let Some(audio) = self.console.panel else {
            if !self.console.overlay.is_null() && IsWindowVisible(self.console.overlay) != 0 {
                ShowWindow(self.console.overlay, SW_HIDE);
            }
            return;
        };
        let ([x, y, a, b], rows, rh) = self.geometry();
        let choices = self.choices(audio);
        let max = choices.len().saturating_sub(rows);
        self.console.offset = self.console.offset.min(max);
        let surface = self
            .console
            .sheet
            .get_or_insert_with(|| window::Surface::new(dc));
        if !surface.reserve(dc, a, b) {
            return;
        }
        let mem = surface.dc;
        let d = Brush(mem);
        let m = (self.pointer.0 - x, self.pointer.1 - y);
        d.panel([0, 0, a, b], style::palette().1, 0);
        style::frosted_sheet(&d, [1, 1, a - 2, b - 2], style::GLASS_CORNER);
        let (_, page, sheet, ..) = style::palette();
        let lit = style::mix(sheet, FG, 12);
        let half = (a - 60) / 3;
        for (i, name) in ["Audio", "Subtitles", "Tools"].iter().enumerate() {
            let active = if self.console.tools {
                i == 2
            } else {
                audio == (i == 0) && i != 2
            };
            let r = [12 + i as i32 * half, 12, half - 4, 38];
            if active || inside(r, m) {
                d.panel(r, if active { accent() } else { lit }, 36)
            }
            d.label(
                r,
                name,
                if half < 90 { 13 } else { 16 },
                if active { BG } else { FG },
                true,
                true,
            );
        }
        d.glyph(
            [a - 49, 10, 40, 40],
            0xe711,
            15,
            if m.0 > a - 56 && m.1 < 60 {
                accent()
            } else {
                DIM
            },
        );
        d.panel([16, 60, a - 32, 1], style::mix(sheet, FG, 12), 0);
        if choices.is_empty() {
            d.label(
                [10, 64, a - 20, rh],
                "No embedded audio",
                16,
                DIM,
                false,
                true,
            );
        }
        for (i, t) in choices
            .iter()
            .enumerate()
            .skip(self.console.offset)
            .take(rows)
        {
            let top = 64 + (i - self.console.offset) as i32 * rh;
            let selected = self.active(audio) == t.id;
            let r = [11, top + 2, a - 25, rh - 4];
            let hot = if self.console.keyboard {
                i == self.console.cursor
            } else {
                inside(r, m)
            };
            if hot || selected {
                d.panel(r, if hot { lit } else { style::mix(sheet, FG, 6) }, 15)
            }
            let cy = top + rh / 2;
            if self.console.tools {
                let icon = match i {
                    0 => 0xe916,
                    1 => 0xe72b,
                    2 => 0xe72a,
                    3 => 0xe72c,
                    4 => 0xe823,
                    _ => 0xe768,
                };
                d.glyph(
                    [18, cy - 16, 32, 32],
                    icon,
                    16,
                    if hot { accent() } else { DIM },
                );
            } else if selected {
                d.panel([22, cy - 11, 22, 22], accent(), 22);
                d.glyph([22, cy - 11, 22, 22], 0xe73e, 13, BG);
            } else {
                d.panel([25, cy - 8, 16, 16], TRACK, 16);
                d.panel([27, cy - 6, 12, 12], if hot { lit } else { page }, 12);
            }
            d.label(
                [57, cy - 21, a - 82, 23],
                &t.name,
                16,
                if selected { accent() } else { FG },
                true,
                false,
            );
            d.label(
                [57, cy + 1, a - 82, 19],
                &t.description,
                13,
                DIM,
                false,
                false,
            );
        }
        if max > 0 {
            let h = rh * rows as i32;
            let len = (h * rows as i32 / choices.len() as i32).max(12);
            d.panel([a - 9, 64, h.min(3), h], PANEL, 3);
            d.panel(
                [
                    a - 9,
                    64 + (h - len) * self.console.offset as i32 / max as i32,
                    3,
                    len,
                ],
                accent(),
                3,
            );
        }
        if self.console.overlay.is_null() {
            let name = w("FynviTrackPane");
            let inst = GetModuleHandleW(null());
            RegisterClassW(&WNDCLASSW {
                hInstance: inst,
                lpszClassName: name.as_ptr(),
                lpfnWndProc: Some(pane_proc),
                ..Default::default()
            });
            self.console.overlay = CreateWindowExW(
                WS_EX_NOACTIVATE,
                name.as_ptr(),
                null(),
                WS_CHILD | WS_DISABLED | WS_CLIPSIBLINGS,
                0,
                0,
                0,
                0,
                parent,
                null_mut(),
                inst,
                null(),
            );
        }
        let o = self.console.overlay;
        if o.is_null() {
            return;
        }
        SetWindowLongPtrW(o, GWLP_USERDATA, mem as isize);
        let mut r = RECT::default();
        scale::client(o, &mut r);
        if r.right != a || r.bottom != b {
            let region = scale::window_region(a, b, 28);
            if SetWindowRgn(o, region, 0) == 0 {
                DeleteObject(region);
            }
        }
        let rect = [x, y, a, b];
        let hidden = GetWindowLongW(o, GWL_STYLE) as u32 & WS_VISIBLE == 0;
        if hidden || self.console.sheet_rect != rect {
            scale::place(
                o,
                HWND_TOP,
                x,
                y,
                a,
                b,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | if hidden { 0 } else { SWP_NOZORDER },
            );
            self.console.sheet_rect = rect;
        }
        let hash = frame_hash(self.console.sheet.as_mut().unwrap(), a, b);
        if hidden || self.console.sheet_presented != Some(hash) {
            let out = GetDC(o);
            scale::blit(out, 0, 0, a, b, mem, 0, 0, SRCCOPY);
            ReleaseDC(o, out);
            self.console.sheet_presented = Some(hash);
        }
    }
    pub unsafe fn draw(&mut self, h: HWND, a: i32, b: i32) {
        if self.controls.mini.is_some() {
            self.draw_compact(h, a, b);
            return;
        }
        let floating = true;
        let rise = self.reveal_height();
        let top = (b - rise - if rise > 0 { GLASS_GAP } else { 0 }).max(1);
        self.size = (a, top);
        let video_height = b;
        if self.video_size != (a, video_height) {
            self.video_size = (a, video_height);
            // Cover the window to the last pixel, so footage is never rescaled.
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let fit = |units: i32, edge: i32| {
                let v = scale::px(units);
                if (v - edge).abs() <= 4 {
                    edge
                } else {
                    v
                }
            };
            MoveWindow(
                self.host,
                0,
                0,
                fit(a, r.right),
                fit(video_height, r.bottom),
                1,
            );
        }
        let pause_was_visible = !self.pause.layer.is_null()
            && GetWindowLongW(self.pause.layer, GWL_STYLE) as u32 & WS_VISIBLE != 0;
        self.pause.draw(
            h,
            a,
            video_height,
            (self.duration.saturating_sub(self.pos) as f64 / self.rate()) as i64,
        );
        let pause_raised = !pause_was_visible
            && !self.pause.layer.is_null()
            && GetWindowLongW(self.pause.layer, GWL_STYLE) as u32 & WS_VISIBLE != 0;
        self.draw_header(h, a);
        if pause_raised {
            self.header.raise();
        }
        if rise == 0 {
            self.controls.preview.hide();
        }
        if !floating || rise == 0 {
            if !self.console.glass.is_null()
                && GetWindowLongW(self.console.glass, GWL_STYLE) as u32 & WS_VISIBLE != 0
            {
                ShowWindow(self.console.glass, SW_HIDE);
            }
            if rise == 0 && self.console.panel.is_none() {
                return;
            }
        }
        let x = console_x(a);
        let a = console_width(a);
        let dc = GetDC(h);
        let bar = self
            .console
            .bar
            .get_or_insert_with(|| window::Surface::new(dc));
        if !bar.reserve(dc, a, BAR) {
            ReleaseDC(h, dc);
            return;
        }
        let mem = bar.dc;
        let d = Brush(mem);
        let l = layout(a);
        let mini = a < 880;
        let pt = (self.pointer.0 - x, self.pointer.1 - top);
        d.panel([0, 0, a, BAR], style::palette().1, 0);
        glass::optical_sheet(&d, [0, 0, a, BAR], 40, false);

        let duration = self.duration.max(1);
        let seeking = self.console.drag == 2;
        let hovering = seeking || inside(l.seek, pt);
        let fraction_at = fraction(pt.0, l.seek);
        let time = if hovering {
            (fraction_at * duration as f64) as i64
        } else {
            self.pos
        };
        let p = if seeking {
            fraction_at
        } else {
            (self.pos as f64 / duration as f64).clamp(0., 1.)
        };
        rail(&d, 20, 14, a - 40, p, hovering);
        for (t, _) in &self.controls.chapters {
            if *t > 0 && *t < duration {
                d.panel(
                    [
                        20 + ((*t as f64 / duration as f64) * (a - 40) as f64) as i32,
                        10,
                        2,
                        9,
                    ],
                    BG,
                    0,
                );
            }
        }
        if hovering && !seeking {
            d.panel([pt.0 - 2, 8, 4, 13], FG, 4);
        }
        let vol = l.volume;
        let muted = self.console.muted || self.console.level == 0;
        let changing = inside(vol, pt) || self.console.drag == 1;
        rail(
            &d,
            vol[0],
            58,
            vol[2],
            if muted {
                0.
            } else {
                self.console.level as f64 / 100.
            },
            changing,
        );
        if !mini {
            d.label(
                [vol[0] + vol[2] + 6, 36, 44, 44],
                &format!("{}%", if muted { 0 } else { self.console.level }),
                14,
                if changing { accent() } else { DIM },
                true,
                true,
            );
        }
        let mut hint = None;
        for (r, key) in l.buttons {
            let hot = inside(r, pt);
            let active = match key {
                AUDIO => self.console.panel == Some(true),
                SUB => self.console.panel == Some(false) || self.console.sid > 0,
                73 => self.controls.info,
                77 => muted,
                _ => false,
            };
            self.button(&d, r, key, hot, active);
            if hot {
                hint = Some((
                    r,
                    match key {
                        81 => "Back",
                        32 if self.paused => "Play",
                        32 => "Pause",
                        37 => "Back 10 seconds",
                        39 => "Forward 10 seconds",
                        70 => "Fullscreen   F",
                        80 => "Mini player   P",
                        73 => "Playback stats   I",
                        77 if muted => "Unmute   M",
                        77 => "Mute   M",
                        SUB => "Subtitles   J",
                        _ => "Audio   A",
                    },
                ));
            }
        }
        // The name of a button stands over it, between the button and the rail.
        if let Some((r, name)) = hint.filter(|_| !mini) {
            let w = d.label_width(name, 13, true) + 8;
            let x = (r[0] + r[2] / 2 - w / 2).clamp(8, (a - w - 8).max(8));
            d.label([x, 19, w, 18], name, 13, accent(), true, true);
        }
        if !mini {
            let start = 22;
            let remaining = self.duration.saturating_sub(time).max(0);
            let context = if hovering {
                format!("Seek to {}", clock(time))
            } else if self.duration > 0 {
                format!("{} remaining", clock(remaining))
            } else {
                String::new()
            };
            let text = if self.closing {
                "Saving progress…"
            } else if self.controls.reconnecting {
                "Reconnecting…"
            } else if !self.ready {
                "Opening video…"
            } else if self.controls.info {
                &self.controls.stats
            } else {
                &context
            };
            let mut end = l.center - 90;
            if let Some((kind, _)) = self.segment() {
                let r = [end - 125, 39, 122, 38];
                d.panel(r, accent(), 38);
                d.label(r, &format!("Skip {kind}"), 15, BG, true, true);
                end -= 134;
            }
            if end > start {
                d.label(
                    [start, 33, end - start, 26],
                    text,
                    16,
                    if hovering { accent() } else { FG },
                    true,
                    false,
                );
                let width = end - start;
                let elapsed = if width < 270 {
                    format!("{} / {}", clock(self.pos), clock(self.duration))
                } else {
                    format!("{}   /   {}", clock(self.pos), clock(self.duration))
                };
                let span = elapsed
                    .bytes()
                    .map(|b| if b.is_ascii_digit() { 8 } else { 4 })
                    .sum::<i32>()
                    + 14;
                let eta = finishes((remaining as f64 / self.rate()) as i64);
                if let Some(at) = eta.filter(|_| width >= span + 122) {
                    d.label(
                        [start, 60, span, 21],
                        &elapsed,
                        14,
                        if hovering { accent() } else { DIM },
                        false,
                        false,
                    );
                    d.panel([start + span, 64, 1, 14], TRACK, 0);
                    d.label(
                        [start + span + 14, 60, width - span - 14, 21],
                        &format!("Finishes at {at}"),
                        14,
                        accent(),
                        true,
                        false,
                    );
                } else {
                    d.label([start, 60, width, 21], &elapsed, 14, DIM, false, false);
                }
            }
        } else if changing {
            d.label(
                [vol[0], 73, vol[2], 19],
                &format!("{}%", self.console.level),
                12,
                accent(),
                true,
                true,
            );
        }
        if mini && !changing {
            let caption = if hovering {
                format!("Seek to {}", clock(time))
            } else if let Some((_, name)) = hint {
                name.to_owned()
            } else {
                format!("{} / {}", clock(self.pos), clock(self.duration))
            };
            d.label([12, 77, a - 24, 20], &caption, 12, DIM, false, true);
        }
        if floating {
            let hash = frame_hash(self.console.bar.as_mut().unwrap(), a, BAR)
                ^ if style::opaque() { 1 } else { 0 };
            let needs_update = self.console.presented != Some((a, hash));
            if self.console.glass.is_null() {
                let inst = GetModuleHandleW(null());
                let name = w("FynviGlassBar");
                RegisterClassW(&WNDCLASSW {
                    hInstance: inst,
                    lpszClassName: name.as_ptr(),
                    lpfnWndProc: Some(pane_proc),
                    ..Default::default()
                });
                let create = |style| {
                    CreateWindowExW(
                        WS_EX_NOACTIVATE | style,
                        name.as_ptr(),
                        null(),
                        WS_CHILD | WS_DISABLED | WS_CLIPSIBLINGS,
                        0,
                        0,
                        a,
                        BAR,
                        h,
                        null_mut(),
                        inst,
                        null(),
                    )
                };
                self.console.glass = create(WS_EX_LAYERED);
                if self.console.glass.is_null() {
                    self.console.layered = false;
                    self.console.glass = create(0);
                }
            }
            let g = self.console.glass;
            if g.is_null() {
                ReleaseDC(h, dc);
                return;
            }
            let hidden = GetWindowLongW(g, GWL_STYLE) as u32 & WS_VISIBLE == 0;
            let rect = [x, top, a, BAR];
            let size_changed = self.console.bar_rect[2..] != rect[2..];
            if hidden || self.console.bar_rect != rect || pause_raised {
                scale::place(
                    g,
                    HWND_TOP,
                    x,
                    top,
                    a,
                    BAR,
                    SWP_NOACTIVATE
                        | if hidden || pause_raised {
                            0
                        } else {
                            SWP_NOZORDER
                        },
                );
                self.console.bar_rect = rect;
            }
            if self.console.layered && (needs_update || hidden) {
                GdiFlush();
                // Keep type and accent controls solid over bright footage. Give the
                // smoked glass a fine stationary grain, with more light at the rim.
                let mut seed = 71u32;
                // Pixels from here on, not units.
                let (wide, tall) = (scale::px(a), scale::px(BAR));
                let (centre, disc) = (scale::px(l.center), scale::px(23));
                let (middle, r) = (scale::px(58), scale::px(20));
                for y in 0..tall {
                    let base = glass::optical_video_alpha(y, tall);
                    for (x, pixel) in self
                        .console
                        .bar
                        .as_mut()
                        .unwrap()
                        .row(y, wide)
                        .iter_mut()
                        .enumerate()
                    {
                        let px = x as i32;
                        let dx = if px < r {
                            r - px
                        } else if px >= wide - r {
                            px - (wide - r - 1)
                        } else {
                            0
                        };
                        let dy = if y < r {
                            r - y
                        } else if y >= tall - r {
                            y - (tall - r - 1)
                        } else {
                            0
                        };
                        let distance = dx * dx + dy * dy;
                        if distance > (r + 1) * (r + 1) {
                            *pixel = 0;
                            continue;
                        }
                        if (px - centre).pow(2) + (y - middle).pow(2) < disc * disc {
                            *pixel |= 0xff000000;
                            continue;
                        }
                        let c = *pixel;
                        let peak = (c & 255).max(c >> 8 & 255).max(c >> 16 & 255);
                        let alpha = (base + peak.saturating_sub(66) * 2).min(255);
                        let alpha = if distance > (r - 1) * (r - 1) {
                            (alpha as f32
                                * (r as f32 + 0.5 - (distance as f32).sqrt()).clamp(0., 1.))
                            .round() as u32
                        } else {
                            alpha
                        };
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        let grain = if !style::opaque() && peak < 84 {
                            seed >> 31
                        } else {
                            0
                        };
                        let channel = |n: u32| ((((c >> n) & 255) + grain) * alpha + 127) / 255;
                        *pixel = alpha << 24 | channel(16) << 16 | channel(8) << 8 | channel(0);
                    }
                }
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                if !scale::layer(g, mem, (a, BAR), &blend) {
                    self.console.layered = false;
                    SetWindowLongW(g, GWL_EXSTYLE, WS_EX_NOACTIVATE as i32);
                }
                self.console.presented = Some((a, hash));
                #[cfg(test)]
                {
                    self.console.presents += 1;
                }
            }
            if !self.console.layered && (size_changed || hidden) {
                let region = scale::window_region(a, BAR, 40);
                if SetWindowRgn(g, region, 0) == 0 {
                    DeleteObject(region);
                }
            }
            if !self.console.layered && (needs_update || hidden) {
                SetWindowLongPtrW(g, GWLP_USERDATA, mem as isize);
                let dst = GetDC(g);
                scale::blit(dst, 0, 0, a, BAR, mem, 0, 0, SRCCOPY);
                ReleaseDC(g, dst);
                self.console.presented = Some((a, hash));
            }
            if hidden {
                ShowWindow(g, SW_SHOWNOACTIVATE);
            }
        } else {
            scale::blit(dc, 0, top, a, BAR, mem, 0, 0, SRCCOPY);
        }
        if hovering && self.console.panel.is_none() && rise > 0 && top > 170 {
            let mut pane = std::mem::take(&mut self.controls.preview);
            pane.solid = true;
            let left = (self.pointer.0 - 102).clamp(8, (self.size.0 - 212).max(8));
            pane.draw(h, [left, top - 155, 204, 145], 255, |d| {
                d.panel([0, 0, 204, 145], style::palette().2, 0);
                if !self.thumbnail(d.0, time, [6, 6, 192, 108]) {
                    d.label([6, 6, 192, 108], &clock(time), 26, FG, true, true);
                }
                let chapter = self
                    .controls
                    .chapters
                    .iter()
                    .rev()
                    .find(|c| c.0 <= time)
                    .map_or("Seek", |c| c.1.as_str());
                d.label(
                    [6, 114, 192, 30],
                    &format!("{}   {}", clock(time), chapter),
                    14,
                    FG,
                    true,
                    true,
                );
            });
            self.controls.preview = pane;
        } else {
            self.controls.preview.hide();
        }
        self.draw_panel(h, dc);
        if pause_raised && self.console.panel.is_some() && !self.console.overlay.is_null() {
            scale::place(
                self.console.overlay,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
        ReleaseDC(h, dc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_sizes() {
        for a in 344..=3440 {
            let l = layout(a);
            let mut spans: Vec<_> = l.buttons.iter().map(|b| b.0).collect();
            spans.push(l.volume);
            spans.sort_by_key(|r| r[0]);
            assert!(
                spans.windows(2).all(|p| p[0][0] + p[0][2] <= p[1][0]),
                "{a} {spans:?}"
            );
        }
    }
    #[test]
    fn mixer_and_panel() {
        unsafe {
            let mut token = 0;
            let input = windows_sys::Win32::Graphics::GdiPlus::GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            };
            windows_sys::Win32::Graphics::GdiPlus::GdiplusStartup(&mut token, &input, null_mut());
            let h = CreateWindowExW(
                0,
                w("STATIC").as_ptr(),
                null(),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                1440,
                820,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            let (tx, _) = channel();
            let (mut d, port) = Deck::open(
                h,
                &json!({"Name":"Saltglass","RunTimeTicks":54100000000i64}),
                0,
                tx,
            )
            .unwrap();
            set_accent(3);
            d.ready = true;
            d.controls.skip = vec![
                json!({"StartTicks":0,"EndTicks":100000000,"Type":"Intro"}),
                json!({"StartTicks":100000000,"EndTicks":200000000,"Type":"Outro"}),
            ];
            d.pos = 1;
            d.paused = false;
            d.auto_skip(false, true);
            assert!(d.controls.skipped.is_empty());
            d.auto_skip(true, false);
            d.auto_skip(true, false);
            assert_eq!(port.commands.try_recv().unwrap(), "seek 10 absolute");
            assert!(port.commands.try_recv().is_err());
            d.pos = 100000000;
            d.auto_skip(true, true);
            assert_eq!(port.commands.try_recv().unwrap(), "seek 20 absolute");
            d.controls.skip.clear();
            d.ready = true;
            d.paused = true;
            assert!(finishes(0).is_none());
            assert_eq!(finishes(36000000000).unwrap().len(), 5);
            d.pos = 19350000000;
            d.sync(64, false, 1, 2);
            for (i, lang) in ["eng", "eng", "fra", "deu", "spa", "ita", "por", "jpn"]
                .iter()
                .enumerate()
            {
                d.controls.tracks.push(Track::new(
                    false,
                    i as i64 + 1,
                    lang,
                    if i == 1 { "SDH" } else { "" },
                    "subrip",
                    "",
                    i == 0,
                ));
            }
            d.controls
                .tracks
                .push(Track::new(true, 1, "eng", "Original", "eac3", "6", false));
            for (a, b) in [(496, 290), (936, 555), (1440, 800), (3440, 1440)] {
                d.paused = a != 496;
                d.tick();
                d.draw(h, a, b);
                if d.paused {
                    assert!(!d.pause.layer.is_null());
                    assert_eq!(GetParent(d.pause.layer), h);
                }
                if std::env::var_os("LUMA_PREVIEW").is_some() {
                    crate::check::dump(
                        d.console.bar.as_ref().unwrap().dc,
                        console_width(a),
                        BAR,
                        "play",
                    );
                }
                let l = layout(console_width(a));
                let sub = l.buttons.iter().find(|t| t.1 == SUB).unwrap().0;
                d.click(console_x(a) + sub[0] + 12, b - BAR - GLASS_GAP + 50);
                d.draw(h, a, b);
                assert_eq!(d.console.panel, Some(false));
                assert_eq!(GetParent(d.console.overlay), h);
                let ([_, _, w, hp], _, _) = d.geometry();
                if std::env::var_os("LUMA_PREVIEW").is_some() {
                    crate::check::dump(
                        d.console.bar.as_ref().unwrap().dc,
                        console_width(a),
                        BAR,
                        "controls",
                    );
                    crate::check::dump(d.console.sheet.as_ref().unwrap().dc, w, hp, "tracks");
                }
                d.wheel(-120);
                assert!(d.console.offset > 0);
                d.key(27);
                assert!(d.console.panel.is_none());
            }
            d.draw(h, 1440, 800);
            let play = layout(console_width(1440)).buttons[0].0;
            let p = (console_x(1440) + play[0] + 10, d.size.1 + play[1] + 10);
            d.point(p);
            d.draw(h, 1440, 800);
            let count = d.console.presents;
            assert!(!d.point((p.0 + 1, p.1)));
            d.draw(h, 1440, 800);
            assert_eq!(
                d.console.presents, count,
                "identical hover must not re-present"
            );
            let [x, _, width, _] = layout(console_width(1440)).volume;
            let x = x + console_x(1440);
            d.press(x + width / 2, 760);
            d.point((x + width, 760));
            d.click(x + width, 760);
            assert_eq!(port.commands.recv().unwrap(), "set volume 50");
            assert_eq!(port.commands.recv().unwrap(), "set volume 100");
            d.open_panel(false);
            d.key(38);
            d.key(38);
            d.key(13);
            assert_eq!(port.commands.recv().unwrap(), "set sid no");
            d.open_panel(true);
            d.key(13);
            assert_eq!(port.commands.recv().unwrap(), "set aid 1");
            d.press(console_x(1440) + 22, 710);
            d.click(720, 710);
            assert_eq!(
                port.commands.recv().unwrap(),
                "seek 50.0000 absolute-percent"
            );
            // Simulate idle time without depending on the desktop timer resolution.
            use std::time::Duration;
            d.full = Some(Default::default());
            d.draw(h, 1440, 800);
            assert_eq!(GetParent(d.console.glass), h);
            assert!(d.console.layered);
            let mut video = RECT::default();
            GetClientRect(d.host, &mut video);
            assert_eq!(video.bottom, 800);
            d.press(x, 760);
            d.last -= Duration::from_secs(4);
            d.tick();
            assert!(!d.hidden && d.console.drag == 1);
            d.click(x, 760);
            d.open_panel(true);
            d.last -= Duration::from_secs(4);
            d.tick();
            assert!(!d.hidden);
            d.key(27);
            d.last -= Duration::from_secs(4);
            assert!(d.tick() && d.hidden);
            d.frame -= Duration::from_millis(120);
            d.tick();
            assert!((1..BAR).contains(&d.reveal_height()));
            d.frame -= Duration::from_millis(250);
            d.tick();
            d.draw(h, 1440, 800);
            assert_eq!(d.size.1, 800);
            assert_eq!(
                GetWindowLongW(d.console.glass, GWL_STYLE) as u32 & WS_VISIBLE,
                0
            );
            assert!(!d.point(d.pointer));
            assert!(d.hidden);
            assert!(d.point((333, 111)));
            d.frame -= Duration::from_millis(210);
            d.tick();
            d.draw(h, 1440, 800);
            assert_eq!(d.size.1, 800 - BAR - GLASS_GAP);
            GetClientRect(d.host, &mut video);
            assert_eq!(video.bottom, 800);
            d.full = None;
            d.draw(h, 1440, 800);
            GetClientRect(d.host, &mut video);
            assert_eq!(video.bottom, 800);
            // Windowed playback must stay hidden through progress and resize redraws.
            d.last -= Duration::from_secs(4);
            assert!(d.tick() && d.hidden);
            d.frame -= Duration::from_millis(120);
            d.tick();
            d.draw(h, 1440, 800);
            assert!((1..BAR).contains(&d.reveal_height()));
            d.frame -= Duration::from_millis(250);
            d.tick();
            for (w, hgt) in [(1440, 800), (1180, 720)] {
                d.draw(h, w, hgt);
                assert_eq!(d.size.1, hgt);
                assert_eq!(
                    GetWindowLongW(d.console.glass, GWL_STYLE) as u32 & WS_VISIBLE,
                    0
                );
            }
            assert!(!d.point(d.pointer) && d.hidden);
            let paused = d.paused;
            d.paused = false;
            assert!(d.quiet_playback());
            d.paused = true;
            assert!(!d.quiet_playback());
            d.paused = paused;
            assert!(d.point((400, 200)) && !d.hidden);
            d.frame -= Duration::from_millis(210);
            d.tick();
            d.draw(h, 1180, 720);
            assert_eq!(d.size.1, 720 - BAR - GLASS_GAP);
            // Earlier drag checks leave volume commands in the mock player's inbox.
            for prior in port.commands.try_iter() {
                assert!(
                    prior.starts_with("set volume ") || prior == "set mute no",
                    "{prior}"
                );
            }
            d.data(
                d.controls.id.clone(),
                json!({"chapters":[{"StartPositionTicks":120000000,"Name":"Opening"}]}),
            );
            d.controls.series.clear();
            d.controls.id = "film".into();
            assert_eq!(d.track_key(), "film");
            d.controls.series = "series".into();
            assert_eq!(d.track_key(), "series");
            d.key(84);
            assert!(d.console.tools);
            d.draw(h, 1180, 720);
            if std::env::var_os("LUMA_PREVIEW").is_some() {
                let (_, n, rh) = d.geometry();
                crate::check::dump(
                    d.console.sheet.as_ref().unwrap().dc,
                    390,
                    84 + n as i32 * rh,
                    "tools",
                );
            }
            d.choose(0);
            assert_eq!(port.commands.try_recv().unwrap(), "set speed 1.25");
            d.choose(1);
            assert_eq!(port.commands.try_recv().unwrap(), "set sub-delay -0.1");
            d.choose(4);
            assert!(d.controls.sleep.is_some());
            d.controls.sleep = Some(std::time::Instant::now());
            d.tick();
            assert_eq!(port.commands.try_recv().unwrap(), "set pause yes");
            d.choose(5);
            assert_eq!(port.commands.try_recv().unwrap(), "seek 12 absolute");
            // At 150% the same targets sit in windows half as large again.
            scale::set(144);
            d.rescaled();
            d.draw(h, 1180, 720);
            let bar = d.console.bar_rect;
            assert_eq!(bar[2..], [console_width(1180), BAR]);
            GetClientRect(d.console.glass, &mut video);
            assert_eq!(
                (video.right, video.bottom),
                (scale::px(bar[2]), scale::px(BAR))
            );
            GetClientRect(d.host, &mut video);
            assert_eq!((video.right, video.bottom), (1770, 1080));
            if std::env::var_os("LUMA_PREVIEW").is_some() {
                let mem = d.console.bar.as_ref().unwrap().dc;
                crate::check::dump(mem, scale::px(bar[2]), scale::px(BAR), "play150");
            }
            scale::set(96);
            d.finish();
            DestroyWindow(h);
            windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token);
        }
    }
}
