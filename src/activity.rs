use super::*;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Stream {
    pub user: String,
    pub title: String,
    pub device: String,
    pub method: String,
    pub paused: bool,
    pub position: i64,
    pub duration: i64,
}
#[derive(Default)]
pub struct Snapshot {
    pub admin: bool,
    pub streams: Vec<Stream>,
}
fn fallback(s: &str, other: &str) -> String {
    if s.is_empty() {
        other.into()
    } else {
        s.into()
    }
}
fn snapshot(admin: bool, own: &str, sessions: &Value) -> Res<Snapshot> {
    let sessions = sessions
        .as_array()
        .ok_or("Unexpected session response from Jellyfin.")?;
    let mut streams = Vec::new();
    for s in sessions {
        // Even if a server returns more sessions than requested, never display
        // other users' playback to a non-administrator.
        if !admin && (own.is_empty() || !txt(s, "UserId").eq_ignore_ascii_case(own)) {
            continue;
        }
        let item = &s["NowPlayingItem"];
        if !item.is_object() || txt(item, "Name").is_empty() {
            continue;
        }
        let state = &s["PlayState"];
        let method = match txt(state, "PlayMethod") {
            "DirectPlay" => "Direct Play",
            "DirectStream" => "Direct Stream",
            "Transcode" => "Transcoding",
            _ => "Playback",
        };
        let title = if txt(item, "Type") == "Episode" && !txt(item, "SeriesName").is_empty() {
            format!("{}  /  {}", txt(item, "SeriesName"), ui::title(item))
        } else {
            ui::title(item)
        };
        let client = fallback(txt(s, "Client"), "Unknown client");
        let device = txt(s, "DeviceName");
        streams.push(Stream {
            user: fallback(txt(s, "UserName"), "Unknown user"),
            title,
            device: if device.is_empty() || device == client {
                client
            } else {
                format!("{client}  ·  {device}")
            },
            method: method.into(),
            paused: state["IsPaused"] == true,
            position: num(state, "PositionTicks").max(0),
            duration: num(item, "RunTimeTicks").max(0),
        });
    }
    streams.sort_by(|a, b| {
        a.paused
            .cmp(&b.paused)
            .then(a.user.to_lowercase().cmp(&b.user.to_lowercase()))
            .then(a.title.cmp(&b.title))
    });
    Ok(Snapshot { admin, streams })
}
fn fetch(api: &Api) -> Res<Snapshot> {
    let user = api.get("/Users/Me")?;
    let admin = user["Policy"]["IsAdministrator"]
        .as_bool()
        .ok_or("Jellyfin did not return your account permissions.")?;
    let sessions = api.get("/Sessions?activeWithinSeconds=300")?;
    snapshot(admin, &api.user, &sessions)
}
pub fn dashboard_url(base: &str) -> String {
    format!("{}/web/index.html#/dashboard", base.trim_end_matches('/'))
}
#[derive(Default)]
pub struct Activity {
    pub open: bool,
    pub popover: bool,
    serial: u64,
    pending: bool,
    last: Option<Instant>,
    pub snapshot: Option<Snapshot>,
    error: String,
    page: usize,
}
impl Activity {
    pub fn close(&mut self) {
        let serial = self.serial.wrapping_add(1);
        *self = Self {
            serial,
            ..Default::default()
        };
    }
    pub fn begin(&mut self, api: Api, tx: Sender<Msg>) {
        self.close();
        self.open = true;
        self.refresh(api, tx);
    }
    pub fn refresh(&mut self, api: Api, tx: Sender<Msg>) {
        if !self.open || self.pending {
            return;
        }
        self.pending = true;
        self.last = Some(Instant::now());
        let serial = self.serial;
        thread::spawn(move || {
            let _ = tx.send(Msg::Activity(serial, fetch(&api)));
        });
    }
    pub fn due(&self) -> bool {
        self.open
            && !self.pending
            && self
                .last
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(10))
    }
    pub fn result(&mut self, serial: u64, result: Res<Snapshot>) {
        if !self.open || serial != self.serial {
            return;
        }
        self.pending = false;
        self.last = Some(Instant::now());
        match result {
            Ok(data) => {
                self.snapshot = Some(data);
                self.error.clear();
            }
            Err(error) => {
                self.snapshot = None;
                self.error = error;
            }
        }
    }
    pub fn shift(&mut self, amount: i32) {
        self.page = self.page.saturating_add_signed(amount as isize);
    }
}
fn time(ticks: i64) -> String {
    let seconds = ticks.max(0) / 10_000_000;
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}
impl Ui {
    pub unsafe fn activity_view(&mut self, d: &Brush, width: i32, height: i32) {
        for edit in self.edits {
            ShowWindow(edit, SW_HIDE);
        }
        style::matte_canvas(d, [0, 0, width, height], false);
        let x = (width / 28).clamp(28, 90);
        let span = width - x * 2;
        self.icon_button(d, [x, 17, 44, 44], 0xe72b, Act::Back);
        d.logo(x + 58, 20);
        d.label(
            [x + 210, 10, span - 350, 57],
            "Server activity",
            22,
            FG,
            true,
            false,
        );
        d.panel([x, 79, span, 1], PANEL, 0);
        let admin = self.activity.snapshot.as_ref().is_some_and(|s| s.admin);
        let subtitle = if admin {
            "Active playback across your Jellyfin server"
        } else {
            "Playback visible to your Jellyfin account"
        };
        d.label([x, 99, span - 148, 48], "Now playing", 32, FG, true, false);
        d.label([x, 148, span - 40, 30], subtitle, 16, DIM, false, false);
        self.button(
            d,
            [width - x - 124, 104, 124, 42],
            if self.activity.pending {
                "Refreshing…"
            } else {
                "Refresh"
            },
            Act::ActivityRefresh,
            false,
        );
        if !self.activity.error.is_empty() {
            style::matte(d, [x, 188, span, 100], style::CARD_CORNER, false);
            d.label(
                [x + 20, 198, span - 40, 35],
                "Unable to load server activity",
                21,
                FG,
                true,
                false,
            );
            d.label(
                [x + 20, 236, span - 40, 40],
                &self.activity.error,
                16,
                DIM,
                false,
                false,
            );
            return;
        }
        let Some(data) = self.activity.snapshot.as_ref() else {
            d.label(
                [x, 200, span, 65],
                "Loading server activity…",
                19,
                DIM,
                false,
                false,
            );
            return;
        };
        let count = data.streams.len();
        let playing = data.streams.iter().filter(|s| !s.paused).count();
        let transcoding = data
            .streams
            .iter()
            .filter(|s| s.method == "Transcoding")
            .count();
        let metrics = [
            (playing, "Playing"),
            (count - playing, "Paused"),
            (transcoding, "Transcoding"),
        ];
        let gap = 14;
        let cw = (span - gap * 2) / 3;
        for (i, (value, label)) in metrics.into_iter().enumerate() {
            let a = x + i as i32 * (cw + gap);
            style::matte(d, [a, 192, cw, 84], style::CARD_CORNER, false);
            d.label(
                [a + 18, 198, cw - 36, 43],
                &value.to_string(),
                32,
                accent(),
                true,
                false,
            );
            d.label([a + 18, 240, cw - 36, 27], label, 15, DIM, false, false);
        }
        let y = 294;
        if count == 0 {
            style::matte(d, [x, y, span, 112], style::CARD_CORNER, false);
            d.label(
                [x + 20, y + 14, span - 40, 42],
                "Nothing playing right now",
                23,
                FG,
                true,
                false,
            );
            d.label(
                [x + 20, y + 58, span - 40, 35],
                "This view refreshes automatically every 10 seconds.",
                16,
                DIM,
                false,
                false,
            );
            return;
        }
        let cols = if span >= 1260 { 2 } else { 1 };
        let row = 132;
        let rows = ((height - y - 60) / row).max(1) as usize;
        let cap = rows * cols;
        let pages = count.div_ceil(cap);
        self.activity.page = self.activity.page.min(pages - 1);
        let cw = (span - gap * (cols as i32 - 1)) / cols as i32;
        for (i, s) in data
            .streams
            .iter()
            .skip(self.activity.page * cap)
            .take(cap)
            .enumerate()
        {
            let a = x + (i % cols) as i32 * (cw + gap);
            let b = y + (i / cols) as i32 * row;
            let badge = if s.paused { "Paused" } else { "Playing" };
            style::matte(d, [a, b, cw, row - 12], style::CARD_CORNER, false);
            d.panel(
                [a + 14, b + 16, 7, 7],
                if s.paused { DIM } else { accent() },
                7,
            );
            d.label(
                [a + 28, b + 6, cw - 170, 30],
                &s.user,
                16,
                accent(),
                true,
                false,
            );
            d.label([a + cw - 126, b + 6, 110, 30], badge, 15, DIM, true, true);
            d.label([a + 16, b + 32, cw - 32, 31], &s.title, 20, FG, true, false);
            d.label(
                [a + 16, b + 64, cw - 32, 23],
                &format!("{}  ·  {}", s.device, s.method),
                15,
                DIM,
                false,
                false,
            );
            let bar = cw - 190;
            let progress = if s.duration > 0 {
                (s.position as f64 / s.duration as f64).clamp(0., 1.)
            } else {
                0.
            };
            d.panel([a + 16, b + 99, bar, 4], TRACK, 4);
            if progress > 0. {
                d.panel(
                    [a + 16, b + 99, (bar as f64 * progress) as i32, 4],
                    accent(),
                    4,
                );
            }
            let duration = if s.duration > 0 {
                time(s.duration)
            } else {
                "—".into()
            };
            d.label(
                [a + cw - 166, b + 87, 150, 28],
                &format!("{} / {}", time(s.position), duration),
                14,
                DIM,
                false,
                true,
            );
        }
        let footer = height - 48;
        d.label(
            [x, footer, span - 270, 36],
            &format!(
                "{} active session{}  ·  Refreshes every 10s",
                count,
                if count == 1 { "" } else { "s" }
            ),
            14,
            DIM,
            false,
            false,
        );
        if pages > 1 {
            if self.activity.page > 0 {
                self.button(
                    d,
                    [width - x - 224, footer, 68, 36],
                    "Prev",
                    Act::ActivityPage(-1),
                    false,
                );
            }
            d.label(
                [width - x - 150, footer, 76, 36],
                &format!("{} / {}", self.activity.page + 1, pages),
                15,
                FG,
                true,
                true,
            );
            if self.activity.page + 1 < pages {
                self.button(
                    d,
                    [width - x - 68, footer, 68, 36],
                    "Next",
                    Act::ActivityPage(1),
                    false,
                );
            }
        }
    }
}
#[test]
fn sessions_filter_and_progress() {
    let sessions = json!([
        {"UserId":"me","UserName":"Viewer","Client":"Fynvi","DeviceName":"PC","PlayState":{"PositionTicks":600000000,"PlayMethod":"DirectPlay"},"NowPlayingItem":{"Name":"Pilot","SeriesName":"A Series","Type":"Episode","IndexNumber":1,"ParentIndexNumber":2,"RunTimeTicks":1200000000i64}},
        {"UserId":"other","UserName":"Another","PlayState":{"IsPaused":true,"PlayMethod":"Transcode"},"NowPlayingItem":{"Name":"Film"}},
        {"UserId":"me","UserName":"Viewer","NowPlayingItem":null}
    ]);
    let own = snapshot(false, "me", &sessions).unwrap();
    assert_eq!(own.streams.len(), 1);
    assert_eq!(own.streams[0].title, "A Series  /  S02 E01   Pilot");
    assert_eq!(time(own.streams[0].position), "1:00");
    let all = snapshot(true, "me", &sessions).unwrap();
    assert_eq!(all.streams.len(), 2);
    assert_eq!(all.streams[1].method, "Transcoding");
    assert!(all.streams[1].paused);
    assert!(snapshot(false, "", &sessions).unwrap().streams.is_empty());
    assert!(snapshot(true, "me", &json!({})).is_err());
    assert_eq!(
        dashboard_url("https://example.org/jellyfin/"),
        "https://example.org/jellyfin/web/index.html#/dashboard"
    );
}
#[test]
fn authenticated_activity_requests() {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };
    for admin in [true, false] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let worker = thread::spawn(move || {
            for (path, response) in [
                ("/Users/Me", json!({"Policy":{"IsAdministrator":admin}})),
                (
                    "/Sessions?activeWithinSeconds=300",
                    json!([
                        {"UserId":"me","NowPlayingItem":{"Name":"Own film"}},
                        {"UserId":"other","NowPlayingItem":{"Name":"Other film"}}
                    ]),
                ),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut request = String::new();
                let mut reader = BufReader::new(&stream);
                while !request.ends_with("\r\n\r\n") {
                    if reader.read_line(&mut request).unwrap() == 0 {
                        break;
                    }
                }
                assert!(request.starts_with(&format!("GET {path} HTTP/")));
                assert!(request.to_ascii_lowercase().contains("authorization:"));
                assert!(request.contains("dummy"));
                assert!(!request.lines().next().unwrap().contains("dummy"));
                let body = response.to_string();
                write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let api = Api {
            base,
            user: "me".into(),
            token: "dummy".into(),
            ..Default::default()
        };
        let result = fetch(&api).unwrap();
        assert_eq!(result.admin, admin);
        assert_eq!(result.streams.len(), if admin { 2 } else { 1 });
        worker.join().unwrap();
    }
}
#[test]
fn ignores_closed_or_old_refresh() {
    let mut a = Activity {
        open: true,
        pending: true,
        ..Default::default()
    };
    let old = a.serial;
    a.close();
    a.open = true;
    a.pending = true;
    a.result(old, Ok(Snapshot::default()));
    assert!(a.snapshot.is_none());
    assert!(a.pending);
    a.result(a.serial, Ok(Snapshot::default()));
    assert!(a.snapshot.is_some());
    assert!(!a.pending);
}

impl Ui {
    pub unsafe fn activity_popover(&mut self, d: &Brush, w: i32, h: i32) {
        let pw = (w - 40).min(440);
        let x = (w - (w / 40).clamp(20, 86).max(130) - pw).max(20);
        let y = 76;
        let rows = ((h - y - 100) / 86).clamp(1, 5) as usize;
        let n = self
            .activity
            .snapshot
            .as_ref()
            .map_or(0, |s| s.streams.len());
        let count = n.min(rows);
        let max = n.saturating_sub(count);
        self.activity.page = self.activity.page.min(max);
        let ph = 112 + (count.max(1) as i32) * 86;
        let streams = self
            .activity
            .snapshot
            .as_ref()
            .map(|s| {
                s.streams
                    .iter()
                    .skip(self.activity.page)
                    .take(count)
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        self.hits.clear();
        self.hits.push(([0, 77, w, h - 77], Act::Back));
        self.hits.push(([0, 0, w, 76], Act::Back));
        style::frosted(d, [x, y, pw, ph], style::GLASS_CORNER);
        d.label(
            [x + 19, y + 8, pw - 108, 32],
            "Server activity",
            20,
            FG,
            true,
            false,
        );
        d.label(
            [x + 19, y + 41, pw - 108, 22],
            &match n {
                0 => String::new(),
                1 => "1 active stream".into(),
                n => format!("{n} active streams"),
            },
            14,
            DIM,
            false,
            false,
        );
        self.icon_button(
            d,
            [x + pw - 88, y + 12, 34, 34],
            0xe72c,
            Act::ActivityRefresh,
        );
        self.icon_button(d, [x + pw - 46, y + 12, 34, 34], 0xe711, Act::Back);
        if streams.is_empty() {
            let msg = if self.activity.pending {
                "Loading activity…"
            } else if !self.activity.error.is_empty() {
                "Unable to load activity. Try refresh."
            } else {
                "No active streams"
            };
            d.label([x + 16, y + 68, pw - 32, 72], msg, 16, DIM, false, true);
        }
        for (i, s) in streams.iter().enumerate() {
            let yy = y + 69 + i as i32 * 86;
            d.panel(
                [x + 16, yy, pw - 32, 1],
                style::mix(style::palette().2, FG, 13),
                0,
            );
            d.label([x + 19, yy + 4, pw - 38, 24], &s.user, 17, FG, true, false);
            d.label(
                [x + 19, yy + 28, pw - 38, 21],
                &s.title,
                15,
                FG,
                false,
                false,
            );
            d.label(
                [x + 19, yy + 50, pw - 38, 20],
                &format!(
                    "{} · {}{}",
                    s.device,
                    s.method,
                    if s.paused { " · Paused" } else { "" }
                ),
                13,
                DIM,
                false,
                false,
            );
            let len = pw - 38;
            d.panel([x + 19, yy + 74, len, 4], TRACK, 4);
            if s.duration > 0 {
                d.panel(
                    [
                        x + 19,
                        yy + 74,
                        (len as i64 * s.position.min(s.duration) / s.duration) as i32,
                        4,
                    ],
                    accent(),
                    4,
                );
            }
        }
        self.button(
            d,
            [x + 16, y + ph - 40, pw - 105, 30],
            "View all activity",
            Act::ServerActivity,
            false,
        );
        if max > 0 {
            self.icon_button(
                d,
                [x + pw - 78, y + ph - 40, 32, 30],
                0xe76b,
                Act::ActivityPage(-1),
            );
            self.icon_button(
                d,
                [x + pw - 39, y + ph - 40, 32, 30],
                0xe76c,
                Act::ActivityPage(1),
            );
        }
    }
}
