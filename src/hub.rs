use super::*;
use std::{
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};
// Existing Luma installations retain their profile in place. In particular,
// WebView2 cookies and DPAPI session bytes must remain under the same user.
fn select_root(base: &std::path::Path, exists: impl Fn(&std::path::Path) -> bool) -> PathBuf {
    let current = base.join("Fynvi");
    let previous = base.join("Luma");
    if exists(&current) || !exists(&previous) {
        current
    } else {
        previous
    }
}
fn alpha_root(base: &std::path::Path) -> PathBuf {
    base.join("Fynvi Alpha")
}
pub fn root() -> PathBuf {
    static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
        if !env!("CARGO_PKG_VERSION_PRE").is_empty() {
            alpha_root(&base)
        } else {
            select_root(&base, |p| p.is_dir())
        }
    })
    .clone()
}
#[test]
fn rebrand_profile_root() {
    let base = std::path::Path::new("profiles");
    assert_eq!(select_root(base, |_| false), base.join("Fynvi"));
    assert_eq!(
        select_root(base, |p| p.ends_with("Luma")),
        base.join("Luma")
    );
    assert_eq!(select_root(base, |_| true), base.join("Fynvi"));
    assert_eq!(alpha_root(base), base.join("Fynvi Alpha"));
}
pub fn key(a: &Api) -> String {
    hash((a.base.as_str(), a.user.as_str()))
}
pub(crate) fn hash(v: impl Hash) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    format!("{:016x}", h.finish())
}
/// Jellyfin's image tags change whenever the server replaces its artwork.
/// Include them in both RAM and disk cache keys.
pub(crate) fn image_path(v: &Value, kind: &str, query: &str) -> String {
    let tag = if kind == "Backdrop/0" {
        v["BackdropImageTags"][0].as_str()
    } else {
        v["ImageTags"][kind].as_str()
    };
    tagged_image(txt(v, "Id"), kind, query, tag)
}
pub(crate) fn tagged_image(id: &str, kind: &str, query: &str, tag: Option<&str>) -> String {
    let path = format!("/Items/{}/Images/{kind}?{query}", enc(id));
    match tag.filter(|t| !t.is_empty()) {
        Some(t) => format!("{path}&tag={}", enc(t)),
        None => path,
    }
}
pub(crate) fn online_key(path: &str) -> String {
    let day = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 86400;
    format!("{path}&fynviOnline={day}")
}
/// Accept only image paths on TMDB's HTTPS CDN. Never send a Jellyfin token
/// to a remote provider, follow redirects, or contact arbitrary hosts.
fn tmdb_poster_path(url: &str, width: u32) -> Option<String> {
    let rest = url.strip_prefix("https://image.tmdb.org/t/p/")?;
    let (size, name) = rest.split_once('/')?;
    if !(size == "original"
        || size
            .strip_prefix('w')
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())))
        || name.len() > 160
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        || !name.ends_with(".jpg")
    {
        return None;
    }
    Some(format!(
        "/t/p/{}/{name}",
        if width > 500 { "w780" } else { "w500" }
    ))
}
fn online_poster(api: &Api, path: &str) -> Vec<u8> {
    let Some((item, _)) = path
        .strip_prefix("/Items/")
        .and_then(|s| s.split_once("/Images/Primary?"))
    else {
        return vec![];
    };
    // A permission failure here is optional and must not expire the real session.
    let mut lookup = api.clone();
    lookup.expired = Default::default();
    let data = lookup
        .get(&format!(
            "/Items/{item}/RemoteImages?type=Primary&limit=20&includeAllLanguages=false"
        ))
        .unwrap_or(Value::Null);
    let width = path
        .split("maxWidth=")
        .nth(1)
        .and_then(|s| s.split('&').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(400);
    let remote = data["Images"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|v| tmdb_poster_path(txt(v, "Url"), width));
    // Connected Seerr is an alternative source when the server's remote image
    // endpoint requires administrator access. It uses existing credentials.
    let remote = remote.or_else(|| {
        let options: Value =
            serde_json::from_slice(&fs::read(root().join("options.json")).ok()?).ok()?;
        let url = txt(&options, "seerr");
        if url.is_empty() || lookup.cancelled() {
            return None;
        }
        let id = item;
        // Jellyfin item IDs in this route are UUIDs; refuse anything else.
        if !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
            return None;
        }
        let poster = services::poster(&lookup, url, id)?;
        tmdb_poster_path(&poster, width)
    });
    let Some(remote) = remote else { return vec![] };
    let bytes = Api::online_image(&remote, api.cancel.clone()).unwrap_or_default();
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        bytes
    } else {
        vec![]
    }
}
#[test]
fn artwork_revision_and_remote_safety() {
    let a = json!({"Id":"film","ImageTags":{"Primary":"old","Logo":"logo"},"BackdropImageTags":["back"]});
    let mut b = a.clone();
    b["ImageTags"]["Primary"] = json!("new");
    assert_ne!(
        image_path(&a, "Primary", "maxWidth=400"),
        image_path(&b, "Primary", "maxWidth=400")
    );
    assert_eq!(
        image_path(&a, "Logo", "format=Png"),
        "/Items/film/Images/Logo?format=Png&tag=logo"
    );
    assert!(image_path(&a, "Backdrop/0", "maxWidth=1920").ends_with("&tag=back"));
    assert_eq!(
        tmdb_poster_path("https://image.tmdb.org/t/p/original/abc.jpg", 400).as_deref(),
        Some("/t/p/w500/abc.jpg")
    );
    assert!(
        tmdb_poster_path("https://image.tmdb.org.evil.test/t/p/original/abc.jpg", 400).is_none()
    );
    assert!(tmdb_poster_path("https://image.tmdb.org/t/p/original/../abc.jpg", 400).is_none());
}
pub fn artwork(api: &Api, path: &str) -> Vec<u8> {
    if cfg!(test) {
        return api.raw(path, None).unwrap_or_default();
    }
    let dir = root().join("Artwork").join(key(api));
    let file = dir.join(hash(path));
    if let Ok(m) = fs::metadata(&file) {
        if m.len() < 24_000_000
            && m.modified()
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|e| e.as_secs() < if m.len() == 0 { 1800 } else { 604800 })
        {
            if let Ok(bytes) = fs::read(&file) {
                return bytes;
            }
        }
    }
    let online = path.split_once("&fynviOnline=").map(|(path, _)| path);
    let bytes = if let Some(path) = online {
        online_poster(api, path)
    } else {
        api.raw(path, None).unwrap_or_default()
    };
    // Cache missing online artwork too, so unavailable providers don't get
    // requested on every library navigation. The dated key expires daily.
    if !api.cancelled() && (!bytes.is_empty() || online.is_some()) {
        let _ = fs::create_dir_all(&dir);
        let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
        if fs::write(&tmp, &bytes).is_ok() {
            let _ = fs::rename(&tmp, &file);
        }
        static WRITES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        if WRITES
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            .is_multiple_of(64)
        {
            let mut files: Vec<_> = fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|f| {
                    if f.path().extension().is_some() {
                        return None;
                    }
                    let m = f.metadata().ok()?;
                    Some((m.modified().ok()?, m.len(), f.path()))
                })
                .collect();
            files.sort();
            let mut size = 0;
            for (i, (_, n, p)) in files.into_iter().rev().enumerate() {
                size += n;
                if i >= 4096 || size > 256 * 1024 * 1024 {
                    let _ = fs::remove_file(p);
                }
            }
        }
    }
    bytes
}
// A positive disk entry which cannot be decoded should not poison future retries.
pub fn invalidate_artwork(api: &Api, path: &str) {
    if !cfg!(test) {
        let _ = fs::remove_file(root().join("Artwork").join(key(api)).join(hash(path)));
    }
}
#[test]
fn recent_detail_limit() {
    let mut hub = Hub::default();
    for i in 0..5 {
        hub.data = json!({"item":{"Id":i.to_string()},"similar":[]});
        hub.season = i;
        hub.retain_detail();
        assert!(hub.data.is_null());
    }
    assert_eq!(hub.recent_details.len(), 3);
    assert_eq!(hub.recent_details[0].2, 4);
    assert_eq!(hub.recent_details[2].2, 2);
    assert!(!hub.enabled("auto_intro") || hub.config["auto_intro"] == true);
}
pub struct Hub {
    pub services: services::State,
    pub profile_name: String,
    pub ctx: context::Context,
    pub fx: style::Effects,
    pub config: Value,
    pub tab: usize,
    pub season: i64,
    pub locate_episode: Option<String>,
    pub origin: Option<Box4>,
    pub offset: usize,
    pub data: Value,
    pub history: Vec<Value>,
    pub recent_details: Vec<(Instant, Value, i64, usize, usize)>,
    pub since: Instant,
    pub last_move: Instant,
    pub seerr: bool,
    pub pending: Option<(Value, Instant)>,
    pub editing: String,
    pub serial: u64,
    detail_cancel: Arc<AtomicBool>,
    pub hidden: bool,
}
/// Read the settings, which also hold the watchlist. A damaged file is set
/// aside, never overwritten, and the copy from the last good start is used.
fn load_config(file: &Path) -> Value {
    let parse = |b: &[u8]| {
        serde_json::from_slice::<Value>(b)
            .ok()
            .filter(Value::is_object)
    };
    let backup = file.with_extension("backup.json");
    let saved = fs::read(&backup).ok();
    let bytes = match fs::read(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return json!({}),
        read => read.unwrap_or_default(),
    };
    if let Some(config) = parse(&bytes) {
        if saved.as_deref() != Some(&bytes[..]) {
            let _ = session::atomic_write(&backup, &bytes);
        }
        return config;
    }
    crate::diagnostics::event("settings_recovered");
    let _ = fs::rename(file, file.with_extension("damaged.json"));
    let Some((config, good)) = saved.and_then(|b| Some((parse(&b)?, b))) else {
        return json!({});
    };
    let _ = session::atomic_write(file, &good);
    config
}
#[test]
fn engine_damaged_settings_are_kept_and_restored() {
    let dir = std::env::temp_dir().join(format!("fynvi-settings-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("options.json");
    let damaged = dir.join("options.damaged.json");
    assert_eq!(load_config(&file), json!({}));
    // Damaged before any good copy exists: defaults, with the original kept.
    fs::write(&file, b"{\"watchl").unwrap();
    assert_eq!(load_config(&file), json!({}));
    assert_eq!(fs::read(&damaged).unwrap(), b"{\"watchl");
    let good = json!({"watchlist":{"a":[{"Id":"1"}]}});
    fs::write(&file, good.to_string()).unwrap();
    assert_eq!(load_config(&file), good);
    for bad in [&good.to_string().as_bytes()[..12], b"", b"[]"] {
        fs::write(&file, bad).unwrap();
        assert_eq!(load_config(&file), good);
        assert_eq!(fs::read(&damaged).unwrap(), bad);
        // Restored on disk too, so the next start does not fall to defaults.
        assert_eq!(load_config(&file), good);
    }
    fs::remove_dir_all(dir).unwrap();
}
impl Default for Hub {
    fn default() -> Self {
        let mut config = if cfg!(test) {
            json!({})
        } else {
            load_config(&root().join("options.json"))
        };
        if !config["seerr"].is_string() {
            config["seerr"] = json!("");
        }
        style::apply(&config);
        Self {
            config,
            fx: Default::default(),
            ctx: Default::default(),
            profile_name: String::new(),
            services: Default::default(),
            tab: 0,
            season: -1,
            locate_episode: None,
            origin: None,
            offset: 0,
            data: Value::Null,
            history: vec![],
            recent_details: vec![],
            since: Instant::now(),
            last_move: Instant::now(),
            seerr: false,
            pending: None,
            editing: String::new(),
            serial: 0,
            detail_cancel: Default::default(),
            hidden: false,
        }
    }
}
impl Hub {
    /// Stop the previous title page's remaining requests and ignore its result.
    pub fn end_detail_load(&mut self) {
        self.detail_cancel.store(true, Ordering::Release);
        self.detail_cancel = Default::default();
        self.serial = self.serial.wrapping_add(1);
    }
    pub fn retain_detail(&mut self) {
        let data = self.data.take();
        if data["item"]["Id"].is_string()
            && data["similar"].is_array()
            && data["episodes_error"].is_null()
            && data["item_error"].is_null()
            && data["episodes"].as_array().is_none_or(|e| e.len() <= 600)
        {
            self.recent_details
                .retain(|(_, v, ..)| v["item"]["Id"] != data["item"]["Id"]);
            self.recent_details.insert(
                0,
                (Instant::now(), data, self.season, self.tab, self.offset),
            );
            self.recent_details.truncate(3);
        }
    }
    pub fn save(&self) {
        if !cfg!(test) {
            let _ = fs::create_dir_all(root());
            let _ = session::atomic_write(
                &root().join("options.json"),
                self.config.to_string().as_bytes(),
            );
        }
    }
    pub fn enabled(&self, k: &str) -> bool {
        self.config[k].as_bool().unwrap_or(!matches!(
            k,
            "discord"
                | "windows_media"
                | "trakt_sync"
                | "discord_private"
                | "discord_art"
                | "auto_intro"
                | "auto_credits"
                | "auto_cinema"
                | "preview_updates"
        ))
    }
    pub fn saved(&self, api: &Api) -> Vec<Value> {
        self.config["watchlist"][key(api)]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }
}

pub fn detail(api: &Api, v: &Value) -> Value {
    let id = enc(txt(v, "Id"));
    let u = &api.user;
    let loaded = api
        .get(&format!("/Users/{u}/Items/{id}"))
        .or_else(|_| api.get(&format!("/Items/{id}?UserId={u}")))
        .ok()
        .filter(|d| d["Id"].is_string());
    let mut result = json!({"item":loaded.as_ref().unwrap_or(v)});
    if loaded.is_none() {
        result["item_error"] = json!("Could not load full title details.");
    }
    if txt(v, "Type") == "Series" {
        match api.list_checked(&format!(
            "/Shows/{id}/Episodes?UserId={u}&IsMissing=false&Fields=Overview,MediaStreams"
        )) {
            Ok(items) => result["episodes"] = json!(items),
            Err(_) => result["episodes_error"] = json!("Could not load episodes."),
        }
    }
    let similar = if txt(v, "Type") == "Person" {
        api.list_checked(&format!("/Items?PersonIds={id}&Recursive=true&UserId={u}&IncludeItemTypes=Movie,Series&EnableUserData=true&Fields=Overview,Genres,ItemCounts&Limit=60"))
    } else {
        api.list_checked(&format!(
            "/Items/{id}/Similar?UserId={u}&EnableUserData=true&Fields=Overview,Genres,ItemCounts,MediaStreams&Limit=24"
        ))
    };
    match similar {
        Ok(items) => result["similar"] = json!(items),
        Err(_) => result["similar_error"] = json!("Could not load related titles."),
    }
    result
}

#[test]
fn refinement_detail_failure_is_not_empty() {
    let api = Api {
        cancel: Some(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(
            true,
        ))),
        ..Default::default()
    };
    let result = detail(&api, &json!({"Id":"series","Type":"Series"}));
    assert!(result["episodes_error"].is_string());
    assert!(result["episodes"].is_null());
}
#[test]
fn engine_leaving_a_title_cancels_its_load() {
    let mut hub = Hub::default();
    let (left, serial) = (hub.detail_cancel.clone(), hub.serial);
    hub.end_detail_load();
    assert!(left.load(Ordering::Acquire));
    assert!(!hub.detail_cancel.load(Ordering::Acquire));
    assert_ne!(hub.serial, serial);
}
impl Ui {
    pub fn show_detail(&mut self, v: Value) {
        let Some(mut api) = self.api.clone() else {
            return;
        };
        self.preview.clear();
        self.preview_manual = false;
        self.spotlight = None;
        if let Some(old) = self.detail.replace(v.clone()) {
            if txt(&old, "Id") != txt(&v, "Id") {
                self.hub.history.push(old)
            }
        }
        self.hub.origin = self
            .hits
            .iter()
            .find(|(_, a)| matches!(a,Act::Info(it)|Act::Open(it) if it["Id"]==v["Id"]))
            .map(|(r, _)| *r);
        self.hub.retain_detail();
        self.hub.offset = 0;
        self.hub.season = -1;
        self.hub.locate_episode = None;
        self.hub.tab = match txt(&v, "Type") {
            "Series" => 0,
            "Person" => 2,
            _ => 1,
        };
        if let Some(i) = self
            .hub
            .recent_details
            .iter()
            .position(|(stamp, data, ..)| {
                stamp.elapsed().as_secs() < 300 && data["item"]["Id"] == v["Id"]
            })
        {
            let (_, data, season, tab, offset) = self.hub.recent_details.remove(i);
            self.detail = Some(data["item"].clone());
            self.hub.data = data;
            self.hub.season = season;
            self.hub.tab = tab;
            self.hub.offset = offset;
        } else {
            self.hub.data = json!({"item":v});
        }
        if !style::reduced() {
            self.hub.fx.transition = Some(Instant::now())
        }
        self.hub.end_detail_load();
        api.cancel = Some(self.hub.detail_cancel.clone());
        let serial = self.hub.serial;
        let tx = self.tx.clone();
        if !api.base.is_empty() {
            thread::spawn(move || {
                let _ = tx.send(Msg::More(serial, detail(&api, &v)));
            });
        }
    }
    pub unsafe fn extra_panel(
        &mut self,
        d: &Brush,
        v: &Value,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) {
        let series = txt(v, "Type") == "Series";
        let person = txt(v, "Type") == "Person";
        let api = self.api.as_ref().unwrap();
        let saved = self.hub.config["watchlist"][key(api)]
            .as_array()
            .is_some_and(|list| list.iter().any(|a| a["Id"] == v["Id"]));
        let mut left = x;
        for (i, label) in [
            "Episodes",
            "Cast",
            if person { "Filmography" } else { "Similar" },
        ]
        .iter()
        .enumerate()
        {
            if (i == 0 && !series) || (person && i != 2) {
                continue;
            }
            let size = if width > 2000 { 21 } else { 17 };
            // The words start on the page's left edge, so the click area
            // reaches past it.
            let text = d.label_width(label, size, true) + 2;
            let tab = [left - 12, y, text + 24, 36];
            let selected = self.hub.tab == i;
            d.label(
                [left, y, text, 36],
                label,
                size,
                if selected || inside(tab, self.mouse) {
                    FG
                } else {
                    DIM
                },
                selected,
                true,
            );
            if selected {
                d.soft_panel(
                    [left + (text - 34) / 2, y + 34, 34, 3],
                    0xff000000 | accent(),
                    3,
                );
            }
            self.hits.push((tab, Act::Tab(i)));
            left += text + 32;
        }
        let fav = v["UserData"]["IsFavorite"] == true;
        if !person && (width + 2 * x < 1000 || txt(v, "Type") == "Episode") {
            self.button(
                d,
                [x + width - 286, y, 144, 36],
                if saved { "On watchlist" } else { "+ Watchlist" },
                Act::SaveTitle,
                saved,
            );
            self.button(
                d,
                [x + width - 134, y, 134, 36],
                if fav { "Favourited" } else { "Favourite" },
                Act::Favourite,
                fav,
            );
        }
        // Borrow the library metadata until pagination is resolved. Only the displayed
        // page needs owned values for hit targets.
        let source = match self.hub.tab {
            0 => self.hub.data["episodes"].as_array(),
            1 => v["People"].as_array(),
            _ => self.hub.data["similar"].as_array(),
        }
        .map(Vec::as_slice)
        .unwrap_or_default();
        let mut items: Vec<&Value> = source.iter().collect();
        if self.hub.tab == 0 && !items.is_empty() {
            if let Some(id) = self.hub.locate_episode.take() {
                if let Some(ep) = items.iter().find(|e| !id.is_empty() && txt(e, "Id") == id) {
                    self.hub.season = num(ep, "ParentIndexNumber");
                    self.hub.offset = items
                        .iter()
                        .filter(|e| num(e, "ParentIndexNumber") == self.hub.season)
                        .position(|e| txt(e, "Id") == id)
                        .unwrap_or(0)
                        .saturating_sub(1);
                }
            }
            if self.hub.season < 0 {
                self.hub.season = items
                    .iter()
                    .map(|e| num(e, "ParentIndexNumber"))
                    .filter(|n| *n > 0)
                    .min()
                    .unwrap_or(0);
            }
            items.retain(|e| num(e, "ParentIndexNumber") == self.hub.season);
        }
        let eps = self.hub.tab == 0;
        let cols = (width / if eps { 320 } else { 155 }).clamp(
            3,
            if self.hub.config["cinema"] == true {
                if eps {
                    4
                } else {
                    7
                }
            } else if eps {
                8
            } else {
                12
            },
        ) as usize;
        let total = items.len();
        let begin = self.hub.offset.min(total.saturating_sub(cols));
        let mut visible: Vec<Value> = items.into_iter().skip(begin).take(cols).cloned().collect();
        if eps && !source.is_empty() {
            let r = [left, y, 156, 36];
            let open = matches!(self.hub.ctx.popup, Some(context::Popup::Seasons(_)));
            style::optical(d, r, style::SMALL_CORNER, open || inside(r, self.mouse));
            d.label(
                [left + 6, y, 117, 36],
                &context::season_label(self.hub.season),
                16,
                FG,
                true,
                true,
            );
            d.glyph(
                [left + 120, y, 28, 36],
                if open { 0xe70e } else { 0xe70d },
                13,
                if open { accent() } else { FG },
            );
            self.hits.push((r, Act::Season));
        }
        if visible.is_empty() {
            let error = match self.hub.tab {
                0 => self.hub.data["episodes_error"].as_str(),
                1 => self.hub.data["item_error"].as_str(),
                _ => self.hub.data["similar_error"].as_str(),
            };
            if let Some(message) = error {
                d.label([x, y + 49, width, 32], message, 16, ALERT, false, false);
                if height >= 125 {
                    self.button(
                        d,
                        [x, y + 88, 112, 36],
                        "Try again",
                        Act::Info(v.clone()),
                        false,
                    );
                }
                return;
            }
            d.label(
                [x, y + 49, width, 32],
                if self.hub.data["similar"].is_null() && self.hub.data["similar_error"].is_null() {
                    "Loading…"
                } else {
                    "Nothing available for this title"
                },
                16,
                DIM,
                false,
                false,
            );
            return;
        }
        let step = (width + 14) / cols as i32;
        let h = (height
            - if eps && height >= 265 {
                158
            } else if eps {
                106
            } else {
                88
            })
        .clamp(
            48,
            if eps {
                ((step - 14) * 9 / 16).max(48)
            } else {
                230
            },
        );
        for (i, it) in visible.iter_mut().enumerate() {
            if self.hub.tab == 1 {
                it["Type"] = json!("Person");
            }
            let card = if eps {
                step - 14
            } else {
                (step - 14).min(h * 4 / 5).max(48)
            };
            let xx = x + i as i32 * step;
            let portrait = self.hub.tab == 1;
            // A name is centred under its portrait and may be wider than it.
            let tx = xx - if portrait { (step - 14 - card) / 2 } else { 0 };
            let slot = [tx, y + 49, step - 14, h + 32];
            let r = [xx, y + 49, card, if portrait { card } else { h }];
            let hot = inside(slot, self.mouse) || self.focused(slot);
            if portrait {
                let saved = d.round_clip(r, card);
                self.poster(d, r, it, false, false);
                d.unclip(saved);
            } else {
                if hot {
                    d.panel(
                        [xx - 2, y + 47, card + 4, h + 4],
                        accent(),
                        style::CARD_CORNER + 4,
                    )
                }
                self.poster(d, r, it, eps, false);
                if !eps {
                    unwatched_badge(d, r, it);
                }
            }
            if eps {
                if it["UserData"]["Played"] == true && h >= 72 {
                    let badge = [xx + card - 38, r[1] + 9, 28, 28];
                    d.soft_panel(badge, 0xff000000 | accent(), 28);
                    d.glyph(badge, 0xe73e, 15, BG);
                }
                let dur = num(it, "RunTimeTicks");
                let done = num(&it["UserData"], "PlaybackPositionTicks");
                if dur > 0 && (done > 0 || it["UserData"]["Played"] == true) {
                    let n = if it["UserData"]["Played"] == true {
                        card - 18
                    } else {
                        ((card - 18) as f64 * (done as f64 / dur as f64).min(1.)) as i32
                    };
                    d.panel([xx + 9, r[1] + h - 10, card - 18, 4], TRACK, 4);
                    d.panel([xx + 9, r[1] + h - 10, n, 4], accent(), 4);
                }
            }
            d.label(
                [tx, r[1] + r[3], step - 14, 30],
                &if eps {
                    title(it)
                } else {
                    txt(it, "Name").into()
                },
                if eps && width > 2000 { 20 } else { 16 },
                if hot { accent() } else { FG },
                true,
                portrait,
            );
            if eps && height >= h + 105 {
                let runtime = num(it, "RunTimeTicks");
                let played = it["UserData"]["Played"] == true;
                let progress = num(&it["UserData"], "PlaybackPositionTicks");
                let mut status = if played {
                    "Watched".to_owned()
                } else if progress > 0 && runtime > progress {
                    format!("{} min left", (runtime - progress - 1) / 600_000_000 + 1)
                } else if runtime > 0 {
                    format!("{} min", (runtime - 1) / 600_000_000 + 1)
                } else {
                    String::new()
                };
                if let Some(score) = it["CommunityRating"].as_f64().filter(|v| *v > 0.) {
                    if !status.is_empty() {
                        status.push_str("    ·    ")
                    }
                    status.push_str(&format!("★ {score:.1}"));
                }
                if height >= h + 150 {
                    d.label(
                        [tx, r[1] + h + 56, card, 45],
                        txt(it, "Overview"),
                        if width > 2000 { 17 } else { 15 },
                        DIM,
                        false,
                        false,
                    );
                }
                d.label(
                    [tx, r[1] + h + 30, card, 23],
                    &status,
                    if width > 2000 { 16 } else { 14 },
                    DIM,
                    false,
                    false,
                );
            }
            if portrait && height > card + 102 {
                d.label(
                    [tx, r[1] + card + 27, step - 14, 22],
                    txt(it, "Role"),
                    13,
                    DIM,
                    false,
                    true,
                );
            }
            self.hits.push((slot, Act::Info(it.take())));
        }
        if begin > 0 {
            self.icon_button(
                d,
                [x - 12, y + 49 + h / 2 - 18, 36, 36],
                0xe76b,
                Act::More(begin.saturating_sub(cols)),
            )
        }
        if begin + cols < total {
            self.icon_button(
                d,
                [x + width - 24, y + 49 + h / 2 - 18, 36, 36],
                0xe76c,
                Act::More(begin + cols),
            )
        }
    }
}

impl Ui {
    pub unsafe fn hub_action(&mut self, act: Act) {
        let h = GetParent(self.edits[0]);
        let api = self.api.clone().unwrap();
        let tx = self.tx.clone();
        match act {
            Act::Tab(i) => {
                self.hub.tab = i;
                self.hub.offset = 0;
            }
            Act::More(i) => self.hub.offset = i,
            Act::Season => self.open_seasons(),
            Act::SaveTitle => {
                if let Some(v) = &self.detail {
                    let mut saved = self.hub.saved(&api);
                    let n = saved.len();
                    saved.retain(|a| a["Id"] != v["Id"]);
                    if saved.len() == n {
                        saved.insert(0, v.clone());
                    }
                    self.hub.fx.toast(if saved.len() > n {
                        "Added to watchlist"
                    } else {
                        "Removed from watchlist"
                    });
                    self.hub.config["watchlist"][key(&api)] = json!(saved);
                    self.hub.save();
                    if matches!(self.stack.last(), Some((Page::Home, _))) {
                        self.sections.retain(|r| r.0 != "Watchlist");
                        if !saved.is_empty() {
                            self.sections.push(("Watchlist".into(), saved));
                        }
                    }
                }
            }
            Act::Favourite => {
                if let Some(v) = &self.detail {
                    let id = txt(v, "Id").to_owned();
                    let save = v["UserData"]["IsFavorite"] != true;
                    let generation = self.gen;
                    thread::spawn(move || {
                        let result = api
                            .request(
                                &format!("/Users/{}/FavoriteItems/{}", api.user, enc(&id)),
                                if save { "POST" } else { "DELETE" },
                                None,
                            )
                            .map(|_| save);
                        let _ = tx.send(Msg::Fav(generation, id, result));
                    });
                }
            }
            Act::Explore => self.explore(),
            Act::Option(n, ref genre) => match n {
                1 => {
                    let (generation, cancel) = self.begin_load();
                    let mut api = api;
                    api.cancel = Some(cancel);
                    let genre = genre.clone();
                    self.status = "Choosing an unwatched film…".into();
                    thread::spawn(move || {
                        let v=api.list_checked(&format!("/Items?UserId={}&Recursive=true&IsPlayed=false&IncludeItemTypes=Movie&Fields=Overview,Genres,MediaStreams&SortBy=Random&Limit=1{}",api.user,if genre.is_empty(){String::new()}else{format!("&Genres={}",enc(&genre))})).map(|items| items.into_iter().next());
                        let _ = tx.send(Msg::Surprise(generation, v));
                    });
                }
                2 => self.choices(
                    self.hub
                        .saved(&api)
                        .into_iter()
                        .map(|v| (txt(&v, "Name").to_owned(), Act::Info(v)))
                        .collect(),
                ),
                5 => self.action(Act::ServerActivity),
                6 => self.action(Act::Reload),
                n @ (3 | 4) => {
                    if self.deck.is_some() {
                        self.hub.fx.toast("Close the mini-player first.");
                        return;
                    }
                    let query = read(self.edits[3]);
                    let path = if n == 4 {
                        "/requests".into()
                    } else if query.trim().is_empty() {
                        "/".into()
                    } else {
                        format!("/search?query={}", enc(query.trim()))
                    };
                    let base = txt(&self.hub.config, "seerr").trim_end_matches('/');
                    if parse(base).is_ok() {
                        let mut rc = RECT::default();
                        scale::client(h, &mut rc);
                        self.preview.clear();
                        self.spotlight = None;
                        self.hub.seerr = true;
                        self.web_home = web::Web::open(
                            h,
                            &format!("{base}{path}"),
                            [0, 46, rc.right, rc.bottom - 46],
                            true,
                        );
                        if self.web_home.is_none() {
                            self.status = WEB_MISSING.into()
                        }
                    } else {
                        self.status =
                            "Set your Seerr address in Settings > Integrations first.".into();
                    }
                }
                _ => {}
            },
            Act::EditDone(ok) => {
                let k = self.hub.editing.clone();
                let value = read(self.edits[0]).trim().to_string();
                if ok {
                    if (k == "seerr" && !value.is_empty() && parse(&value).is_err())
                        || (k == "updates"
                            && !value.is_empty()
                            && !PathBuf::from(&value).is_absolute())
                    {
                        self.status = if k == "updates" {
                            "Enter a full folder path, such as C:\\Fynvi\\Releases."
                        } else {
                            "Enter a full web address, such as https://seerr.example.org."
                        }
                        .into();
                        return;
                    }
                    if matches!(k.as_str(), "seerr_key" | "trakt_id" | "trakt_secret") {
                        if let Err(e) =
                            services::save(&api, &k, &value, txt(&self.hub.config, "seerr"))
                        {
                            self.status = e;
                            return;
                        }
                        if k != "seerr_key" {
                            self.hub.services.reset();
                        }
                    } else {
                        self.hub.config[k] = json!(value);
                        self.hub.save();
                    }
                }
                self.hub.editing.clear();
                SetWindowTextW(self.edits[0], w("").as_ptr());
                SendMessageW(self.edits[0], 0xcc, 0, 0);
                SendMessageW(
                    self.edits[0],
                    0x1501,
                    1,
                    w("Server address (HTTPS by default)").as_ptr() as _,
                );
                SetWindowTextW(self.edits[0], w(&api.base).as_ptr());
                ShowWindow(self.edits[0], SW_HIDE);
                SetFocus(h);
            }
            _ => {}
        }
    }
}
