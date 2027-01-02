mod buttons;
mod overlay;
mod pause;
pub(crate) use buttons::finishes;
mod console;
use super::*;
pub use console::*;
/// Lets a command reach the player at once instead of at its next 75 ms check.
/// The slot is empty whenever no libmpv handle is alive.
type Waker = (usize, unsafe extern "C" fn(*mut std::ffi::c_void));
#[derive(Clone, Default)]
pub struct Wake(std::sync::Arc<std::sync::Mutex<Option<Waker>>>);
impl Wake {
    pub fn set(&self, target: Option<Waker>) {
        *self.0.lock().unwrap() = target;
    }
    fn ring(&self) {
        // Held during the call so the player cannot be destroyed underneath it.
        if let Some((player, wake)) = *self.0.lock().unwrap() {
            unsafe { wake(player as _) }
        }
    }
}
#[derive(Clone)]
pub struct Commands(Sender<String>, Wake);
impl Commands {
    pub fn send(&self, command: String) -> Result<(), std::sync::mpsc::SendError<String>> {
        self.0.send(command)?;
        self.1.ring();
        Ok(())
    }
}
#[test]
fn engine_commands_wake_the_player() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    unsafe extern "C" fn count(player: *mut std::ffi::c_void) {
        (*(player as *const AtomicUsize)).fetch_add(1, Ordering::AcqRel);
    }
    let rung = AtomicUsize::new(0);
    let (tx, rx) = channel();
    let wake = Wake::default();
    let commands = Commands(tx, wake.clone());
    commands.send("before".into()).unwrap();
    wake.set(Some((&rung as *const _ as usize, count)));
    commands.send("during".into()).unwrap();
    wake.set(None);
    commands.send("after".into()).unwrap();
    assert_eq!(rung.load(Ordering::Acquire), 1);
    assert_eq!(rx.try_iter().count(), 3);
}
pub struct Port {
    pub wake: Wake,
    pub wid: usize,
    pub subtitles: bool,
    pub subtitle_language: String,
    pub audio_language: String,
    pub commands: Receiver<String>,
    pub updates: Sender<Msg>,
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
pub struct Deck {
    pause: pause::Pause,
    pub console: Console,
    pub controls: Controls,
    pub host: HWND,
    pub tx: Commands,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub pos: i64,
    pub duration: i64,
    pub paused: bool,
    pub ready: bool,
    pub closing: bool,
    full: Option<WINDOWPLACEMENT>,
    name: String,
    size: (i32, i32),
    last: std::time::Instant,
    hidden: bool,
    slide_phase: f32,
    frame: std::time::Instant,
    video_size: (i32, i32),
    skipping: bool,
    clock_refresh: std::time::Instant,
    pointer: (i32, i32),
    pub docked: bool,
    dock_rect: Box4,
    header: overlay::FloatingHeader,
    dock_controls: overlay::Pane,
    dock_ui: overlay::DockUi,
    header_alpha: u8,
    series_title: String,
    episode_title: String,
}
pub(crate) const BAR: i32 = 98;
fn clock(t: i64) -> String {
    let s = t / 10000000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
impl Deck {
    pub unsafe fn open(
        parent: HWND,
        v: &Value,
        start: i64,
        updates: Sender<Msg>,
    ) -> Res<(Self, Port)> {
        let mut r = RECT::default();
        GetClientRect(parent, &mut r);
        let host = CreateWindowExW(
            0,
            w("STATIC").as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE | WS_DISABLED | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | 4,
            0,
            0,
            r.right,
            (r.bottom - BAR).max(1),
            parent,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if host.is_null() {
            return Err("Could not create the embedded video surface.".into());
        }
        SetFocus(parent);
        let (tx, commands) = channel();
        let wake = Wake::default();
        let tx = Commands(tx, wake.clone());
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let name = if txt(v, "SeriesName").is_empty() {
            txt(v, "Name").to_string()
        } else {
            format!("{}   /   {}", txt(v, "SeriesName"), txt(v, "Name"))
        };
        Ok((
            Self {
                pause: Default::default(),
                controls: Default::default(),
                console: Console::with_updates(updates.clone()),
                host,
                tx,
                cancel: cancel.clone(),
                pos: start,
                duration: num(v, "RunTimeTicks"),
                paused: false,
                ready: false,
                closing: false,
                full: None,
                name,
                size: (0, 0),
                last: std::time::Instant::now(),
                hidden: false,
                slide_phase: 1.,
                frame: std::time::Instant::now(),
                video_size: (0, 0),
                skipping: false,
                clock_refresh: std::time::Instant::now(),
                pointer: (-1, -1),
                docked: false,
                dock_rect: [0; 4],
                header: Default::default(),
                dock_controls: Default::default(),
                dock_ui: Default::default(),
                header_alpha: 255,
                series_title: if txt(v, "SeriesName").is_empty() {
                    txt(v, "Name")
                } else {
                    txt(v, "SeriesName")
                }
                .to_owned(),
                episode_title: if txt(v, "Type") == "Episode" {
                    ui::title(v)
                } else {
                    String::new()
                },
            },
            Port {
                wake,
                wid: host as usize,
                subtitles: true,
                subtitle_language: "eng".into(),
                audio_language: String::new(),
                commands,
                updates,
                cancel,
            },
        ))
    }
    /// Redraw every control for the new display scaling.
    pub unsafe fn rescaled(&mut self) {
        self.pause.rescaled();
        self.header.rescaled();
        self.controls.preview.rescaled();
        self.dock_controls.rescaled();
        self.console.rescaled();
        self.video_size = (0, 0);
    }
    unsafe fn toggle(&mut self) {
        let h = GetParent(self.host);
        if let Some(p) = self.full.take() {
            SetWindowLongW(
                h,
                GWL_STYLE,
                (WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE) as _,
            );
            SetWindowPlacement(h, &p);
            SetWindowPos(
                h,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
            );
        } else {
            let mut p = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as _,
                ..Default::default()
            };
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as _,
                ..Default::default()
            };
            if GetWindowPlacement(h, &mut p) == 0
                || GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) == 0
            {
                return;
            }
            self.full = Some(p);
            let r = info.rcMonitor;
            SetWindowLongW(h, GWL_STYLE, (WS_POPUP | WS_VISIBLE | WS_CLIPCHILDREN) as _);
            SetWindowPos(
                h,
                HWND_TOP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_FRAMECHANGED,
            );
        }
        window::corners(h);
        self.motion();
    }
    pub unsafe fn finish(self) {
        let mut deck = self;
        if deck.controls.mini.is_some() {
            deck.mini()
        }
        if deck.full.is_some() {
            deck.toggle()
        }
        DestroyWindow(deck.host);
        SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
    }
    pub unsafe fn key(&mut self, k: usize) {
        self.motion();
        if self.handle_panel(k) {
            return;
        }
        let cmd = match k {
            84 => {
                self.tools();
                return;
            }
            38 | 40 => {
                self.set_volume((self.console.level + if k == 38 { 5 } else { -5 }).clamp(0, 100));
                return;
            }
            27 if self.full.is_some() => {
                self.toggle();
                return;
            }
            80 => {
                self.mini();
                return;
            }
            73 => {
                self.controls.info = !self.controls.info;
                let _ = self.tx.send("stats".into());
                return;
            }
            83 => {
                if let Some((_, end)) = self.segment() {
                    let _ = self.tx.send(format!("seek {} absolute", end as f64 / 1e7));
                }
                return;
            }
            27 if self.controls.mini.is_some() => {
                self.mini();
                return;
            }
            70 | 122 => {
                if self.controls.mini.is_some() {
                    self.mini()
                }
                self.toggle();
                return;
            }
            27 | 8 => {
                self.enter_dock();
                return;
            }
            81 => "stop",
            32 => "cycle pause",
            37 => "seek -10",
            39 => "seek 10",

            77 => "cycle mute",
            74 => "cycle sub",
            65 => "cycle audio",
            _ => return,
        };
        if cmd == "stop" {
            self.cancel
                .store(true, std::sync::atomic::Ordering::Release);
        }
        if cmd.starts_with("seek") {
            timing::mark("seek", 0);
        }
        let _ = self.tx.send(cmd.into());
    }
    pub unsafe fn point(&mut self, p: (i32, i32)) -> bool {
        if self.console.drag != 0 && GetCapture() != GetParent(self.host) {
            self.console.drag = 0;
        }
        if self.console.drag == 1 {
            self.slide(p.0);
        }
        let old = self.pointer;
        if old == p && self.console.drag == 0 {
            return false;
        }
        let woke = self.motion();
        if old != p {
            self.console.keyboard = false;
        }
        self.pointer = p;
        woke || self.console.panel.is_some()
            || self.console.drag != 0
            || self.console_hover_changed(old, p)
            || inside([18, 16, 52, 58], old) != inside([18, 16, 52, 58], p)
    }
    pub unsafe fn motion(&mut self) -> bool {
        self.last = std::time::Instant::now();
        let header_hidden = self.header_alpha < 255;
        self.header_alpha = 255;
        if self.hidden {
            self.frame = self.last;
            self.hidden = false;
            SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
            return true;
        }
        header_hidden
    }
    // mpv presents its own video frames. With no visible overlay, progress
    // reports need to refresh state but don't need to repaint the window.
    pub fn quiet_playback(&self) -> bool {
        self.ready
            && self.hidden
            && self.slide_phase == 0.
            && self.header_alpha == 0
            && !self.paused
            && !self.docked
            && self.controls.mini.is_none()
            && self.console.panel.is_none()
            && self.console.drag == 0
            && !self.closing
    }
    pub unsafe fn tick(&mut self) -> bool {
        if self
            .controls
            .sleep
            .is_some_and(|t| std::time::Instant::now() >= t)
        {
            self.controls.sleep = None;
            let _ = self.tx.send("set pause yes".into());
            self.motion();
            return true;
        }
        if self.pip_active() {
            self.tick_dock();
            return false;
        }
        let alpha = if self.controls.mini.is_some() {
            0
        } else if style::reduced() {
            if self.last.elapsed().as_secs_f32() < 2.6 {
                255
            } else {
                0
            }
        } else {
            (255. * (1. - ((self.last.elapsed().as_secs_f32() - 2.4) / 0.25).clamp(0., 1.))) as u8
        };
        let header_changed = self.header_alpha != alpha;
        self.header_alpha = alpha;
        if self
            .controls
            .last_click
            .is_some_and(|(t, _, _)| t.elapsed().as_millis() >= GetDoubleClickTime() as u128)
        {
            self.controls.last_click = None;
            self.key(32);
            return true;
        }
        let mut changed = header_changed
            | self.pause.step(
                self.paused
                    && self.ready
                    && self.controls.mini.is_none()
                    && (cfg!(test) || self.last.elapsed().as_secs() >= 3),
            );
        let pointer_over_video = {
            // Native video children sometimes receive movement instead of the root.
            let parent = GetParent(self.host);
            let pt = scale::cursor(parent).unwrap_or((-1, -1));
            let over = GetForegroundWindow() == parent
                && inside([0, 0, self.video_size.0, self.video_size.1], pt);
            if over && self.pointer != pt {
                changed |= self.point(pt);
            }
            over
        };
        if self.paused && !self.hidden && self.clock_refresh.elapsed().as_secs() >= 1 {
            self.clock_refresh = std::time::Instant::now();
            changed = true;
        }
        let skip = self.segment().is_some();
        if skip && !self.skipping {
            self.motion();
            changed = true;
        }
        self.skipping = skip;
        let idle = self.ready
            && self.console.panel.is_none()
            && self.console.drag == 0
            && self.last.elapsed().as_millis() >= 2600;
        if idle != self.hidden {
            self.hidden = idle;
            self.frame = std::time::Instant::now();
            if !idle && pointer_over_video {
                SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
            }
            changed = true;
        }
        let dt = self.frame.elapsed().as_secs_f32();
        self.frame = std::time::Instant::now();
        let previous = self.slide_phase;
        self.slide_phase = if style::reduced() {
            if idle {
                0.
            } else {
                1.
            }
        } else if idle {
            (previous - dt / 0.24).max(0.)
        } else {
            (previous + dt / 0.19).min(1.)
        };
        if self.hidden && pointer_over_video {
            SetCursor(null_mut());
        }
        // Move the cached child surface during the tween. Paint fresh content
        // on first reveal, input, new playback data and at either endpoint.
        if !changed
            && previous != self.slide_phase
            && self.slide_phase > 0.
            && self.slide_phase < 1.
            && !self.console.glass.is_null()
            && self.console.panel.is_none()
            && self.console.drag == 0
            && self.size.1 < self.video_size.1
        {
            let top = self.video_size.1 - self.reveal_height() - console::GLASS_GAP;
            if top < self.video_size.1
                && scale::place(
                    self.console.glass,
                    null_mut(),
                    console::console_x(self.video_size.0),
                    top,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
                ) != 0
            {
                self.size.1 = top;
                self.console.bar_rect[1] = top;
                return false;
            }
        }
        changed || previous != self.slide_phase
    }
    fn reveal_height(&self) -> i32 {
        let t = self.slide_phase;
        (BAR as f32 * t * t * (3. - 2. * t)).round() as i32
    }
    pub unsafe fn click(&mut self, x: i32, y: i32) {
        let had_header = self.header_alpha > 0;
        self.motion();
        if had_header && self.controls.mini.is_none() && inside([18, 16, 52, 58], (x, y)) {
            self.enter_dock();
            return;
        }
        if self.release_pointer(x, y) {
            return;
        }
        let bottom = y - self.size.1;
        if bottom < 0
            || x < console::console_x(self.size.0)
            || x >= console::console_x(self.size.0) + console::console_width(self.size.0)
            || bottom >= BAR
        {
            if self.controls.last_click.is_some_and(|(t, xx, yy)| {
                t.elapsed().as_millis() < GetDoubleClickTime() as u128
                    && (xx - x).abs() < 6
                    && (yy - y).abs() < 6
            }) {
                self.controls.last_click = None;
                self.key(70);
                return;
            }
            self.controls.last_click = Some((std::time::Instant::now(), x, y));
            return;
        }
        self.bar_click(x, bottom);
    }
}
#[derive(Default)]
pub struct Controls {
    preview: overlay::Pane,
    chapters: Vec<(i64, String)>,
    chapter_art: Vec<(i64, i64)>,
    rate: usize,
    delay: i32,
    sleep: Option<std::time::Instant>,
    pub next: Option<Value>,
    pub ended: bool,
    pub skip: Vec<Value>,
    skipped: Vec<i64>,
    pub series: String,
    pub reconnecting: bool,
    pub tracks: Vec<Track>,
    pub stats: String,
    pub method: String,
    pub trakt: Option<Sender<(bool, f64)>>,
    info: bool,
    mini: Option<WINDOWPLACEMENT>,
    id: String,
    api: Option<Api>,
    events: Option<Sender<Msg>>,
    tiles: Value,
    sheet: Option<(i64, Image)>,
    loading: Option<i64>,
    last_click: Option<(std::time::Instant, i32, i32)>,
    pub presence: Option<Sender<Value>>,
    pub transport: Option<Sender<transport::Event>>,
    pub art: String,
    pub last_rpc: Option<std::time::Instant>,
}
impl Deck {
    pub fn sync_presence(&mut self, hub: &hub::Hub) {
        if !hub.enabled("discord") || !self.ready || self.closing {
            self.controls.presence = None;
            return;
        }
        self.controls.last_rpc = Some(std::time::Instant::now());
        let title = if self.episode_title.is_empty() {
            &self.name
        } else {
            &self.pause.display
        };
        let data = desktop::activity(
            title,
            &self.episode_title,
            self.paused,
            self.pos,
            self.duration,
            self.rate(),
            if hub.enabled("discord_art") {
                &self.controls.art
            } else {
                ""
            },
            hub.enabled("discord_private"),
        );
        if self
            .controls
            .presence
            .as_ref()
            .is_some_and(|tx| tx.send(data.clone()).is_ok())
        {
            return;
        }
        self.controls.presence = Some(desktop::presence(data));
    }
    /// Films remember track choices under their own id, episodes under the series.
    pub fn track_key(&self) -> &str {
        if self.controls.series.is_empty() {
            &self.controls.id
        } else {
            &self.controls.series
        }
    }
    pub fn prepare(&mut self, v: &Value, api: Api, tx: Sender<Msg>) {
        let id = txt(v, "Id").to_owned();
        self.controls.id = id.clone();
        self.controls.series = txt(v, "SeriesId").into();
        self.pause.overview = txt(v, "Overview").to_owned();
        self.pause.display = if txt(v, "SeriesName").is_empty() {
            txt(v, "Name")
        } else {
            txt(v, "SeriesName")
        }
        .to_owned();
        if txt(v, "Type") == "Episode" {
            self.pause.subtitle = ui::title(v);
        }
        let logo = if txt(v, "SeriesId").is_empty() {
            &id
        } else {
            txt(v, "SeriesId")
        };
        let path = format!("/Items/{}/Images/Logo?maxWidth=780&format=Png", enc(logo));
        let (a, t, k) = (api.clone(), tx.clone(), id.clone());
        thread::spawn(move || {
            let data = hub::artwork(&a, &path);
            if !data.is_empty() {
                let _ = t.send(Msg::PauseLogo(k, data));
            }
        });
        self.controls.api = Some(api.clone());
        self.controls.events = Some(tx.clone());

        let series = txt(v, "SeriesId").to_owned();
        thread::spawn(move || {
            let u = &api.user;
            let k = enc(&id);
            let segments = api.list(&format!("/MediaSegments/{k}"));
            let _ = tx.send(Msg::PlaybackData(id.clone(), json!({"segments":segments})));
            if !series.is_empty() {
                let eps = api.list(&format!(
                    "/Shows/{}/Episodes?UserId={u}&IsMissing=false&Fields=Overview,MediaStreams",
                    enc(&series)
                ));
                if let Some(n) = following(&eps, &id) {
                    let _ = tx.send(Msg::PlaybackData(id.clone(), json!({"next":n})));
                }
            }
            if let Ok(full) = api.get(&format!("/Users/{u}/Items/{k}")) {
                let _ = tx.send(Msg::PlaybackData(
                    id,
                    json!({"tiles":full["Trickplay"],"chapters":full["Chapters"]}),
                ));
            }
        });
    }
    pub unsafe fn set_logo(&mut self, id: String, bytes: Vec<u8>) {
        if self.controls.id == id {
            self.pause.logo = Image::decode(bytes, true);
        }
    }
    pub fn data(&mut self, id: String, value: Value) {
        if self.controls.id != id {
            return;
        }
        if let Some(items) = value["chapters"].as_array() {
            self.controls.chapter_art = items
                .iter()
                .enumerate()
                .filter_map(|(i, c)| {
                    let start = c["StartPositionTicks"].as_i64()?;
                    (start >= 0 && !txt(c, "ImageTag").is_empty()).then_some((start, i as i64))
                })
                .collect();
            self.controls.chapter_art.sort_unstable();
            self.controls.chapters = items
                .iter()
                .enumerate()
                .filter_map(|(i, c)| {
                    let start = c["StartPositionTicks"].as_i64()?;
                    let label = txt(c, "Name");
                    (start >= 0).then(|| {
                        (
                            start,
                            if label.is_empty() {
                                format!("Chapter {}", i + 1)
                            } else {
                                label.to_string()
                            },
                        )
                    })
                })
                .collect();
            self.controls.chapters.sort_by_key(|c| c.0);
        }
        if let Some(items) = value["segments"].as_array() {
            self.controls.skip = items.clone();
        }
        if value["next"].is_object() {
            self.controls.next = Some(value["next"].clone());
        }
        if let Some(t) = value["tiles"]
            .as_object()
            .and_then(|t| t.values().min_by_key(|t| num(t, "Width")))
        {
            self.controls.tiles = t.clone();
        }
    }
    pub unsafe fn sheet(&mut self, id: String, n: i64, b: Vec<u8>) {
        if self.controls.id == id {
            self.controls.loading = None;
            if let Some(img) = Image::decode(b, false) {
                self.controls.sheet = Some((n, img))
            } else if n < 0 {
                self.controls.chapter_art.retain(|(_, idx)| *idx != -n - 1);
            } else {
                self.controls.tiles = Value::Null
            }
        }
    }
    pub fn auto_skip(&mut self, intro: bool, credits: bool) {
        if self.paused || self.closing || !self.ready || !(intro || credits) {
            return;
        }
        if let Some((kind, end)) = self.segment() {
            if ((intro && kind == "Intro") || (credits && kind == "Credits"))
                && !self.controls.skipped.contains(&end)
                && (self.duration <= 0 || end <= self.duration.saturating_add(10_000_000))
            {
                self.controls.skipped.push(end);
                let _ = self.tx.send(format!("seek {} absolute", end as f64 / 1e7));
            }
        }
    }
    fn segment(&self) -> Option<(String, i64)> {
        self.controls.skip.iter().find_map(|s| {
            let end = num(s, "EndTicks");
            let kind = txt(s, "Type");
            (s["StartTicks"]
                .as_i64()
                .is_some_and(|start| start >= 0 && self.pos >= start)
                && self.pos < end
                && matches!(kind, "Intro" | "Outro" | "Recap" | "Credits"))
            .then(|| {
                (
                    if kind == "Outro" {
                        "Credits".into()
                    } else {
                        kind.into()
                    },
                    end,
                )
            })
        })
    }
    unsafe fn mini(&mut self) {
        self.controls.preview.hide();
        let h = GetParent(self.host);
        if let Some(p) = self.controls.mini.take() {
            self.reset_pip();
            self.motion();
            SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            SetWindowPlacement(h, &p);
            return;
        }
        if self.full.is_some() {
            self.toggle()
        }
        let mut p = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as _,
            ..Default::default()
        };
        let mut m = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        if GetWindowPlacement(h, &mut p) == 0
            || GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m) == 0
        {
            return;
        }
        self.controls.mini = Some(p);
        self.start_compact_overlay();
        ShowWindow(h, SW_RESTORE);
        SetWindowPos(
            h,
            HWND_TOPMOST,
            m.rcWork.right - scale::px(534),
            m.rcWork.bottom - scale::px(350),
            scale::px(512),
            scale::px(326),
            SWP_FRAMECHANGED,
        );
    }
    unsafe fn thumbnail(&mut self, dc: HDC, ticks: i64, dest: Box4) -> bool {
        let t = &self.controls.tiles;
        let Some((page, col, row)) = tile(t, ticks) else {
            // Negative sheet numbers reserve a separate namespace for chapter stills.
            let Some(&(_, index)) = self
                .controls
                .chapter_art
                .iter()
                .rev()
                .find(|(start, _)| *start <= ticks)
            else {
                return false;
            };
            let page = -index - 1;
            if let Some((_, img)) = self.controls.sheet.as_ref().filter(|s| s.0 == page) {
                img.show(dc, dest);
                return true;
            }
            if self.controls.loading.is_none() {
                if let (Some(api), Some(tx)) =
                    (self.controls.api.clone(), self.controls.events.clone())
                {
                    self.controls.loading = Some(page);
                    let id = self.controls.id.clone();
                    thread::spawn(move || {
                        let path = format!(
                            "/Items/{}/Images/Chapter/{index}?maxWidth=384&quality=85",
                            enc(&id)
                        );
                        let _ = tx.send(Msg::Sheet(id, page, hub::artwork(&api, &path)));
                    });
                }
            }
            return false;
        };
        let (w, h) = (num(t, "Width"), num(t, "Height"));
        if let Some((_, img)) = self.controls.sheet.as_ref().filter(|s| s.0 == page) {
            img.tile(dc, dest, [(col * w) as _, (row * h) as _, w as _, h as _]);
            return true;
        }
        if self.controls.loading.is_none() {
            if let (Some(api), Some(tx)) = (self.controls.api.clone(), self.controls.events.clone())
            {
                self.controls.loading = Some(page);
                let id = self.controls.id.clone();
                thread::spawn(move || {
                    let b = api
                        .raw(
                            &format!("/Videos/{}/Trickplay/{w}/{page}.jpg", enc(&id)),
                            None,
                        )
                        .unwrap_or_default();
                    let _ = tx.send(Msg::Sheet(id, page, b));
                });
            }
        }
        false
    }
}
fn tile(t: &Value, ticks: i64) -> Option<(i64, i64, i64)> {
    let (x, y, ms) = (
        num(t, "TileWidth"),
        num(t, "TileHeight"),
        num(t, "Interval"),
    );
    if !(1..=100).contains(&x)
        || !(1..=100).contains(&y)
        || ms <= 0
        || num(t, "Width") <= 0
        || num(t, "Height") <= 0
    {
        return None;
    }
    let i = (ticks / 10000 / ms).clamp(0, (num(t, "ThumbnailCount") - 1).max(0));
    Some((i / (x * y), i % x, i / x % y))
}
fn following(eps: &[Value], id: &str) -> Option<Value> {
    let idx = eps.iter().position(|v| txt(v, "Id") == id)?;
    eps[idx + 1..]
        .iter()
        .find(|v| {
            v["IsMissing"] != true
                && txt(v, "LocationType") != "Virtual"
                && v["ParentIndexNumber"] != 0
        })
        .cloned()
}
#[test]
fn metadata() {
    assert_eq!(
        tile(
            &json!({"Width":320,"Height":180,"Interval":10000,"TileWidth":5,"TileHeight":5,"ThumbnailCount":100}),
            3100000000
        ),
        Some((1, 1, 1))
    );
    assert_eq!(
        following(
            &[
                json!({"Id":"a"}),
                json!({"IsMissing":true}),
                json!({"Id":"b"})
            ],
            "a"
        )
        .unwrap()["Id"],
        "b"
    );
}
