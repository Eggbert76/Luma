use super::*;
use std::collections::HashMap;

fn unwatched_count(item: &Value) -> Option<u64> {
    let data = &item["UserData"];
    if !matches!(txt(item, "Type"), "Series" | "Season") || data["Played"] == true {
        return None;
    }
    data["UnplayedItemCount"].as_u64().filter(|&n| n > 0)
}

pub(crate) unsafe fn unwatched_badge(d: &Brush, [x, y, width, _]: Box4, item: &Value) {
    let Some(count) = unwatched_count(item) else {
        return;
    };
    let text = count.to_string();
    let diameter = (width / 7).clamp(26, 34);
    let font = diameter / 2 + 1;
    let span = if count < 100 {
        diameter
    } else {
        d.label_width(&text, font, true) + 14
    };
    let left = x + width - span - 9;
    let top = y + 9;
    let badge = [left, top, span, diameter];
    // A restrained, non-sampling glass badge keeps dense libraries cheap to draw.
    style::optical(d, badge, diameter, false);
    d.label(badge, &text, font, FG, true, true);
}

#[test]
fn unwatched_counts_are_user_specific_and_only_for_series_or_seasons() {
    let mut item = json!({"Type":"Series","ChildCount":42,"UserData":{}});
    assert_eq!(unwatched_count(&item), None);
    for n in [0, 1, 40, 100, 1536] {
        item["UserData"]["UnplayedItemCount"] = json!(n);
        assert_eq!(unwatched_count(&item), (n > 0).then_some(n));
    }
    item["Type"] = json!("Season");
    assert_eq!(unwatched_count(&item), Some(1536));
    item["UserData"]["Played"] = json!(true);
    assert_eq!(unwatched_count(&item), None);
    item["UserData"]["Played"] = json!(false);
    for kind in ["Movie", "Episode", "Person"] {
        item["Type"] = json!(kind);
        assert_eq!(unwatched_count(&item), None);
    }
}
/// Jellyfin Web, the dashboard and Seerr share one Windows component.
pub const WEB_MISSING: &str =
    "Web pages can't open because Microsoft Edge WebView2 is missing. Run the Fynvi installer again to add it.";
const NO_TITLES: &str = "No titles found.";
pub enum Msg {
    Poster(u64, String),
    Link(u64, String),
    Service(u64, u64, Res<services::Reply>),
    Progress(u64, usize),
    Method(String),
    Downloaded(u64, Res<update::Download>),
    DashboardAccess(u64, Res<bool>),
    PublicUpdate(u64, Res<(String, bool)>),
    Activity(u64, Res<activity::Snapshot>),
    Changed(String, String, context::Command, Res<()>),
    PauseLogo(String, Vec<u8>),
    Tracks(Vec<deck::Track>, String),
    TrackChoice(bool, String),
    Mixer(i32, bool, i64, i64),
    Ended,
    Reconnecting,
    PlaybackData(String, Value),
    Sheet(String, i64, Vec<u8>),
    More(u64, Value),
    Snapshot(u64, Vec<Section>),
    Discover(u64, Vec<Section>),
    Fav(u64, String, Res<bool>),
    Surprise(u64, Res<Option<Value>>),
    Login(u64, Res<Api>),
    Connection(u64, Res<()>),
    Data(u64, Res<Vec<Section>>),
    Art(u64, String, Option<Image>),
    Time(i64, i64, bool),
    Done(Res<()>),
    SyncFailed,
}
#[derive(Clone)]
pub enum Act {
    Service(&'static str, Value),
    Option(usize, String),
    Pick(&'static str),
    Filter(&'static str, String),
    Profile(String),
    ServerActivity,
    ActivityPopover,
    QuickPalette,
    Welcome(bool),
    Transparency,
    HomeOrder,
    SubtitleLanguage,
    /// A value picked from the menu of a setting.
    Choose(&'static str, i64),
    InstallUpdate,
    ActivityRefresh,
    ActivityPage(i32),
    Dashboard,
    Menu(Value),
    Look(usize),
    Reduce,
    Explore,
    Bio,
    PlayNext,
    CancelNext,
    SettingsPage(settings::Category),
    Accent(usize),
    ConfigToggle(&'static str),
    EditSetting(&'static str),
    CheckUpdate,
    DownloadUpdate,
    ReleasePage,
    Repair,
    Diagnostics,
    EditDone(bool),
    Tab(usize),
    More(usize),
    Season,
    ViewSeason,
    SaveTitle,
    Favourite,
    WebHome,
    Info(Value),
    Trailer,
    Settings,
    Toggle(usize),
    Spotlight(i32),
    Shift(String, usize),
    Now(Value),
    Focus,
    Login,
    TestConnection,
    ToggleProxy,
    CancelLoad,
    Go(Page),
    Back,
    Logout,
    Search,
    Open(Value),
    Play(i64),

    Reload,
}
pub struct HeroCache {
    surface: window::Surface,
    key: (String, i32, i32, i32, i32, bool),
    hits: Vec<(Box4, Act)>,
    previous: Option<(window::Surface, std::time::Instant)>,
}
/// An artwork download in progress. Dropping it from `Ui::art_jobs` frees its
/// slot at once; its thread ends when the network call returns.
pub struct ArtJob {
    pub id: u64,
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
/// A title page's artwork and gradients, composed once in window coordinates.
pub struct TitleBackdrop {
    pub(crate) surface: window::Surface,
    // Artwork key, whether it is loaded, hue, theme base and geometry.
    key: (String, bool, u32, u32, [i32; 7]),
}
pub struct Ui {
    pub activity: activity::Activity,
    pub quick: bool,
    pub welcome: bool,
    pub hub: hub::Hub,
    pub reels: Vec<(String, String)>,
    pub hero_cache: Option<HeroCache>,
    pub title_backdrop: Option<TitleBackdrop>,
    pub scroll_clock: Option<std::time::Instant>,
    pub(crate) scroll_motion: ScrollMotion,
    pub web_home: Option<web::Web>,
    pub prefs: [bool; 5],
    pub preview: preview::Preview,
    // A deliberate preview request works even with autoplay disabled.
    pub preview_manual: bool,
    pub spotlight: Option<(Box4, Value, i32, i32)>,
    pub settings: bool,
    pub settings_state: settings::Settings,
    pub feature: i32,
    pub offsets: HashMap<String, usize>,
    pub target: i32,
    pub hover_started: Option<std::time::Instant>,
    pub deck: Option<deck::Deck>,
    pub edits: [HWND; 4],
    pub tx: Sender<Msg>,
    pub rx: Receiver<Msg>,
    pub api: Option<Api>,
    pub stack: Vec<(Page, i32)>,
    pub sections: Vec<Section>,
    pub detail: Option<Value>,
    pub scroll: i32,
    pub limit: i32,
    pub busy: bool,
    pub load_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    pub key_focus: Option<Box4>,
    pub focus: focus::Focus,
    /// The message in `status` is about playback that could not start.
    pub play_failed: bool,
    pub status: String,
    pub mouse: (i32, i32),
    pub hits: Vec<(Box4, Act)>,
    pub art: HashMap<String, Option<Image>>,
    pub art_fades: HashMap<String, std::time::Instant>,
    pub art_retry: HashMap<String, std::time::Instant>,
    pub art_retry_visible: Option<std::time::Instant>,
    pub gen: u64,
    pub art_jobs: HashMap<String, ArtJob>,
    pub art_serial: u64,
    /// Missing artwork drawn this frame, in drawing order, with its size.
    pub art_wanted: Vec<(String, (i32, i32, bool))>,
    pub sky: Image,
}
pub unsafe fn read(h: HWND) -> String {
    let mut buf = vec![0; GetWindowTextLengthW(h) as usize + 1];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n as usize])
}
fn browse(name: &str, kind: &str) -> Act {
    Act::Go(Page::Browse(
        name.into(),
        format!("IncludeItemTypes={kind}&SortBy=SortName&SortOrder=Ascending"),
        0,
    ))
}
pub(crate) fn title(v: &Value) -> String {
    if txt(v, "Type") == "Episode" {
        format!(
            "S{:02} E{:02}   {}",
            num(v, "ParentIndexNumber"),
            num(v, "IndexNumber"),
            txt(v, "Name")
        )
    } else {
        txt(v, "Name").into()
    }
}
pub use fynvi_core::ScrollMotion;
#[test]
fn scroll_response() {
    let mut m = ScrollMotion::default();
    let first = m.step(0, 180, 0.016, true);
    assert!((3..20).contains(&first));
    let mut p = first;
    for _ in 0..35 {
        let old = p;
        p = m.step(p, 180, 0.016, true);
        assert!(p >= old && p <= 180);
    }
    assert_eq!(p, 180);
    m.reset(120);
    assert!(m.step(120, 0, 0.016, true) < 120);
    assert_eq!(m.step(100, 0, 0.016, false), 0);
    // The same elapsed time produces nearly identical output at two rates.
    let mut a = ScrollMotion::default();
    let mut b = ScrollMotion::default();
    let (mut p, mut q) = (0, 0);
    for _ in 0..10 {
        p = a.step(p, 720, 0.010, true);
    }
    for _ in 0..5 {
        q = b.step(q, 720, 0.020, true);
    }
    assert!(p.abs_diff(q) <= 2);
    let previous_velocity = a.velocity;
    let next = a.step(p, 900, 0.010, true);
    assert!(next > p && previous_velocity > 0. && a.velocity > 0.);
    // Single-pixel high resolution wheel events retain their fractional travel.
    m.reset(0);
    let mut p = 0;
    for _ in 0..80 {
        p = m.step(p, 1, 0.010, true);
    }
    assert_eq!(p, 1);
}
fn pos(v: &Value) -> i64 {
    num(&v["UserData"], "PlaybackPositionTicks").max(0)
}
impl Ui {
    fn cancel_load(&mut self) {
        if self.busy {
            crate::diagnostics::event("load_cancelled");
        }
        if let Some(cancel) = self.load_cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Release);
        }
        self.gen = self.gen.wrapping_add(1);
        for (_, job) in self.art_jobs.drain() {
            job.cancel.store(true, std::sync::atomic::Ordering::Release);
        }
        self.art.retain(|_, img| img.is_some());
        self.art_retry.clear();
        self.art_retry_visible = None;
        self.busy = false;
        self.key_focus = None;
    }
    pub fn begin_load(&mut self) -> (u64, std::sync::Arc<std::sync::atomic::AtomicBool>) {
        self.cancel_load();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.load_cancel = Some(cancel.clone());
        self.busy = true;
        (self.gen, cancel)
    }
    pub(crate) unsafe fn reset_session(&mut self, expired: bool) {
        self.cancel_load();
        self.activity.close();
        self.quick = false;
        self.welcome = false;
        self.web_home = None;
        self.preview.clear();
        self.preview_manual = false;
        self.hub.ctx.popup = None;
        self.hub.ctx.queue.clear();
        self.hub.pending = None;
        self.hub.history.clear();
        self.hub.recent_details.clear();
        self.hub.data = Value::Null;
        self.hub.end_detail_load();
        self.hub.services.reset();
        SendMessageW(self.edits[0], 0xcc, 0, 0);
        self.hub.editing.clear();
        self.hub.seerr = false;
        self.spotlight = None;
        self.hero_cache = None;
        self.settings = false;
        self.settings_state.invalidate();
        self.art.clear();
        self.art_fades.clear();
        self.sections.clear();
        self.reels.clear();
        self.offsets.clear();
        self.stack.clear();
        self.detail = None;
        self.scroll = 0;
        self.target = 0;
        self.limit = 0;
        if let Some(api) = self.api.take() {
            SetWindowTextW(self.edits[0], w(&api.base).as_ptr());
        }
        if !cfg!(test) {
            session::forget();
        }
        for e in &self.edits[1..] {
            SetWindowTextW(*e, w("").as_ptr());
        }
        self.status = if expired {
            SESSION_EXPIRED.into()
        } else {
            String::new()
        };
        SetFocus(self.edits[1]);
    }
    fn tab_index(page: &Page) -> Option<usize> {
        match page {
            Page::Home => Some(0),
            Page::Browse(n, ..) => ["Home", "Movies", "Series", "Favourites"]
                .iter()
                .position(|v| *v == n),
            Page::Series(..) => Some(2),
        }
    }
    pub(crate) fn fetch(&mut self) {
        let Some(mut api) = self.api.clone() else {
            return;
        };
        let (generation, cancel) = self.begin_load();
        timing::mark("load_start", 0);
        api.cancel = Some(cancel);
        self.art.retain(|_, img| img.is_some());
        self.status = "Loading from Jellyfin…".into();
        self.target = self.scroll;
        self.limit = self.scroll.max(self.limit);
        self.scroll_motion.reset(self.scroll);
        self.hub.end_detail_load();
        self.hub.history.clear();
        self.hub.retain_detail();
        self.reels.clear();
        self.sections.clear();
        self.detail = None;
        let page = self.stack.last().unwrap().0.clone();
        let tx = self.tx.clone();
        let recent = self.hub.config["spotlights"][hub::key(&api)].clone();
        let randomise = self.prefs[1] && matches!(page, Page::Home);
        thread::spawn(move || {
            if let Some(rows) = cache::read(&api, &page) {
                let _ = tx.send(Msg::Snapshot(generation, rows));
            }
            if matches!(page, Page::Home) && !player::reports_pending() {
                progress_sync::recover(&api);
            }
            let data = if randomise {
                api.home_with_spotlight(&recent)
            } else {
                api.page(&page)
            };
            if let Ok(rows) = &data {
                cache::write(&api, &page, rows);
            }
            let _ = tx.send(Msg::Data(generation, data));
        });
    }
    pub unsafe fn action(&mut self, act: Act) {
        self.key_focus = None;
        self.hub.ctx.popup = None;
        if matches!(act, Act::QuickPalette)
            && self.api.is_some()
            && self.deck.is_none()
            && self.web_home.is_none()
            && self.hub.editing.is_empty()
        {
            self.activity.close();
            self.quick = !self.quick;
            self.welcome = false;
            if self.quick {
                self.settings = false;
                ShowWindow(self.edits[3], SW_SHOWNA);
                SetFocus(self.edits[3]);
            } else {
                SetWindowTextW(self.edits[3], w("").as_ptr());
                SetFocus(GetParent(self.edits[3]));
            }
            return;
        }
        if let Act::Welcome(settings) = act {
            self.welcome = false;
            self.hub.config["onboarded"] = json!(true);
            self.hub.save();
            if settings {
                self.action(Act::Settings);
            }
            return;
        }
        if self.welcome {
            self.welcome = false;
            self.hub.config["onboarded"] = json!(true);
            self.hub.save();
        }
        if self.quick && !matches!(act, Act::Focus) {
            self.quick = false;
            if !matches!(act, Act::Search) {
                // The text was for finding a command.
                SetWindowTextW(self.edits[3], w("").as_ptr());
                SetFocus(GetParent(self.edits[3]));
            }
            if matches!(act, Act::Back) {
                return;
            }
        }
        if matches!(
            act,
            Act::Go(_)
                | Act::Open(_)
                | Act::Info(_)
                | Act::Back
                | Act::Settings
                | Act::ServerActivity
                | Act::Spotlight(_)
                | Act::Play(_)
                | Act::Now(_)
                | Act::WebHome
                | Act::Logout
                | Act::Reload
        ) {
            self.preview_manual = false;
        }
        if !matches!(act, Act::Spotlight(_)) {
            self.hero_cache = None;
        }
        if self.deck.as_ref().is_some_and(|d| d.docked)
            && matches!(
                act,
                Act::Play(_) | Act::Now(_) | Act::WebHome | Act::Dashboard | Act::Logout
            )
        {
            self.hub.fx.toast("Close the mini-player first.");
            return;
        }
        if self.settings
            && self.web_home.is_some()
            && !self.activity.open
            && matches!(act, Act::Back | Act::WebHome)
        {
            self.web_home = None;
            self.hub.seerr = false;
            self.settings_state.dashboard_web = false;
            return;
        }
        if self.activity.open {
            match act {
                Act::Back | Act::ActivityPopover => {
                    self.activity.close();
                }
                Act::ActivityRefresh | Act::Reload => {
                    if let Some(api) = self.api.clone() {
                        self.activity.refresh(api, self.tx.clone());
                    }
                }
                Act::ServerActivity if self.activity.popover => self.activity.popover = false,
                Act::ServerActivity => self.activity.close(),
                Act::ActivityPage(n) => self.activity.shift(n),
                _ => {}
            }
            return;
        }
        if matches!(act, Act::ServerActivity | Act::ActivityPopover)
            && !self.busy
            && self.web_home.is_none()
            && self.hub.editing.is_empty()
            && self.hub.pending.is_none()
            && self.deck.is_none()
        {
            if let Some(api) = self.api.clone() {
                self.settings_state.invalidate();
                self.preview.clear();
                self.spotlight = None;
                self.target = self.scroll;
                self.activity.begin(api, self.tx.clone());
                self.activity.popover = matches!(act, Act::ActivityPopover);
            }
            return;
        }
        if let Act::Service(k, v) = act {
            self.service_action(k, v);
            return;
        }
        if self.settings && self.settings_action(&act) {
            return;
        }
        if self.settings && matches!(act, Act::ServerActivity) && self.deck.is_some() {
            self.hub.fx.toast("Close the mini-player first.");
            return;
        }
        if self.busy {
            if self.deck.as_ref().is_some_and(|d| !d.docked) {
                return;
            }
            match act {
                Act::CancelLoad => {
                    self.cancel_load();
                    self.status = CANCELLED.into();
                    return;
                }
                Act::Back if self.api.is_none() || self.stack.len() <= 1 => {
                    self.cancel_load();
                    self.status = CANCELLED.into();
                    return;
                }
                Act::Search if self.api.is_some() && read(self.edits[3]).trim().is_empty() => {
                    ShowWindow(self.edits[3], SW_SHOWNA);
                    SetFocus(self.edits[3]);
                    return;
                }
                Act::Back | Act::Go(_) | Act::Search | Act::Reload | Act::Logout
                    if self.api.is_some() =>
                {
                    self.cancel_load();
                }
                _ => return,
            }
        }
        if self.api.is_none()
            && !matches!(
                act,
                Act::Profile(_)
                    | Act::Pick("profiles")
                    | Act::Login
                    | Act::TestConnection
                    | Act::ToggleProxy
                    | Act::Back
                    | Act::CancelLoad
            )
        {
            return;
        }
        self.key_focus = None;
        let tx = self.tx.clone();
        self.status.clear();
        self.play_failed = false;
        if self.hub.pending.is_some() && !matches!(act, Act::PlayNext | Act::CancelNext) {
            self.hub.pending = None;
            self.hub.ctx.queue.clear();
            self.fetch();
            return;
        }
        if !self.hub.editing.is_empty() && !matches!(act, Act::EditDone(_)) {
            return;
        }
        if self.settings && matches!(act, Act::Back) {
            if !style::reduced() {
                self.hub.fx.transition = Some(std::time::Instant::now());
            }
            self.settings = false;
            self.settings_state.invalidate();
            return;
        }
        if !matches!(
            act,
            Act::Look(_)
                | Act::Reduce
                | Act::Toggle(_)
                | Act::Settings
                | Act::ToggleProxy
                | Act::EditDone(_)
                | Act::WebHome
        ) {
            self.settings = false;
            self.settings_state.invalidate();
        }
        match act {
            Act::Service(..)
            | Act::ServerActivity
            | Act::ActivityPopover
            | Act::Dashboard
            | Act::ActivityRefresh
            | Act::ActivityPage(_)
            | Act::QuickPalette
            | Act::Welcome(_)
            | Act::Transparency
            | Act::HomeOrder
            | Act::SubtitleLanguage
            | Act::Choose(..)
            | Act::InstallUpdate => {}
            Act::WebHome => {
                if self.settings {
                    self.settings_state.invalidate();
                }
                self.hub.seerr = false;
                if self.web_home.take().is_none() {
                    if let Some(api) = &self.api {
                        self.preview.clear();
                        self.spotlight = None;
                        let parent = GetParent(self.edits[0]);
                        let mut rect = RECT::default();
                        scale::client(parent, &mut rect);
                        self.web_home = web::Web::home(
                            parent,
                            &api.base,
                            [0, 46, rect.right, rect.bottom - 46],
                        );
                        if self.web_home.is_none() {
                            self.status = WEB_MISSING.into();
                        }
                    }
                } else {
                    self.fetch()
                }
            }
            Act::Menu(v) => self.open_popup(v, self.mouse),
            Act::Info(v) => self.show_detail(v),
            Act::ViewSeason => {
                if let Some(ep) = self
                    .detail
                    .as_ref()
                    .filter(|v| !txt(v, "SeriesId").is_empty())
                {
                    let series =
                        json!({"Type":"Series","Name":ep["SeriesName"],"Id":ep["SeriesId"]});
                    let season = ep["ParentIndexNumber"].as_i64().unwrap_or(-1);
                    let id = txt(ep, "Id").to_owned();
                    self.show_detail(series);
                    self.hub.tab = 0;
                    self.hub.season = season;
                    self.hub.offset = 0;
                    self.hub.locate_episode = Some(id);
                }
            }
            Act::Pick(k) => self.pick(k),
            Act::Filter(k, v) => self.set_filter(k, v),
            Act::Profile(id) => self.switch_profile(&id),
            Act::Option(..)
            | Act::Explore
            | Act::EditDone(_)
            | Act::Season
            | Act::SaveTitle
            | Act::Favourite
            | Act::Tab(_)
            | Act::More(_) => self.hub_action(act),
            Act::Trailer => {
                if self.deck.is_some() {
                    self.hub
                        .fx
                        .toast("Close the mini-player to preview a title.");
                } else if !self.prefs[4] && !self.preview_manual {
                    self.preview.clear();
                    self.preview_manual = true;
                    self.hub.since = std::time::Instant::now();
                } else if !self.prefs[4] && self.preview_manual && !self.preview.paused {
                    self.preview_manual = false;
                    self.preview.clear();
                } else {
                    self.preview.toggle();
                    self.hub.since = std::time::Instant::now();
                }
            }
            Act::Focus => {
                ShowWindow(self.edits[3], SW_SHOWNA);
                SetFocus(self.edits[3]);
                SendMessageW(self.edits[3], 0xb1, 0, -1);
            }
            Act::Now(v) => {
                let p = pos(&v);
                self.detail = Some(v);
                self.action(Act::Play(p))
            }
            Act::Look(i) => {
                // Each theme brings its accent, unless another one was chosen.
                const PAIRED: [i64; 5] = [5, 0, 3, 2, 4];
                let old = style::look();
                if num(&self.hub.config, "colour") == PAIRED[old] {
                    self.hub.config["colour"] = json!(PAIRED[i]);
                }
                self.hub.config["theme"] = json!(i);
                style::apply(&self.hub.config);
                self.hub.save();
                self.hub
                    .fx
                    .toast(&format!("{} selected", style::palette().0));
            }
            Act::Reduce => {
                self.hub.config["reduce"] = json!(!style::reduced());
                style::apply(&self.hub.config);
                self.hub.save();
                self.hub.fx.toast(if style::reduced() {
                    "Motion reduced"
                } else {
                    "Motion restored"
                });
            }
            Act::Toggle(i) => {
                self.prefs[i] = !self.prefs[i];
                if i == 4 {
                    self.preview.clear();
                    self.preview_manual = false;
                }
                session::store(self.prefs);
            }
            Act::Settings => {
                if !style::reduced() {
                    self.hub.fx.transition = Some(std::time::Instant::now());
                }
                self.settings = !self.settings;
                self.settings_state.invalidate();
                self.settings_state.select(settings::Category::Appearance);
                self.preview.clear();
                self.spotlight = None;
                self.target = self.scroll;
            }
            Act::SettingsPage(_)
            | Act::Accent(_)
            | Act::ConfigToggle(_)
            | Act::EditSetting(_)
            | Act::CheckUpdate
            | Act::DownloadUpdate
            | Act::ReleasePage
            | Act::Repair
            | Act::Diagnostics => {}
            Act::Spotlight(n) => {
                self.hub.since = std::time::Instant::now();
                self.feature = n
            }
            Act::Shift(name, idx) => {
                self.offsets.insert(name, idx);
            }
            Act::CancelLoad => {
                self.cancel_load();
                self.status = CANCELLED.into();
            }
            Act::ToggleProxy => {
                let enabled = self.hub.config["system_proxy"] != true;
                self.hub.config["system_proxy"] = json!(enabled);
                if let Some(api) = &mut self.api {
                    api.proxy = enabled;
                }
                self.hub.save();
                self.status = if enabled {
                    "Windows system proxy enabled."
                } else {
                    "Direct server connection enabled."
                }
                .into();
            }
            Act::TestConnection => {
                let url = read(self.edits[0]);
                let proxy = self.hub.config["system_proxy"] == true;
                let (generation, _) = self.begin_load();
                self.status = "Testing connection…".into();
                thread::spawn(move || {
                    let _ = tx.send(Msg::Connection(
                        generation,
                        Api::connection_test(&url, proxy),
                    ));
                });
            }
            Act::Login => {
                if self.api.is_some() {
                    return;
                }
                let [a, b, c, _] = self.edits;
                let (url, name, pw) = (read(a), read(b), read(c));
                if name.trim().is_empty() {
                    self.status = "Enter your Jellyfin username.".into();
                    return;
                }
                let proxy = self.hub.config["system_proxy"] == true;
                let (generation, _) = self.begin_load();
                self.status = "Connecting…".into();
                thread::spawn(move || {
                    let _ = tx.send(Msg::Login(
                        generation,
                        Api::login_with_proxy(url, name, pw, proxy),
                    ));
                });
            }
            Act::Go(mut page) => {
                if let Page::Browse(ref name, ref mut filter, 0) = page {
                    if matches!(name.as_str(), "Movies" | "Series") {
                        *filter = cinema::query(
                            if name == "Movies" { "Movie" } else { "Series" },
                            &self.hub.config["library"][name],
                        );
                    }
                }
                if !style::reduced() {
                    self.hub.fx.tab_motion = self
                        .stack
                        .last()
                        .and_then(|(old, _)| Self::tab_index(old))
                        .zip(Self::tab_index(&page))
                        .filter(|(a, b)| a != b)
                        .map(|(a, b)| (std::time::Instant::now(), a, b));
                }
                if let Some(last) = self.stack.last_mut() {
                    last.1 = self.scroll
                }
                if matches!(page, Page::Home) {
                    self.offsets.clear();
                    self.stack.clear()
                }
                self.scroll = match &page {
                    Page::Browse(n, q, i) => self
                        .stack
                        .iter()
                        .rev()
                        .find(|(p, _)| matches!(p,Page::Browse(a,b,c) if a==n&&b==q&&c==i))
                        .map_or(0, |s| s.1),
                    _ => 0,
                };
                self.stack.push((page, self.scroll));
                self.fetch()
            }
            Act::Back => {
                if self.detail.take().is_some() {
                    self.hub.retain_detail();
                    self.hub.end_detail_load();
                    if let Some(old) = self.hub.history.pop() {
                        self.show_detail(old)
                    } else {
                        self.key_focus = self.focus.origin.take();
                    }
                } else if self.stack.len() > 1 {
                    self.stack.pop();
                    self.scroll = self.stack.last().unwrap().1;
                    self.fetch()
                }
            }
            Act::Reload => self.fetch(),
            Act::Search => {
                let s = read(self.edits[3]);
                if s.trim().is_empty() {
                    self.action(Act::Focus)
                } else {
                    SetFocus(GetParent(self.edits[3]));
                    self.action(Act::Go(Page::Browse(
                        format!("Results for “{s}”"),
                        format!(
                            "SearchTerm={}&IncludeItemTypes=Movie,Series,Episode",
                            enc(s.trim())
                        ),
                        0,
                    )))
                }
            }
            Act::Logout => {
                if let Some(api) = self.api.clone() {
                    thread::spawn(move || {
                        let _ = api.raw("/Sessions/Logout", Some(json!({})));
                    });
                }
                self.reset_session(false);
            }
            Act::Open(v) => {
                let name = txt(&v, "Name").to_string();
                let id = txt(&v, "Id").to_string();
                match txt(&v,"Type"){
"Series" if self.detail.is_some()=>{self.hub.tab=0;self.hub.offset=0;},
"Series"=>self.show_detail(v),
"Movie"|"Episode"|"Video"|"MusicVideo"=>self.show_detail(v),
_=>self.action(Act::Go(Page::Browse(name,format!("ParentId={}&IncludeItemTypes=Movie,Series,Video,MusicVideo&SortBy=SortName",enc(&id)),0)))
}
            }

            Act::Bio => {
                if let Some(v) = &self.detail {
                    let bio = txt(v, "Overview");
                    let text = if bio.is_empty() {
                        "Jellyfin has no biography for this person."
                    } else {
                        bio
                    };
                    self.hub.ctx.popup = Some(context::Popup::Sheet(context::Sheet::new(
                        txt(v, "Name"),
                        text,
                        vec![("Close", None)],
                    )));
                }
            }
            Act::PlayNext => {
                if let Some((v, _)) = self.hub.pending.take() {
                    self.action(Act::Now(v));
                }
            }
            Act::CancelNext => {
                self.hub.ctx.queue.clear();
                self.hub.pending = None;
                self.fetch()
            }
            Act::Play(start) => {
                if let (Some(a), Some(v)) = (self.api.clone(), self.detail.clone()) {
                    timing::mark("play_request", 0);
                    self.cancel_load();
                    self.busy = true;
                    let (mut deck, mut port) =
                        match deck::Deck::open(GetParent(self.edits[0]), &v, start, tx.clone()) {
                            Ok(d) => d,
                            Err(e) => {
                                self.busy = false;
                                self.status = e;
                                self.play_failed = true;
                                return;
                            }
                        };
                    ShowWindow(self.edits[3], SW_HIDE);
                    self.preview.clear();
                    self.spotlight = None;
                    port.subtitles = self.hub.enabled("subtitles");
                    port.subtitle_language = if txt(&self.hub.config, "subtitle_memory").is_empty()
                    {
                        style::subtitle_language(&self.hub.config).1.into()
                    } else {
                        txt(&self.hub.config, "subtitle_memory").to_owned()
                    };
                    deck.prepare(&v, a.clone(), tx.clone());
                    if self.hub.enabled("series_tracks") {
                        let pref = &self.hub.config["series_tracks_by_user"][hub::key(&a)]
                            [deck.track_key()];
                        port.audio_language = txt(pref, "audio").to_owned();
                        if let Some(lang) = pref["sub"].as_str() {
                            port.subtitles = lang != "off";
                            port.subtitle_language = lang.into();
                        }
                    }
                    let is_ep = txt(&v, "Type") == "Episode";
                    let poster_id = if is_ep && !txt(&v, "SeriesId").is_empty() {
                        txt(&v, "SeriesId")
                    } else {
                        txt(&v, "Id")
                    }
                    .to_owned();
                    if self.hub.enabled("windows_media") {
                        let t = transport::start(
                            GetParent(self.edits[0]),
                            if is_ep {
                                txt(&v, "SeriesName").into()
                            } else {
                                title(&v)
                            },
                            if is_ep { title(&v) } else { String::new() },
                            deck.tx.clone(),
                        );
                        deck.controls.transport = Some(t.clone());
                        let (api, id) = (a.clone(), poster_id.clone());
                        thread::spawn(move || {
                            let b = hub::artwork(
                                &api,
                                &format!(
                                    "/Items/{}/Images/Primary?maxWidth=400&quality=88",
                                    enc(&id)
                                ),
                            );
                            if !b.is_empty() {
                                let _ = t.send(transport::Event::Art(b));
                            }
                        });
                    }
                    if self.hub.enabled("discord")
                        && self.hub.enabled("discord_art")
                        && !self.hub.enabled("discord_private")
                    {
                        let (api, url, tx, g) = (
                            a.clone(),
                            txt(&self.hub.config, "seerr").to_string(),
                            tx.clone(),
                            self.gen,
                        );
                        thread::spawn(move || {
                            if let Some(pic) = services::poster(&api, &url, &poster_id) {
                                let _ = tx.send(Msg::Poster(g, pic));
                            }
                        });
                    }
                    if self.hub.enabled("trakt_sync") {
                        deck.controls.trakt = Some(services::scrobble(a.clone(), v.clone()));
                    }
                    window::frame_mode(GetParent(self.edits[0]), false);
                    if self.hub.enabled("auto_cinema") {
                        deck.key(70);
                    }
                    self.deck = Some(deck);
                    thread::spawn(move || {
                        let _ = tx.send(Msg::Done(player::play(a, v, start, Some(port))));
                    });
                }
            }
        }
    }
    pub unsafe fn poll(&mut self) -> bool {
        let mut dirty = false;
        if self.deck.is_none() && self.api.as_ref().is_some_and(Api::is_expired) {
            self.reset_session(true);
            return true;
        }
        if self.activity.due() {
            if let Some(api) = self.api.clone() {
                self.activity.refresh(api, self.tx.clone());
                dirty = true;
            }
        }
        if let Some((_, t)) = &self.hub.pending {
            if t.elapsed().as_secs() >= 8 {
                self.action(Act::PlayNext);
                return true;
            }
            dirty = t.elapsed().subsec_millis() < 30;
        }
        while let Ok(msg) = self.rx.try_recv() {
            let was_dirty = dirty;
            dirty = true;
            match msg {
                Msg::Poster(g, url) => {
                    if self.gen == g {
                        if let Some(d) = self.deck.as_mut() {
                            d.controls.art = url;
                            d.sync_presence(&self.hub);
                        }
                    }
                }
                Msg::Link(s, msg) => {
                    if s == self.hub.services.serial {
                        self.hub.services.link = msg;
                    }
                }
                Msg::Service(g, s, reply) => {
                    if self.gen == g
                        && self.hub.services.request == s
                        && self.deck.is_none()
                        && !self.settings
                        && self.web_home.is_none()
                    {
                        self.hub.fx.notice = None;
                        match reply {
                            Ok(services::Reply::Menu(rows)) => self.choices(rows),
                            Ok(services::Reply::Open(item)) => self.show_detail(item),
                            Ok(services::Reply::Text(t)) | Err(t) => self.hub.fx.toast(&t),
                        }
                    }
                }
                Msg::TrackChoice(audio, lang) => {
                    if let (Some(d), Some(api)) = (&self.deck, &self.api) {
                        if self.hub.enabled("series_tracks") {
                            self.hub.config["series_tracks_by_user"][hub::key(api)]
                                [d.track_key()][if audio { "audio" } else { "sub" }] = json!(lang);
                        }
                        // Outside a series, a language also becomes the default.
                        if (d.controls.series.is_empty() || !self.hub.enabled("series_tracks"))
                            && !audio
                            && lang != "off"
                        {
                            self.hub.config["subtitle_memory"] = json!(lang);
                        }
                        self.hub.save();
                    }
                }
                Msg::DashboardAccess(serial, result) => self.dashboard_result(serial, result),
                Msg::Method(s) => {
                    if let Some(d) = &mut self.deck {
                        d.controls.method = s
                    }
                }
                Msg::Progress(s, n) => {
                    if s == self.settings_state.serial && self.settings_state.downloading {
                        self.settings_state.percent = n.min(100);
                    }
                }
                Msg::Downloaded(serial, file) => {
                    let s = &mut self.settings_state;
                    if serial == s.serial && s.downloading {
                        s.downloading = false;
                        s.checking = false;
                        s.update_failed = file.is_err();
                        s.update_status = match &file {
                            Ok(_) => "Installer verified. Select Install to start setup.".into(),
                            Err(reason) => reason.clone(),
                        };
                        s.downloaded = file.ok();
                    }
                }
                Msg::PublicUpdate(serial, result) => self.settings_update_result(serial, result),
                Msg::Activity(serial, result) => self.activity.result(serial, result),
                Msg::More(serial, data) => {
                    if serial == self.hub.serial
                        && self.detail.is_some()
                        && self.deck.as_ref().is_none_or(|d| d.docked)
                    {
                        self.detail = Some(data["item"].clone());
                        self.hub.data = data;
                    }
                }
                Msg::Discover(g, mut rows) => {
                    if g == self.gen
                        && matches!(self.stack.last(), Some((Page::Home, _)))
                        && !self.busy
                    {
                        if rows.iter().any(|r| r.0.starts_with("Recently added")) {
                            if self.sections.iter().any(|r| r.0 == "Spotlight") {
                                self.sections.retain(|r| r.0 != "Recently added");
                            } else if let Some(r) =
                                self.sections.iter_mut().find(|r| r.0 == "Recently added")
                            {
                                r.0 = "Spotlight".into();
                            }
                        }
                        self.sections.append(&mut rows);
                    }
                }
                Msg::Surprise(g, v) => {
                    if g != self.gen || self.api.is_none() {
                        continue;
                    }
                    self.load_cancel = None;
                    self.busy = false;
                    match v {
                        Ok(Some(v)) => {
                            self.status.clear();
                            self.show_detail(v);
                        }
                        result => {
                            self.status = result
                                .err()
                                .unwrap_or_else(|| "No unwatched films found.".into());
                        }
                    }
                }
                Msg::Changed(user, id, cmd, res) => self.changed(user, id, cmd, res),
                Msg::Fav(g, id, r) if g == self.gen => match r {
                    Ok(saved) => {
                        self.hub.fx.toast(if saved {
                            "Added to favourites"
                        } else {
                            "Removed from favourites"
                        });
                        if let Some(v) = self.detail.as_mut().filter(|v| txt(v, "Id") == id) {
                            v["UserData"]["IsFavorite"] = json!(saved)
                        }
                        for (_, items) in &mut self.sections {
                            for v in items.iter_mut().filter(|v| txt(v, "Id") == id) {
                                v["UserData"]["IsFavorite"] = json!(saved)
                            }
                        }
                    }
                    Err(e) => self.status = e,
                },
                Msg::Fav(_, _, _) => {}
                Msg::Art(id, key, image) => {
                    if self.art_jobs.get(&key).is_some_and(|job| job.id == id) {
                        self.art_jobs.remove(&key);
                        if image.is_some() {
                            if !key.contains("/Images/Logo?")
                                && !self.scrolling()
                                && !style::reduced()
                            {
                                self.art_fades
                                    .insert(key.clone(), std::time::Instant::now());
                            }
                            self.art_retry.remove(&key);
                            self.art.insert(key, image);
                        } else {
                            self.art.remove(&key);
                            self.art_retry.insert(
                                key,
                                std::time::Instant::now() + std::time::Duration::from_secs(30),
                            );
                            // Failed/absent artwork is common; keep negative cache bounded.
                            if self.art_retry.len() > 256 {
                                if let Some(oldest) = self
                                    .art_retry
                                    .iter()
                                    .min_by_key(|(_, t)| *t)
                                    .map(|(k, _)| k.clone())
                                {
                                    self.art_retry.remove(&oldest);
                                }
                            }
                        }
                        self.trim_art();
                    }
                }
                Msg::Connection(g, result) => {
                    if g != self.gen || self.api.is_some() {
                        continue;
                    }
                    self.load_cancel = None;
                    self.busy = false;
                    self.status = match result {
                        Ok(()) => "Jellyfin is reachable. You can sign in.".into(),
                        Err(e) => e,
                    };
                }
                Msg::Login(g, result) => {
                    if g != self.gen || self.api.is_some() {
                        if let Ok(api) = result {
                            thread::spawn(move || {
                                let _ = api.raw("/Sessions/Logout", Some(json!({})));
                            });
                        }
                        continue;
                    }
                    self.load_cancel = None;
                    self.busy = false;
                    match result {
                        Ok(api) => {
                            self.hub.profile_name = read(self.edits[1]).trim().to_owned();
                            if !cfg!(test) {
                                session::remove_profile(&hub::key(&api));
                                let _ = session::save_named(&api, &self.hub.profile_name);
                            }
                            self.api = Some(api);
                            SetWindowTextW(self.edits[2], w("").as_ptr());
                            self.action(Act::Go(Page::Home));
                            if !cfg!(test) && self.hub.config["onboarded"] != true {
                                self.welcome = true;
                            }
                        }
                        Err(e) => self.status = e,
                    }
                }
                Msg::Snapshot(g, rows) => {
                    if g == self.gen && self.api.is_some() && self.busy && self.sections.is_empty()
                    {
                        self.busy = false;
                        self.limit = self.limit.max(self.scroll);
                        self.status.clear();
                        timing::mark("load_cached", 0);
                        self.sections = rows;
                        self.feature = 0;
                    }
                }
                Msg::Data(g, result) => {
                    if g != self.gen || self.api.is_none() {
                        continue;
                    }
                    self.busy = false;
                    self.status.clear();
                    let code = if result.is_ok() {
                        "load_done"
                    } else {
                        "load_failed"
                    };
                    timing::mark(code, 0);
                    match result {
                        Ok(rows) => {
                            if self.sections.is_empty()
                                && !style::reduced()
                                && !self.settings
                                && self.deck.is_none()
                            {
                                self.hub.fx.transition = Some(std::time::Instant::now());
                            }
                            self.sections = rows;
                            if let Some((_, picks)) =
                                self.sections.iter().find(|r| r.0 == "Spotlight")
                            {
                                let key = hub::key(self.api.as_ref().unwrap());
                                let old = &self.hub.config["spotlights"][&key];
                                let ids: Vec<_> = picks
                                    .iter()
                                    .map(|v| v["Id"].clone())
                                    .chain(old.as_array().into_iter().flatten().take(14).cloned())
                                    .collect();
                                self.hub.config["spotlights"][key] = json!(ids);
                                if !cfg!(test) {
                                    self.hub.save();
                                }
                            }
                            if matches!(self.stack.last(), Some((Page::Home, _))) {
                                self.feature = 0;
                                self.hub.since = std::time::Instant::now();
                                let api = self.api.clone().unwrap();
                                let saved = self.hub.saved(&api);
                                if !saved.is_empty() {
                                    self.sections.push(("Watchlist".into(), saved))
                                }
                                let seed = self
                                    .sections
                                    .iter()
                                    .find(|s| s.0 == "Continue watching")
                                    .and_then(|s| s.1.first().cloned());
                                let tx = self.tx.clone();
                                let g = self.gen;
                                let mut api = api;
                                api.cancel = self.load_cancel.clone();
                                let library = self.hub.config["library"].clone();
                                thread::spawn(move || {
                                    let _ = tx.send(Msg::Discover(g, api.discover(seed)));
                                    cache::preload(&api, &library);
                                });
                            }
                            if self.sections.iter().all(|s| s.1.is_empty()) {
                                self.status = NO_TITLES.into()
                            }
                        }
                        Err(e) => {
                            crate::diagnostics::event("connection_failed");
                            if self.sections.is_empty() {
                                self.status = e;
                            } else {
                                self.hub.fx.toast("Showing saved titles. F5 to retry.");
                            }
                        }
                    }
                }
                Msg::Mixer(level, mute, aid, sid) => {
                    if let Some(d) = &mut self.deck {
                        d.sync(level, mute, aid, sid);
                    }
                }
                Msg::Tracks(tracks, stats) => {
                    if let Some(d) = &mut self.deck {
                        d.controls.tracks = tracks;
                        d.controls.stats = format!("{}   ·   {}", d.controls.method, stats);
                    }
                }
                Msg::PlaybackData(id, data) => {
                    if let Some(d) = &mut self.deck {
                        d.data(id, data)
                    }
                }
                Msg::Sheet(id, n, b) => {
                    if let Some(d) = &mut self.deck {
                        d.sheet(id, n, b)
                    }
                }
                Msg::Reconnecting => {
                    if let Some(d) = &mut self.deck {
                        d.controls.reconnecting = true;
                        d.ready = false;
                        d.motion();
                    }
                }
                Msg::Ended => {
                    if let Some(d) = &mut self.deck {
                        d.controls.ended = true
                    }
                }
                Msg::PauseLogo(id, b) => {
                    if let Some(d) = &mut self.deck {
                        d.set_logo(id, b);
                    }
                }
                Msg::Time(pos, length, paused) => {
                    if let Some(d) = self.deck.as_mut() {
                        d.pos = pos;
                        if length > 0 {
                            d.duration = length
                        }
                        let changed = !d.ready || d.paused != paused;
                        if !changed && d.quiet_playback() {
                            dirty = was_dirty;
                        }
                        d.paused = paused;
                        if let Some(scrobble) = &d.controls.trakt {
                            if d.duration > 0 {
                                let _ =
                                    scrobble.send((paused, 100. * pos as f64 / d.duration as f64));
                            }
                        }
                        d.ready = true;
                        d.controls.reconnecting = false;
                        d.auto_skip(
                            self.hub.enabled("auto_intro"),
                            self.hub.enabled("auto_credits"),
                        );
                        if changed {
                            if let Some(t) = &d.controls.transport {
                                let _ = t.send(transport::Event::Pause(paused));
                            }
                        }
                        if changed
                            || (!paused
                                && d.controls
                                    .last_rpc
                                    .is_some_and(|t| t.elapsed().as_secs() >= 15))
                        {
                            d.sync_presence(&self.hub);
                        }
                    }
                }
                Msg::SyncFailed => {
                    self.hub
                        .fx
                        .toast("Playback sync failed. Fynvi will retry when Home refreshes.");
                }
                Msg::Done(result) => {
                    if let Some(d) = self.deck.take() {
                        let closing = d.closing;
                        let was_docked = d.docked;
                        if !closing
                            && !was_docked
                            && d.controls.ended
                            && result.is_ok()
                            && !self.hub.ctx.queue.is_empty()
                        {
                            self.hub.pending = Some((
                                self.hub.ctx.queue.pop_front().unwrap(),
                                std::time::Instant::now(),
                            ));
                        } else {
                            self.hub.ctx.queue.clear();
                            if !was_docked
                                && d.controls.ended
                                && self.hub.enabled("next")
                                && result.is_ok()
                            {
                                if let Some(next) = d.controls.next.clone() {
                                    self.hub.pending = Some((next, std::time::Instant::now()));
                                }
                            }
                        }
                        d.finish();
                        window::frame_mode(GetParent(self.edits[0]), true);
                        if closing {
                            DestroyWindow(GetParent(self.edits[0]));
                            return false;
                        }
                    }
                    self.busy = false;
                    match result {
                        Ok(()) if self.hub.pending.is_some() => {}
                        Ok(()) if self.api.as_ref().is_some_and(Api::is_expired) => {
                            self.reset_session(true);
                        }
                        Ok(()) => self.fetch(),
                        Err(e) => {
                            crate::diagnostics::event("playback_failed");
                            self.status = e;
                            self.play_failed = true;
                        }
                    }
                }
            }
        }
        if self.deck.is_none() && self.api.as_ref().is_some_and(Api::is_expired) {
            self.reset_session(true);
            return true;
        }
        dirty
    }
    pub(crate) unsafe fn button(&mut self, d: &Brush, r: Box4, label: &str, a: Act, primary: bool) {
        let hot = inside(r, self.mouse) && !self.busy;
        if primary {
            d.soft_panel(
                r,
                0xff000000
                    | if hot {
                        style::mix(accent(), FG, 24)
                    } else {
                        accent()
                    },
                r[3],
            );
        } else {
            style::optical(d, r, style::CONTROL_CORNER, hot);
        }
        let size = if d.label_width(label, 17, true) + 20 > r[2] {
            14
        } else {
            17
        };
        d.label(r, label, size, if primary { BG } else { FG }, true, true);
        self.hits.push((r, a))
    }
    pub(crate) unsafe fn poster(
        &mut self,
        d: &Brush,
        r: Box4,
        v: &Value,
        wide: bool,
        resume: bool,
    ) {
        let id = txt(v, "Id");
        let local = hub::image_path(
            v,
            "Primary",
            &format!("maxWidth={}&quality=88", if wide { 720 } else { 400 }),
        );
        let online = (!cfg!(test)
            && self.hub.enabled("online_posters")
            && matches!(txt(v, "Type"), "Movie" | "Series"))
        .then(|| hub::online_key(&local));
        let key = online
            .as_ref()
            .filter(|k| matches!(self.art.get(*k), Some(Some(_))))
            .cloned()
            .unwrap_or_else(|| local.clone());
        // A fully drawn poster covers the placeholder lettering; don't
        // measure and rasterise text that won't be visible this frame.
        if !self.art.get(&key).is_some_and(|img| img.is_some())
            || self.art_fades.contains_key(&key)
            || id.is_empty()
        {
            d.panel(r, PANEL, style::CARD_CORNER);
            if !self.scrolling()
                && !style::reduced()
                && !self.art_retry.contains_key(&key)
                && self.art.get(&key).is_none_or(Option::is_none)
            {
                style::shimmer(d, r);
            }
            d.label(
                [r[0] + 10, r[1] + r[3] / 2 - 16, r[2] - 20, 32],
                txt(v, "Name"),
                15,
                DIM,
                true,
                true,
            );
        }
        if id.is_empty() {
            return;
        }
        if key != local && self.art_fades.contains_key(&key) {
            self.card_image(d, r, local.clone(), resume);
        }
        self.card_image(d, r, key, resume);
        // Existing server artwork is available immediately. Internet lookups
        // use spare capacity and never take all five normal artwork slots.
        if let Some(online) = online.filter(|k| !self.art.contains_key(k)) {
            if (self.art.contains_key(&local) || self.art_retry.contains_key(&local))
                && self.art_jobs.len()
                    + self
                        .art_wanted
                        .iter()
                        .filter(|(k, _)| !self.art_jobs.contains_key(k))
                        .count()
                    < 2
                && !self.scrolling()
            {
                self.request_art(online, r, resume);
            }
        }
    }
    unsafe fn image(&mut self, d: &Brush, r: Box4, key: String) {
        self.card_image(d, r, key, false)
    }
    // Budget both decoded originals and scaled card bitmaps. Keep the recent
    // working set intact, including images awaiting their first paint.
    fn trim_art(&mut self) {
        const BUDGET: u64 = 256 * 1024 * 1024;
        let mut bytes = 0u64;
        let mut count = 0usize;
        for image in self.art.values().flatten() {
            bytes += image.pixel_bytes();
            count += 1;
        }
        if bytes <= BUDGET && count <= 112 {
            return;
        }
        let mut cold: Vec<_> = self
            .art
            .iter()
            .filter_map(|(key, img)| {
                let im = img.as_ref()?;
                Some((im.last_used(), key.clone(), im.pixel_bytes()))
            })
            .collect();
        cold.sort_unstable_by_key(|v| v.0);
        for (stamp, key, size) in cold {
            if (bytes <= BUDGET && count <= 104) || stamp.elapsed().as_millis() < 400 {
                break;
            }
            self.art.remove(&key);
            self.art_fades.remove(&key);
            self.hub.fx.glows.remove(&key);
            bytes -= size;
            count -= 1;
        }
    }
    unsafe fn card_image(&mut self, d: &Brush, r: Box4, key: String, resume: bool) {
        if let Some(Some(img)) = self.art.get(&key) {
            let alpha = self.art_fades.get(&key).map_or(255, |t| {
                (255. * (t.elapsed().as_secs_f32() / 0.16).clamp(0., 1.)) as u8
            });
            img.show_card_alpha(d.0, r, resume, alpha);
            return;
        }
        self.request_art(key, r, resume);
    }
    /// Ask for artwork drawn this frame. `start_art` decides what loads now.
    pub(crate) fn request_art(&mut self, key: String, [_, _, w, h]: Box4, resume: bool) {
        if matches!(self.art.get(&key), Some(Some(_)))
            || self.art_wanted.iter().any(|(k, _)| *k == key)
        {
            return;
        }
        if let Some(retry) = self.art_retry.get(&key).copied() {
            if retry > std::time::Instant::now() {
                self.art_retry_visible =
                    Some(self.art_retry_visible.map_or(retry, |t| t.min(retry)));
                return;
            }
            self.art_retry.remove(&key);
        }
        self.art_wanted.push((key, (w, h, resume)));
    }
    /// Load what the finished frame was missing, five at a time in drawing
    /// order. Downloads the frame no longer shows give up their slots.
    pub(crate) fn start_art(&mut self) {
        let wanted = std::mem::take(&mut self.art_wanted);
        for (key, size) in &wanted {
            // A placeholder without a job belongs to a test fixture.
            if self.art.contains_key(key) {
                continue;
            }
            if self.art_jobs.len() >= 5 {
                let stale = self
                    .art_jobs
                    .keys()
                    .find(|k| !wanted.iter().any(|(w, _)| w == *k))
                    .cloned();
                let Some(stale) = stale else { return };
                if let Some(job) = self.art_jobs.remove(&stale) {
                    job.cancel.store(true, std::sync::atomic::Ordering::Release);
                }
                self.art.remove(&stale);
            }
            let Some(mut api) = self.api.clone() else {
                return;
            };
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            api.cancel = Some(cancel.clone());
            self.art_serial += 1;
            let id = self.art_serial;
            self.art_jobs.insert(key.clone(), ArtJob { id, cancel });
            self.art.insert(key.clone(), None);
            let (tx, key, size) = (self.tx.clone(), key.clone(), *size);
            thread::spawn(move || {
                let bytes = hub::artwork(&api, &key);
                if api.cancelled() {
                    return;
                }
                let found = !bytes.is_empty();
                let image = unsafe { Image::decode(bytes, key.contains("/Images/Logo?")) };
                match &image {
                    Some(image) => unsafe { image.prepare(size) },
                    None if found => hub::invalidate_artwork(&api, &key),
                    None => {}
                }
                let _ = tx.send(Msg::Art(id, key, image));
            });
        }
    }
    pub unsafe fn render(&mut self, d: &Brush, width: i32, height: i32) {
        self.render_page(d, width, height);
        self.start_art();
    }
    unsafe fn render_page(&mut self, d: &Brush, width: i32, height: i32) {
        self.hits.clear();
        self.focus_follow();
        self.art_retry_visible = None;
        if self.detail.is_none() {
            self.title_backdrop = None;
        }
        if let Some(t) = self.hub.fx.startup {
            style::splash(d, width, height, t);
            return;
        }
        self.spotlight = None;
        // On Home the composited hero covers the top of the window. Clear
        // only the part below it once we know its exact visible bounds.
        let defer_clear = self.api.is_some()
            && self.hub.pending.is_none()
            && self.web_home.is_none()
            && !self.activity.open
            && !self.settings
            && self.detail.is_none()
            && self.prefs[1]
            && matches!(self.stack.last(), Some((Page::Home, _)));
        if !defer_clear {
            d.panel([0, 0, width, height], BG, 0);
        }
        if let Some((v, t)) = &self.hub.pending {
            let v = v.clone();
            let t = *t;
            let secs = 8u64.saturating_sub(t.elapsed().as_secs());
            let x = (width - 720) / 2;
            let y = (height - 392) / 2;
            if v["SeriesId"].is_string() {
                self.image(
                    d,
                    [0, 0, width, height],
                    format!(
                        "/Items/{}/Images/Backdrop/0?maxWidth=1920&quality=90",
                        enc(txt(&v, "SeriesId"))
                    ),
                );
                d.wash([0, 0, width, height], 0xd0060911, 0xf0060911, true);
            }
            style::frosted(d, [x - 24, y - 24, 768, 436], style::GLASS_CORNER);
            d.soft_panel([x, y + 311, 720, 3], 0x52444455, 3);
            d.panel(
                [
                    x,
                    y + 311,
                    (720. * (1. - t.elapsed().as_secs_f32() / 8.).clamp(0., 1.)) as i32,
                    3,
                ],
                accent(),
                3,
            );
            self.poster(d, [x, y, 360, 202], &v, true, false);
            d.label(
                [x + 388, y, 330, 42],
                &format!("Up next in {secs}s"),
                24,
                accent(),
                true,
                false,
            );
            d.label(
                [x + 388, y + 46, 330, 30],
                txt(&v, "SeriesName"),
                18,
                DIM,
                true,
                false,
            );
            d.label([x + 388, y + 78, 330, 86], &title(&v), 26, FG, true, false);
            let mins = num(&v, "RunTimeTicks") / 600000000;
            if mins > 0 {
                d.label(
                    [x + 388, y + 170, 330, 28],
                    &format!("{mins} min"),
                    16,
                    DIM,
                    false,
                    false,
                );
            }
            d.label(
                [x, y + 224, 720, 80],
                txt(&v, "Overview"),
                17,
                DIM,
                false,
                false,
            );
            self.button(d, [x, y + 334, 160, 46], "Play now", Act::PlayNext, true);
            self.button(
                d,
                [x + 180, y + 334, 160, 46],
                "Cancel",
                Act::CancelNext,
                false,
            );
            return;
        }
        if self.web_home.is_some() {
            for e in self.edits {
                if IsWindowVisible(e) != 0 {
                    ShowWindow(e, SW_HIDE);
                }
            }
            d.glyph([8, 0, 44, 46], 0xe72b, 19, accent());
            d.label([52, 0, 170, 46], "Back to Fynvi", 16, FG, true, false);
            d.label(
                [width - 385, 0, 245, 46],
                if self.settings_state.dashboard_web {
                    "Dashboard     /     F6"
                } else if self.hub.seerr {
                    "Seerr     /     F6"
                } else {
                    "Jellyfin Web     /     F6"
                },
                15,
                DIM,
                false,
                true,
            );
            self.hits.push(([0, 0, 214, 46], Act::WebHome));
            return;
        }
        if self.activity.open && !self.activity.popover {
            self.activity_view(d, width, height);
            self.hub.fx.finish(d, width, height);
            return;
        }
        if self.settings {
            for (i, e) in self.edits.into_iter().enumerate() {
                if (i != 0 || self.hub.editing.is_empty()) && IsWindowVisible(e) != 0 {
                    ShowWindow(e, SW_HIDE);
                }
            }
            self.settings_view(d, width, height);
            self.hub.fx.finish(d, width, height);
            self.popup_draw(d, width, height);
            return;
        }
        let signed = self.api.is_some();
        let split = (width * 43 / 100).clamp(438, 620);
        let x = (split - 344) / 2;
        let y = (height - 540) / 2;
        for (i, &edit) in self.edits.iter().enumerate() {
            let visible = if signed {
                i == 3
                    && (self.quick || self.detail.is_none())
                    && !self.settings
                    && (self.quick || GetFocus() == edit || GetWindowTextLengthW(edit) > 0)
            } else {
                i < 3
            };
            if visible {
                let (a, b, c) = if i == 3 {
                    {
                        let (sx, sw) = if self.quick {
                            ((width - width.min(650)) / 2 + 22, width.min(650) - 44)
                        } else {
                            search_rect(width, margin(width))
                        };
                        if self.quick {
                            (sx + 14, 151, sw - 28)
                        } else {
                            (sx + 45, 27, sw - 92)
                        }
                    }
                } else {
                    (x + 13, y + 158 + i as i32 * 77, 318)
                };
                if i != 3 {
                    d.panel([a - 13, b - 9, c + 26, 42], TRACK, 14);
                    d.panel([a - 12, b - 8, c + 24, 40], PANEL, 12);
                }
                let mut rc = RECT::default();
                GetWindowRect(edit, &mut rc);
                let mut p = POINT {
                    x: rc.left,
                    y: rc.top,
                };
                ScreenToClient(GetParent(edit), &mut p);
                let wanted = (scale::px(a), scale::px(b), scale::px(c));
                if (p.x, p.y, rc.right - rc.left) != wanted {
                    scale::place(edit, null_mut(), a, b, c, 24, SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
            if (IsWindowVisible(edit) != 0) != visible {
                ShowWindow(edit, if visible { SW_SHOWNA } else { SW_HIDE });
            }
        }
        if !signed {
            self.sky
                .show(d.0, [split, 22, width - split - 22, height - 44]);
            d.logo(x, y);
            if !self.busy {
                self.button(
                    d,
                    [x + 210, y - 5, 134, 36],
                    "Profiles",
                    Act::Pick("profiles"),
                    false,
                );
            }
            d.label([x, y + 54, 380, 46], "Welcome back", 35, FG, true, false);
            d.label(
                [x, y + 101, 370, 24],
                "Connect to your Jellyfin server.",
                16,
                DIM,
                false,
                false,
            );
            for (i, label) in ["Server address", "Username", "Password"]
                .iter()
                .enumerate()
            {
                d.label(
                    [x, y + 127 + i as i32 * 77, 344, 22],
                    label,
                    14,
                    FG,
                    true,
                    false,
                )
            }
            if self.busy {
                self.button(d, [x, y + 364, 344, 44], "Cancel", Act::CancelLoad, false);
            } else {
                self.button(d, [x, y + 364, 344, 44], "Sign in", Act::Login, true);
                self.button(
                    d,
                    [x, y + 415, 166, 34],
                    "Test connection",
                    Act::TestConnection,
                    false,
                );
                self.button(
                    d,
                    [x + 174, y + 415, 170, 34],
                    if self.hub.config["system_proxy"] == true {
                        "Proxy: Windows"
                    } else {
                        "Proxy: Direct"
                    },
                    Act::ToggleProxy,
                    false,
                );
            }
            d.label(
                [x, y + 458, 350, 62],
                if self.status.is_empty() {
                    "Use HTTPS outside your trusted network. Fynvi remembers this session on this PC."
                } else {
                    &self.status
                },
                14,
                if self.status.is_empty() {
                    DIM
                } else {
                    ALERT
                },
                false,
                false,
            );
            self.popup_draw(d, width, height);
            return;
        }

        let pad = margin(width);
        let l = pad;
        let span = width - 2 * pad;
        let page = self.stack.last().map(|s| s.0.clone()).unwrap_or(Page::Home);
        let home = matches!(page, Page::Home);
        let sofa = self.hub.config["cinema"] == true;
        let library = match &page {
            Page::Browse(n, ..) if matches!(n.as_str(), "Movies" | "Series") => Some(n.as_str()),
            _ => None,
        };
        let view = library
            .map(|n| txt(&self.hub.config["library"][n], "view").to_string())
            .unwrap_or_default();
        if let Some(v) = self.detail.take() {
            let series = txt(&v, "Type") == "Series";
            let h = ((height - 80) * if height < 700 && !series { 66 } else { 60 } / 100)
                .clamp(if series { 266 } else { 292 }, 840);
            let y = 78;
            self.hero(d, [0, y, width, h], &v, height - y - h);
            // A message has its own row, clear of Play above and the tabs below.
            let top = y + h + if self.status.is_empty() { 12 } else { 68 };
            self.extra_panel(d, &v, l, top, span, height - top);
            ART_ACCENT.set(None);
            self.detail = Some(v);
            if !self.status.is_empty() {
                self.status_bar(d, [l, y + h + 8, span, 46]);
            }
        } else {
            let mut yy = if width >= 1800 { 108 } else { 92 };
            yy -= self.scroll;
            let mut sections = std::mem::take(&mut self.sections);
            if home {
                sections.sort_by_key(|s| style::home_row(&s.0, &self.hub.config).1);
            }
            let mut covered = 0;
            if home && self.prefs[1] {
                let features: Vec<_> = sections
                    .iter()
                    .find(|s| s.0 == "Spotlight")
                    .or_else(|| sections.iter().find(|s| s.0 == "Recently added"))
                    .into_iter()
                    .flat_map(|s| &s.1)
                    .filter(|v| matches!(txt(v, "Type"), "Movie" | "Series"))
                    .take(7)
                    .collect();
                let count = features.len() as i32;
                self.reels = features
                    .iter()
                    .map(|v| {
                        let image = if v["BackdropImageTags"][0].is_string() {
                            "Backdrop/0"
                        } else {
                            "Primary"
                        };
                        (
                            txt(v, "Name").to_owned(),
                            hub::image_path(v, image, "maxWidth=240&quality=85"),
                        )
                    })
                    .collect();
                if count > 0 {
                    let index = self.feature.rem_euclid(count);
                    let resume_visible = sections.iter().any(|(name, items)| {
                        name == "Continue watching"
                            && !items.is_empty()
                            && style::home_row(name, &self.hub.config).0
                    });
                    let h = spotlight_height(height, resume_visible);
                    yy = -self.scroll;
                    if yy + h > 77 {
                        let v = features[index as usize];
                        let r = [0, yy, width, h];
                        if (self.prefs[4] || self.preview_manual)
                            && self.deck.is_none()
                            && (yy + h >= (h / 2).max(180) || self.preview.selected())
                        {
                            self.spotlight = Some((r, v.clone(), index, count));
                            self.preview.select(v);
                        }
                        self.banner(d, r, v, index, count);
                        covered = yy + h;
                    }
                    yy += h;
                }
            }
            if defer_clear && covered < height {
                d.panel([0, covered, width, height - covered], BG, 0);
            }
            if let Some(name) = library {
                if yy + 42 >= 77 {
                    self.filters(d, l, yy, span, name);
                }
            }
            for (label, items) in &sections {
                if items.is_empty()
                    || (home
                        && (matches!(label.as_str(), "Libraries" | "Spotlight")
                            || !style::home_row(label, &self.hub.config).0))
                {
                    continue;
                }
                let large = self.prefs[2];

                let wide = label == "Continue watching"
                    || label == "Next up"
                    || label == "New episodes"
                    || matches!(page, Page::Series(..));
                let gap = (span / 85).clamp(16, 26);
                let aim = if wide {
                    if large {
                        (span / 5).clamp(330, 480)
                    } else {
                        278
                    }
                } else if large {
                    (span / 9).clamp(205, 365)
                } else {
                    166
                };
                let aim = if sofa {
                    if wide {
                        (span / 3).max(330)
                    } else {
                        (span / 5).max(210)
                    }
                } else {
                    match view.as_str() {
                        "Compact" => 156,
                        "Large" => 302,
                        _ => aim,
                    }
                };
                let mut cols = ((span + gap) / aim).max(if wide { 2 } else { 3 });
                if home && label == "Continue watching" {
                    // Give short queues room without stretching a single card across the window.
                    let min_cols = (span + gap + 519) / 520;
                    cols = cols.min((items.len() as i32).max(min_cols).max(2));
                }
                let cw = (span + gap) / cols - gap;
                let ch = if wide { cw * 9 / 16 } else { cw * 3 / 2 };
                let ch = if home && label == "Continue watching" {
                    ch.min((height * 32 / 100 - 58).max(128))
                } else {
                    ch
                };
                let step = cols as usize;
                let max = items.len().saturating_sub(step);
                let begin = if home {
                    self.offsets.get(label).copied().unwrap_or(0).min(max)
                } else {
                    0
                };
                let end = if home {
                    (begin + step).min(items.len())
                } else {
                    items.len()
                };
                let textsize = if sofa {
                    (width / 82).clamp(22, 36)
                } else if width > 2050 {
                    24
                } else {
                    17
                };
                let resume = home && label == "Continue watching";
                let line = ch + if resume { 30 } else { 2 * textsize + 49 };
                if yy + 44 >= 77 && yy < height {
                    d.label(
                        [l, yy, span - if library.is_some() { 145 } else { 102 }, 42],
                        label,
                        if width > 2050 { 34 } else { 26 },
                        FG,
                        true,
                        false,
                    );

                    if home && max > 0 {
                        if begin > 0 {
                            self.icon_button(
                                d,
                                [l + span - 88, yy, 38, 38],
                                0xe76b,
                                Act::Shift(label.clone(), begin.saturating_sub(step)),
                            )
                        }
                        if begin < max {
                            self.icon_button(
                                d,
                                [l + span - 38, yy, 38, 38],
                                0xe76c,
                                Act::Shift(label.clone(), (begin + step).min(max)),
                            )
                        }
                    }
                }
                yy += if width > 2050 { 70 } else { 55 };
                if view == "List" && !sofa {
                    for v in items {
                        let r = [l, yy, span, 128];
                        yy += 140;
                        if yy < 77 || r[1] > height {
                            continue;
                        }
                        let hot = inside(r, self.mouse) || self.focused(r);
                        style::matte(d, r, style::CARD_CORNER, hot);
                        self.poster(d, [l + 8, r[1] + 8, 75, 112], v, false, false);
                        d.label(
                            [l + 104, r[1] + 10, span - 140, 32],
                            txt(v, "Name"),
                            21,
                            if hot { accent() } else { FG },
                            true,
                            false,
                        );
                        d.label(
                            [l + 104, r[1] + 42, span - 140, 26],
                            &format!(
                                "{}    {}",
                                library_metadata(v, library),
                                badges(v)
                                    .iter()
                                    .map(|b| b.0.clone())
                                    .collect::<Vec<_>>()
                                    .join("    ")
                            ),
                            15,
                            accent(),
                            true,
                            false,
                        );
                        d.label(
                            [l + 104, r[1] + 72, span - 140, 44],
                            txt(v, "Overview"),
                            16,
                            DIM,
                            false,
                            false,
                        );
                        self.hits.push((r, Act::Info(v.clone())));
                    }
                    continue;
                }
                for (i, v) in items[begin..end].iter().enumerate() {
                    let x = l + (i as i32 % cols) * (cw + gap);
                    let y = yy + (i as i32 / cols) * line;
                    if y > height || y + line < 77 {
                        continue;
                    }
                    let r = [x, y, cw, line - 22];
                    let focused = self.focused(r);
                    let over = self.mouse.1 >= 77 && inside(r, self.mouse) && !focused;
                    let hot = !self.scrolling() && (over || focused);
                    // Focus has its outline; only the pointer lifts a card.
                    let lift = if hot && over && self.prefs[3] && !style::reduced() {
                        self.hover_started
                            .map_or(4, |t| card_lift(t.elapsed().as_secs_f32()))
                    } else {
                        0
                    };
                    let (x, y, cw, ch) = (x - lift, y - 2 * lift, cw + 2 * lift, ch + 2 * lift);
                    if hot && over {
                        let id = txt(v, "Id");
                        let glow = *self.hub.fx.glows.entry(id.to_owned()).or_insert_with(|| {
                            let path = format!("/Items/{}/Images/", enc(id));
                            self.art
                                .iter()
                                .find_map(|(k, img)| {
                                    if k.starts_with(&path) && !k.contains("Logo") {
                                        img.as_ref().map(|im| im.hue(d.0))
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or(accent())
                        });
                        for n in [5, 2] {
                            d.soft_panel(
                                [x - n, y - n, cw + 2 * n, ch + 2 * n],
                                0xff000000
                                    | style::mix(
                                        style::palette().1,
                                        glow,
                                        if n == 2 { 65 } else { 16 },
                                    ),
                                style::CARD_CORNER + 2 * n,
                            );
                        }
                    }
                    let episode = txt(v, "Type") == "Episode";
                    if wide && !episode && v["BackdropImageTags"][0].is_string() {
                        let key = hub::image_path(v, "Backdrop/0", "maxWidth=900&quality=88");
                        if !matches!(self.art.get(&key), Some(Some(_)))
                            || self.art_fades.contains_key(&key)
                        {
                            d.panel([x, y, cw, ch], PANEL, style::CARD_CORNER);
                        }
                        self.card_image(d, [x, y, cw, ch], key, resume)
                    } else {
                        self.poster(d, [x, y, cw, ch], v, wide, resume)
                    }
                    let length = num(v, "RunTimeTicks");
                    let progress = pos(v);
                    if hot && !resume {
                        let fade = (ch / 2).min(148);
                        let saved = d.round_clip([x, y, cw, ch], style::CARD_CORNER);
                        d.wash([x, y + ch - fade, cw, fade], 0x00050911, 0xff050911, true);
                        d.unclip(saved);
                    }
                    if hot && !resume {
                        if let Some(score) = v["CommunityRating"].as_f64().filter(|n| *n > 0.) {
                            d.panel([x + 10, y + 10, 68, 29], BG, 29);
                            d.glyph([x + 16, y + 10, 18, 29], 0xe735, 13, 0xffce64);
                            d.label(
                                [x + 34, y + 10, 38, 29],
                                &format!("{score:.1}"),
                                14,
                                FG,
                                true,
                                true,
                            );
                        }
                        let format = badges(v)
                            .into_iter()
                            .filter(|(_, c)| *c == accent())
                            .map(|(s, _)| s)
                            .collect::<Vec<_>>()
                            .join("  ");
                        d.label(
                            [x + 12, y + ch - 61, cw - 78, 32],
                            &format,
                            14,
                            accent(),
                            true,
                            false,
                        );
                    }
                    if length > 0 && progress > 0 {
                        d.panel([x + 10, y + ch - 12, cw - 20, 5], TRACK, 5);
                        d.panel(
                            [
                                x + 10,
                                y + ch - 12,
                                ((cw - 20) as i64 * progress.min(length) / length) as i32,
                                5,
                            ],
                            accent(),
                            5,
                        );
                        if wide {
                            style::optical(d, [x + 12, y + 12, 104, 28], 14, false);
                            d.label(
                                [x + 12, y + 12, 104, 28],
                                &format!(
                                    "{} min left",
                                    ((length - progress + 599999999) / 600000000).max(1)
                                ),
                                14,
                                FG,
                                true,
                                true,
                            )
                        }
                    } else if v["UserData"]["Played"] == true {
                        d.panel([x + cw - 40, y + 10, 30, 30], BG, 30);
                        d.glyph([x + cw - 40, y + 10, 30, 30], 0xe73e, 16, accent())
                    }
                    if resume {
                        let (size, title_offset) = resume_text_layout(cw, ch, episode, sofa);
                        let pad = (cw / 23).clamp(12, 22);
                        let diameter = (cw / 8).clamp(36, 52);
                        let bottom = y + ch - 22;
                        let cap = cw - 3 * pad - diameter;
                        let name = if episode {
                            txt(v, "SeriesName")
                        } else {
                            txt(v, "Name")
                        };
                        let sub = if episode && ch < 150 {
                            format!(
                                "S{:02} E{:02}  {}",
                                num(v, "ParentIndexNumber"),
                                num(v, "IndexNumber"),
                                txt(v, "Name")
                            )
                        } else if episode {
                            txt(v, "Name").to_owned()
                        } else {
                            metadata(v, false)
                        };
                        let title_y = y + title_offset;
                        d.label(
                            [x + pad, title_y, cap, size + 7],
                            name,
                            size + 3,
                            FG,
                            true,
                            false,
                        );
                        if episode && ch >= 150 {
                            d.label(
                                [x + pad, title_y + size + 8, cap, size + 3],
                                &format!(
                                    "S{:02}  E{:02}",
                                    num(v, "ParentIndexNumber"),
                                    num(v, "IndexNumber")
                                ),
                                (size - 5).max(13),
                                0xd0d9e6,
                                true,
                                false,
                            );
                        }
                        d.label(
                            [x + pad, bottom - size - 6, cap, size + 6],
                            &sub,
                            size - 1,
                            0xe0e5ef,
                            false,
                            false,
                        );
                        let play = [
                            x + cw - pad - diameter,
                            bottom - diameter - 3,
                            diameter,
                            diameter,
                        ];
                        d.soft_panel(play, 0xff000000 | if hot { accent() } else { FG }, diameter);
                        d.glyph(play, 0xe768, diameter * 2 / 5, BG);
                        self.hits.push((r, Act::Open(v.clone())));
                        self.hits.push((play, Act::Now(v.clone())));
                        let more = [x + cw - 51, y + 9, 40, 35];
                        let over = !self.scrolling() && inside(more, self.mouse);
                        d.soft_panel(
                            more,
                            if over {
                                0xff000000 | accent()
                            } else {
                                0xd5090c12
                            },
                            24,
                        );
                        for n in 0..3 {
                            d.panel(
                                [more[0] + 10 + 8 * n, more[1] + 15, 4, 4],
                                if over { BG } else { FG },
                                4,
                            );
                        }
                        self.hits.push((more, Act::Menu(v.clone())));
                        continue;
                    }
                    unwatched_badge(d, [x, y, cw, ch], v);
                    if hot && txt(v, "Type") == "Series" {
                        self.hits.push((r, Act::Open(v.clone())));
                        self.icon_button(
                            d,
                            [x + cw - 62, y + ch - 66, 48, 48],
                            0xe946,
                            Act::Info(v.clone()),
                        );
                    } else if hot && !matches!(txt(v, "Type"), "Series" | "BoxSet") {
                        let play = [x + cw - 61, y + ch - 68, 48, 48];
                        d.soft_panel(play, 0xff000000 | accent(), 48);
                        d.glyph(play, 0xe768, 21, BG);
                        self.hits.push((r, Act::Open(v.clone())));
                        self.hits.push((play, Act::Now(v.clone())));
                    } else {
                        self.hits.push((r, Act::Open(v.clone())))
                    }
                    {
                        let top = if episode {
                            txt(v, "SeriesName")
                        } else {
                            txt(v, "Name")
                        };
                        d.label(
                            [x, y + ch + 10, cw, textsize + 8],
                            top,
                            textsize,
                            if hot { accent() } else { FG },
                            true,
                            false,
                        );
                        let sub = if episode {
                            title(v)
                        } else {
                            library_metadata(v, library)
                        };
                        d.label(
                            [x, y + ch + textsize + 19, cw, textsize + 6],
                            &sub,
                            textsize - 2,
                            DIM,
                            false,
                            false,
                        );
                    }
                }
                yy += ((end - begin) as i32 + cols - 1) / cols * line + 7;
            }
            self.sections = sections;
            if let Page::Browse(n, f, start) = &page {
                if *start >= 60 {
                    self.button(
                        d,
                        [l, yy, 130, 44],
                        "Previous",
                        Act::Go(Page::Browse(n.clone(), f.clone(), start - 60)),
                        false,
                    )
                }
                if self.sections.first().is_some_and(|s| s.1.len() == 60) {
                    self.button(
                        d,
                        [l + 148, yy, 130, 44],
                        "Next",
                        Act::Go(Page::Browse(n.clone(), f.clone(), start + 60)),
                        true,
                    )
                }
                yy += 72
            }
            self.limit = (yy + self.scroll - height).max(0);
            if self.limit > 0
                && (self.scrolling()
                    || self.hub.fx.scroll_mark.is_some()
                    || self.mouse.0 >= width - 18)
            {
                let h = ((height - 80) * height / (height + self.limit)).max(28);
                d.panel(
                    [
                        width - 8,
                        80 + ((height - 80 - h) as i64 * self.scroll as i64 / self.limit as i64)
                            as i32,
                        4,
                        h,
                    ],
                    if style::reduced() || self.scrolling() || self.mouse.0 >= width - 18 {
                        TRACK
                    } else {
                        style::mix(
                            TRACK,
                            BG,
                            self.hub.fx.scroll_mark.map_or(0, |t| {
                                ((t.elapsed().as_millis().saturating_sub(1220) * 100 / 230)
                                    .min(100)) as u32
                            }),
                        )
                    },
                    4,
                )
            }
            if !self.status.is_empty() {
                let bare = self.sections.iter().all(|(_, items)| items.is_empty());
                if !bare {
                    self.status_bar(d, [l, height - 62, span.min(720), 46]);
                } else {
                    let heading = match &page {
                        Page::Home => "Home",
                        Page::Browse(n, ..) | Page::Series(_, n) => n,
                    };
                    let top = if width >= 1800 { 108 } else { 92 };
                    let size = if width > 2050 { 34 } else { 26 };
                    d.label([l, top, span - 145, 42], heading, size, FG, true, false);
                    let top = top + if width > 2050 { 66 } else { 52 };
                    let filtered = library.map(|n| self.active_filters(n)).unwrap_or_default();
                    let none = self.status == NO_TITLES;
                    let text = if none && !filtered.is_empty() {
                        format!("No titles match {}.", filtered.join(", "))
                    } else {
                        self.status.clone()
                    };
                    let ink = if self.busy || none { DIM } else { ALERT };
                    let rows = if d.label_width(&text, 19, false) > span {
                        2
                    } else {
                        1
                    };
                    d.paragraph([l, top, span, 25 * rows], &text, 19, ink);
                    let top = top + 25 * rows + 14;
                    if self.busy {
                        let act = Act::CancelLoad;
                        self.button(d, [l, top, 140, 40], "Cancel load", act, false);
                        for i in 0..4 {
                            let card = [l + i * (span / 4), top + 58, span / 4 - 14, span / 6];
                            style::shimmer(d, card)
                        }
                    } else if !none {
                        self.button(d, [l, top, 140, 40], "Try again", Act::Reload, true);
                    } else if !filtered.is_empty() {
                        let act = Act::Pick("clear");
                        self.button(d, [l, top, 166, 40], "Reset filters", act, true);
                    } else if library.is_some() {
                        self.button(d, [l, top, 166, 40], "Refresh library", Act::Reload, false);
                    } else if !home {
                        let act = Act::Go(Page::Home);
                        self.button(d, [l, top, 150, 40], "Back to Home", act, false);
                    } else {
                        self.button(d, [l, top, 140, 40], "Refresh", Act::Reload, false);
                    }
                }
            }
        }
        self.hits.retain_mut(|(r, _)| {
            if r[1] < 77 {
                r[3] -= 77 - r[1];
                r[1] = 77
            }
            r[3] > 0
        });
        self.navigation(d, width, &page);
        self.hub.fx.finish(d, width, height);
        self.popup_draw(d, width, height);
        if self.activity.popover {
            self.activity_popover(d, width, height);
        }
        if self.quick || self.welcome {
            self.quick_draw(d, width, height);
        }
    }
    /// A message on a page that has content, with what can be done about it.
    unsafe fn status_bar(&mut self, d: &Brush, [x, y, w, h]: Box4) {
        style::matte(d, [x, y, w, h], style::CONTROL_CORNER, false);
        let problem = !self.busy && self.status != CANCELLED;
        let retry = self.detail.as_ref().filter(|_| self.play_failed).map(pos);
        let action = match retry {
            _ if self.busy => Some(("Cancel", Act::CancelLoad)),
            Some(start) => Some(("Try again", Act::Play(start))),
            None => None,
        };
        let ink = if problem { ALERT } else { FG };
        let icon = if problem { 0xe7ba } else { 0xe946 };
        d.glyph([x + 10, y, 30, h], icon, 17, ink);
        let room = w - 62 - if action.is_some() { 122 } else { 0 };
        let size = if d.label_width(&self.status, 16, true) > room {
            14
        } else {
            16
        };
        d.label([x + 46, y, room, h], &self.status, size, ink, true, false);
        if let Some((label, act)) = action {
            self.button(d, [x + w - 122, y + 5, 114, h - 10], label, act, false);
        }
    }
    pub unsafe fn navigation(&mut self, d: &Brush, width: i32, page: &Page) {
        let pad = margin(width);
        let l = pad;
        let home = matches!(page, Page::Home);
        let heading = if self.settings {
            "Settings".to_string()
        } else if self.detail.is_some() {
            "Details".into()
        } else {
            match &page {
                Page::Home => "Home".into(),
                Page::Browse(n, ..) | Page::Series(_, n) => n.clone(),
            }
        };
        if self.scroll > 0 && !self.settings && self.detail.is_none() {
            d.panel([0, 0, width, 78], style::palette().1, 0);
            d.wash(
                [0, 0, width, 78],
                ((self.scroll.min(230) as u32 / 3) << 24) | style::palette().1,
                0x02000000 | style::palette().1,
                true,
            );
        } else if home
            && self.prefs[1]
            && self.detail.is_none()
            && !self.settings
            && (self.scroll == 0 || self.spotlight.is_some())
        {
            d.wash(
                [0, 0, width, 142],
                0x73000000 | style::palette().1,
                style::palette().1,
                true,
            )
        } else if self.detail.is_none() || self.settings || style::opaque() {
            d.panel([0, 0, width, 77], BG, 0);
        }
        let big = width >= 1800;
        let primary = matches!(page, Page::Home)
            || matches!(page,Page::Browse(name,_,0) if matches!(name.as_str(),"Movies"|"Series"|"Favourites"));
        let back = self.settings || self.detail.is_some() || (!primary && self.stack.len() > 1);
        if back {
            self.icon_button(d, [l, 17, 44, 44], 0xe72b, Act::Back)
        }
        let brand = l + if back { 56 } else { 0 };
        if width >= 1120 || !back {
            d.logo(brand, 20);
            self.hits.push(([brand, 12, 140, 54], Act::Go(Page::Home)));
        }
        let big_screen = self.hub.config["cinema"] == true && width >= 1600;
        let navwidth = if big_screen {
            560
        } else if width >= 1800 {
            424
        } else if width >= 1300 {
            380
        } else if width < 1120 {
            285
        } else {
            324
        };
        let left = if width >= 1800 {
            let (sx, _) = search_rect(width, pad);
            ((width - navwidth) / 2)
                .min(sx - 62 - navwidth)
                .max(brand + 145)
        } else if width < 1120 && back {
            brand
        } else {
            brand + 145
        };
        for (i, (name, act)) in [
            ("Home", Act::Go(Page::Home)),
            ("Movies", browse("Movies", "Movie")),
            ("Series", browse("Series", "Series")),
            ("Favourites", favourites()),
        ]
        .into_iter()
        .enumerate()
        {
            let w = navwidth / 4;
            let x = left + i as i32 * w;
            let r = [x, 17, w + if i == 3 { 8 } else { 0 }, 42];
            let active = name == heading
                || (name == "Series"
                    && matches!(page, Page::Series(..))
                    && !self.settings
                    && self.detail.is_none());
            let hot = inside(r, self.mouse);
            if active {
                let mut center = x + r[2] / 2;
                if let Some((stamp, from, _)) = self
                    .hub
                    .fx
                    .tab_motion
                    .filter(|(_, _, to)| *to == i && !style::reduced())
                {
                    let t = (stamp.elapsed().as_secs_f32() / 0.21).min(1.);
                    let old = left + from as i32 * w + w / 2 + if from == 3 { 4 } else { 0 };

                    center += ((old - center) as f32 * (1. - t).powi(3)).round() as i32;
                }
                d.soft_panel([center - 16, 54, 32, 3], 0xff000000 | accent(), 3);
            }
            d.label(
                r,
                name,
                if big_screen {
                    23
                } else if big {
                    18
                } else if width < 1120 {
                    14
                } else {
                    16
                },
                if active || hot { FG } else { DIM },
                active,
                true,
            );
            self.hits.push((r, act));
        }
        let right = width - pad.max(130);
        if self.detail.is_none() && !self.settings {
            let (sx, _) = search_rect(width, pad);
            let nav_end = left + navwidth + 12;
            let room = sx - nav_end;
            if room >= 108 {
                {
                    let r = [sx - 98, 19, 86, 38];
                    d.label(
                        r,
                        "Explore",
                        16,
                        if inside(r, self.mouse) { accent() } else { DIM },
                        true,
                        true,
                    );
                    self.hits.push((r, Act::Explore));
                }
            } else {
                self.icon_button(d, [sx - 46, 19, 38, 38], 0xe774, Act::Explore)
            }
        }
        self.icon_button(d, [right - 44, 19, 38, 38], 0xe713, Act::Settings);
        self.icon_button(d, [right - 94, 19, 38, 38], 0xe716, Act::ActivityPopover);
        if self.detail.is_none() && !self.settings {
            let (sx, sw) = search_rect(width, pad);
            style::optical(
                d,
                [sx, 19, sw, 38],
                38,
                inside([sx, 19, sw, 38], self.mouse),
            );
            d.glyph([sx + 2, 19, 43, 38], 0xe721, 17, DIM);
            if GetFocus() != self.edits[3] && GetWindowTextLengthW(self.edits[3]) == 0 {
                d.label(
                    [sx + 40, 19, sw - 78, 38],
                    if sw >= 240 { "Search titles" } else { "Search" },
                    if sw < 150 { 14 } else { 16 },
                    DIM,
                    false,
                    false,
                );
            }
            if sw >= 240 && GetFocus() != self.edits[3] && GetWindowTextLengthW(self.edits[3]) == 0
            {
                let key = [sx + sw - 96, 27, 52, 22];
                d.soft_panel(key, 0x20ffffff, 10);
                d.label(key, "Ctrl+F", 12, FG, true, true);
            }
            self.hits.push(([sx, 19, sw - 40, 38], Act::Focus));
            self.icon_button(d, [sx + sw - 37, 21, 34, 34], 0xe72a, Act::Search);
        }
    }
    unsafe fn cinema(&mut self, d: &Brush, [x, y, a, b]: Box4, v: &Value, index: i32, count: i32) {
        let full = [x, y, a, b];
        d.panel(full, BG, 0);
        let previewing = self.spotlight.is_some() && self.deck.is_none();
        // Keep the cinematic canvas dark while a clip buffers. If it fails or
        // the user explicitly stops it, restore the licensed library artwork.
        let mut glare = 0;
        let show_art = !previewing || self.preview.failed || self.preview.stopped();
        if !show_art {
            if self.preview.selected() {
                self.preview.paint_home(d.0, full);
            }
        } else if v["BackdropImageTags"][0].is_string() || v["ImageTags"]["Primary"].is_string() {
            let kind = if v["BackdropImageTags"][0].is_string() {
                "Backdrop/0"
            } else {
                "Primary"
            };
            let art = hub::image_path(v, kind, "maxWidth=1920&quality=90");
            if let Some(Some(image)) = self.art.get(&art) {
                glare = image.glare();
            }
            self.image(d, full, art);
        }
        if show_art {
            let id = txt(v, "Id");
            let hue = if self.hub.enabled("ambient") && !style::opaque() {
                let path = format!("/Items/{}/Images/", enc(id));
                if let Some(c) = self.hub.fx.glows.get(id) {
                    *c
                } else if let Some(im) = self.art.iter().find_map(|(k, i)| {
                    if k.starts_with(&path) && !k.contains("Logo") {
                        i.as_ref()
                    } else {
                        None
                    }
                }) {
                    let c = im.hue(d.0);
                    self.hub.fx.glows.insert(id.to_owned(), c);
                    c
                } else {
                    style::palette().4
                }
            } else {
                style::palette().2
            };
            cinema_fade(d, full, (b / 3).max(170), style::mix(0x172436, hue, 25));
            // Keep the navigation readable over pale artwork.
            if glare > 150 {
                d.wash([x, y, a, 150], 0x58090c12, 0x00090c12, true);
            }
        }
        let pad = margin(a);
        let left = x + pad;
        let big = a >= 2100;
        let font = if big {
            23
        } else if a >= 1500 {
            19
        } else {
            16
        };
        let width = (a * 42 / 100).clamp(410, 960);
        let btn = (b / 13).clamp(44, 66);
        let base = y + b - (b / 6).clamp(54, 186) - btn;
        let top = y + (b * 19 / 100).max(92);
        let logo_h = ((base - top) * if b < 430 { 25 } else { 37 } / 100).clamp(40, 232);
        if self.hub.fx.last_id != txt(v, "Id") {
            self.hub.fx.last_id = txt(v, "Id").into();
            if !style::reduced() {
                self.hub.fx.logo = Some(std::time::Instant::now());
            }
        }
        let offset = self.hub.fx.logo.map_or(0, |t| {
            (18. * (1. - t.elapsed().as_secs_f32() / 0.65).max(0.).powi(3)) as i32
        });
        let logo_w = (a * 41 / 100).clamp(380, 1180) - offset;
        let logo_top = top + offset;
        let logo = hub::image_path(v, "Logo", "maxWidth=1280&format=Png");
        let available = v["ImageTags"]["Logo"].is_string();
        if !available || !matches!(self.art.get(&logo), Some(Some(_))) {
            // Letters such as g reach below a box as low as the smallest one.
            d.label(
                [left, logo_top - 4, logo_w, logo_h - offset + 8],
                txt(v, "Name"),
                (logo_h * 62 / 100).clamp(34, 100),
                FG,
                true,
                false,
            );
        }
        if available {
            self.image(d, [left, logo_top, logo_w, logo_h - offset], logo)
        }
        let meta = top + logo_h + if b > 580 { 22 } else { 8 };
        let mut fields = vec![];
        let mut inset = 0;
        if let Some(n) = v["CommunityRating"].as_f64().filter(|r| *r > 0.) {
            inset = font * 4;
            d.glyph([left, meta, font, 30], 0xe735, font - 2, 0xffce64);
            d.label(
                [left + font + 6, meta, inset - font - 6, 30],
                &format!("{n:.1}"),
                font,
                0xffdc8c,
                true,
                false,
            );
        }
        if num(v, "ProductionYear") > 0 {
            fields.push(num(v, "ProductionYear").to_string())
        }
        if !txt(v, "OfficialRating").is_empty() {
            fields.push(txt(v, "OfficialRating").into())
        }
        if txt(v, "Type") == "Series" {
            match num(v, "ChildCount") {
                0 => fields.push("Series".into()),
                1 => fields.push("1 season".into()),
                n => fields.push(format!("{n} seasons")),
            }
        } else {
            let ticks = num(v, "RunTimeTicks").saturating_sub(pos(v));
            if let Some(end) = deck::finishes(ticks) {
                fields.push(format!("Ends {end} if played now"))
            }
        }
        d.label(
            [left + inset, meta, width - inset, 30],
            &fields.join("   •   "),
            font - 1,
            FG,
            true,
            false,
        );
        let genres = v["Genres"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .take(3)
                    .collect::<Vec<_>>()
                    .join("   •   ")
            })
            .unwrap_or_default();
        let mut start = meta + 34;
        if !genres.is_empty() && base - start >= 2 * (font + 5) + 38 {
            d.label(
                [left, start, width, 29],
                &genres,
                font - 1,
                accent(),
                true,
                false,
            );
            start += if big { 50 } else { 36 };
        }
        let available = base - start - 12;
        if available >= font + 5 {
            d.paragraph(
                [left, start, width, available.min((font + 6) * 4)],
                txt(v, "Overview"),
                font,
                0xe0e4ed,
            );
        }
        let series = txt(v, "Type") == "Series";
        let label = if series {
            "Episodes"
        } else if pos(v) > 0 {
            "Resume"
        } else {
            "Play"
        };
        let button = [left, base, btn * 3 + 12, btn];
        d.soft_panel(
            button,
            0xff000000
                | if inside(button, self.mouse) {
                    accent()
                } else {
                    FG
                },
            btn,
        );
        // Measure the actual label and centre the icon/text as a single group.
        let label_width = d.label_width(label, font + 1, true);
        let icon_width = font + 4;
        let group = icon_width + 9 + label_width;
        let bx = button[0] + (button[2] - group) / 2;
        d.glyph(
            [bx, base, icon_width, btn],
            if series { 0xe8fd } else { 0xe768 },
            font,
            BG,
        );
        d.label(
            [bx + icon_width + 9, base, label_width + 3, btn],
            label,
            font + 1,
            BG,
            true,
            true,
        );
        self.hits.push((
            button,
            if series {
                Act::Open(v.clone())
            } else {
                Act::Now(v.clone())
            },
        ));
        // Text scales with window width, while button height follows the hero height.
        let info_label = "More info";
        let text_width = d.label_width(info_label, font, true) + 6;
        let info_group = icon_width + 8 + text_width;
        let info_width = (btn * 2 + 32).max(info_group + 28);
        let info = [left + button[2] + 10, base, info_width, btn];
        let ix = info[0] + (info_width - info_group) / 2;
        let info_hot = inside(info, self.mouse);
        style::optical(d, info, btn, info_hot);
        d.glyph(
            [ix, base, icon_width, btn],
            0xe946,
            font,
            if info_hot { accent() } else { FG },
        );
        d.label(
            [ix + icon_width + 8, base, text_width, btn],
            info_label,
            font,
            FG,
            true,
            true,
        );
        self.hits.push((info, Act::Info(v.clone())));
        if self.deck.is_none() {
            let (label, icon, active) = if !previewing {
                ("Play preview", 0xe768, false)
            } else if self.preview.failed {
                ("Retry preview", 0xe72c, false)
            } else if self.preview.paused {
                ("Replay preview", 0xe72c, false)
            } else if !self.preview.available {
                ("Loading preview…", 0xe71a, true)
            } else if self.prefs[0] {
                (self.preview.caption(), 0xe71a, true)
            } else {
                ("Stop preview", 0xe71a, true)
            };
            let r = [a - pad - 174, y + 86, 174, 36];
            let hot = inside(r, self.mouse);
            style::optical(d, r, 36, hot);
            let ink = if hot { accent() } else { FG };
            d.glyph([r[0] + 9, r[1], 25, r[3]], icon, 14, ink);
            d.label(
                [r[0] + 36, r[1], r[2] - 45, r[3]],
                label,
                14,
                ink,
                true,
                false,
            );
            if active && self.preview.available {
                d.soft_panel(
                    [r[0] + r[2] - 14, r[1] + 15, 6, 6],
                    0xff000000 | accent(),
                    6,
                );
            }
            self.hits.push((r, Act::Trailer));
        }
        if count > 1 {
            for (i, icon) in [(0, 0xe76b), (1, 0xe76c)] {
                self.icon_button(
                    d,
                    [x + a - pad - 92 + i * 48, y + b / 2 - 22, 44, 44],
                    icon,
                    Act::Spotlight((index + 2 * i - 1).rem_euclid(count)),
                );
            }
            let gap = (a / 135).clamp(7, 18);
            let tile = ((a * 42 / 100 - gap * (count - 1)) / count).clamp(44, 98);
            let th = (tile * 9 / 16).clamp(32, 56);
            // Fixed hit targets keep the next title under the pointer when selection changes.
            let mut xx = x + a - pad - (tile + gap) * count + gap;
            let row = base + (btn - th) / 2;
            let mut hint = None;
            let mut selected = None;
            for i in 0..count {
                let active = i == index;
                let w = tile;
                let r = [xx, row, w, th];
                let hot = inside(r, self.mouse);
                let (name, key) = self.reels[i as usize].clone();
                if hot || self.key_focus.is_some_and(|f| f[0] == r[0] && f[1] == r[1]) {
                    hint = Some((name.clone(), xx + w / 2));
                }
                if active {
                    selected = Some((name.clone(), xx + w / 2));
                }
                if active || hot {
                    d.soft_panel(
                        [xx - 2, row - 2, w + 4, th + 4],
                        0xff000000 | if hot { FG } else { accent() },
                        22,
                    );
                }
                d.panel(r, 0x182131, style::CARD_CORNER);
                if !matches!(self.art.get(&key), Some(Some(_))) {
                    d.label([xx + 3, row, w - 6, th], &name, 13, FG, true, true);
                }
                self.image(d, r, key);
                if active && self.preview.elapsed() > 0. {
                    d.panel([xx + 7, row + th - 8, w - 14, 4], TRACK, 4);
                    d.panel(
                        [
                            xx + 7,
                            row + th - 8,
                            (((w - 14) as f32 * self.preview.elapsed() / 30.) as i32).max(3),
                            4,
                        ],
                        accent(),
                        4,
                    );
                }
                self.hits.push((r, Act::Spotlight(i)));
                xx += w + gap;
            }
            if let Some((name, middle)) = hint.or(selected) {
                // Centred under its picture, kept inside the strip's right edge.
                let span = (d.label_width(&name, 15, true) + 8).min(a / 2);
                let at = (middle - span / 2).min(x + a - pad - span);
                d.label([at, row + th + 6, span, 23], &name, 15, FG, true, true);
            }
        }
    }
    pub unsafe fn banner(
        &mut self,
        d: &Brush,
        [l, yy, span, h]: Box4,
        v: &Value,
        index: i32,
        count: i32,
    ) {
        if count > 0 {
            let key = (
                txt(v, "Id").to_owned(),
                span,
                h,
                index,
                count,
                self.spotlight.is_some(),
            );
            let mut cache = self.hero_cache.take().unwrap_or_else(|| HeroCache {
                surface: window::Surface::new(d.0),
                key: Default::default(),
                hits: Vec::new(),
                previous: None,
            });
            if !cache.surface.reserve(d.0, span, h) {
                self.cinema(d, [l, yy, span, h], v, index, count);
                return;
            }
            if self.scrolling() || style::reduced() {
                cache.previous = None;
            } else if !cache.key.0.is_empty()
                && cache.key.0 != key.0
                && cache.key.1 == span
                && cache.key.2 == h
            {
                let mut old = window::Surface::new(d.0);
                if old.reserve(d.0, span, h) {
                    scale::blit(old.dc, 0, 0, span, h, cache.surface.dc, 0, 0, SRCCOPY);
                    cache.previous = Some((old, std::time::Instant::now()));
                }
            }
            // Store the composed picture without fixed navigation. Keep hit targets in
            // picture coordinates so scrolling never leaves clickable controls behind.
            if !self.scrolling() || cache.key != key {
                let n = self.hits.len();
                let mouse = self.mouse;
                self.mouse = if self.scrolling() {
                    (-1, -1)
                } else {
                    (mouse.0 - l, mouse.1 - yy)
                };
                self.cinema(&Brush(cache.surface.dc), [0, 0, span, h], v, index, count);
                self.mouse = mouse;
                cache.hits.clear();
                cache.hits.extend(self.hits.drain(n..));
                cache.key = key;
            }
            let crop = (-yy).max(0);
            scale::blit(
                d.0,
                l,
                yy + crop,
                span,
                h - crop,
                cache.surface.dc,
                0,
                crop,
                SRCCOPY,
            );
            if let Some((old, stamp)) = &cache.previous {
                let t = (stamp.elapsed().as_secs_f32() / 0.24).clamp(0., 1.);
                if t < 1. {
                    AlphaBlend(
                        d.0,
                        l,
                        yy + crop,
                        span,
                        h - crop,
                        old.dc,
                        0,
                        crop,
                        span,
                        h - crop,
                        BLENDFUNCTION {
                            BlendOp: AC_SRC_OVER as u8,
                            BlendFlags: 0,
                            SourceConstantAlpha: (255. * (1. - t).powi(2)) as u8,
                            AlphaFormat: 0,
                        },
                    );
                } else {
                    cache.previous = None;
                }
            }
            self.hits
                .extend(cache.hits.iter().cloned().map(|(mut r, act)| {
                    r[0] += l;
                    r[1] += yy;
                    (r, act)
                }));
            self.hero_cache = Some(cache);
        }
    }
    /// Whether the next frame can be drawn by Direct2D alone: a library grid or
    /// a title page without the search field or a surface that blurs the page.
    pub unsafe fn native_page(&self) -> bool {
        let search = self.edits[3];
        self.api.is_some()
            && self.hub.ctx.popup.is_none()
            && !self.quick
            && !self.welcome
            && (self.detail.is_some()
                || matches!(
                    self.stack.last(),
                    Some((Page::Browse(..) | Page::Series(..), _))
                ) && GetFocus() != search
                    && GetWindowTextLengthW(search) == 0)
    }
    /// Pull back a page that became shorter than its scroll position.
    pub fn past_end(&mut self) -> bool {
        let past = !self.busy && self.scroll > self.limit;
        if past {
            self.scroll = self.limit;
            self.target = self.limit;
        }
        past
    }
    pub fn scrolling(&self) -> bool {
        if self.activity.open || self.web_home.is_some() {
            return false;
        }
        if self.settings {
            return self.settings_state.scroll != self.settings_state.target
                && self.hub.editing.is_empty();
        }
        self.scroll != self.target && !self.busy && self.detail.is_none()
    }
    pub fn scroll_by(&mut self, pixels: i32) -> bool {
        if pixels == 0 || self.activity.open || self.web_home.is_some() {
            return false;
        }
        self.hub.fx.scroll_mark = Some(std::time::Instant::now());
        let smooth = self.prefs[3] && !style::reduced();
        if self.settings && self.hub.editing.is_empty() {
            let st = &mut self.settings_state;
            let prior = st.target - st.scroll;
            let reversal = prior != 0 && prior.signum() != pixels.signum();
            let first = prior == 0 || reversal;
            if first {
                st.target = st.scroll;
                st.motion.reset(st.scroll);
            }
            st.target = st.target.saturating_add(pixels).clamp(0, st.limit);
            if !smooth {
                st.scroll = st.target;
                st.motion.reset(st.scroll);
                return true;
            }
            if first && st.target != st.scroll {
                st.clock = Some(std::time::Instant::now());
                st.scroll = st.motion.step(st.scroll, st.target, 0.012, true);
                return true;
            }
            return false;
        }
        if self.busy || self.detail.is_some() || self.settings {
            return false;
        }
        let pending = self.target - self.scroll;
        let reversal = pending != 0 && pending.signum() != pixels.signum();
        let first = pending == 0 || reversal;
        if first {
            self.target = self.scroll;
            self.scroll_motion.reset(self.scroll);
        }
        self.target = self.target.saturating_add(pixels).clamp(0, self.limit);
        self.hover_started = None;
        self.art_fades.clear();
        if !smooth {
            self.scroll = self.target;
            self.scroll_motion.reset(self.scroll);
            return true;
        }
        if first && self.target != self.scroll {
            self.scroll_clock = Some(std::time::Instant::now());
            self.scroll = self
                .scroll_motion
                .step(self.scroll, self.target, 0.012, true);
            return true;
        }
        false
    }
    pub fn animate(&mut self) -> bool {
        let mut dirty = self.hub.fx.tick(self.busy) | self.popup_moving() | self.tip_due();
        dirty |= std::mem::take(&mut self.focus.dirty);
        if self
            .art_retry_visible
            .is_some_and(|t| t <= std::time::Instant::now())
        {
            self.art_retry_visible = None;
            dirty = true;
        }
        if !self.art_jobs.is_empty()
            && !style::reduced()
            && !self.scrolling()
            && self.deck.is_none()
            && !self.settings
            && self.web_home.is_none()
            && self
                .hub
                .fx
                .placeholder
                .is_none_or(|t| t.elapsed().as_millis() >= 50)
        {
            self.hub.fx.placeholder = Some(std::time::Instant::now());
            dirty = true;
        }
        if let Some(c) = self.hero_cache.as_mut() {
            if let Some((_, stamp)) = &c.previous {
                dirty = true;
                if stamp.elapsed().as_millis() >= 240 || self.scroll >= c.key.2 || style::reduced()
                {
                    c.previous = None;
                }
            }
        }
        if !self.art_fades.is_empty() {
            dirty = true;
            self.art_fades
                .retain(|_, t| !style::reduced() && t.elapsed().as_millis() < 160);
        }
        if let Some((_, _, _, count)) = &self.spotlight {
            if !self.scrolling() {
                if *count == 0 && !self.hub.hidden && self.hub.last_move.elapsed().as_secs() >= 3 {
                    self.hub.hidden = true;
                    dirty = true;
                } else if *count == 0
                    && !self.hub.hidden
                    && !style::reduced()
                    && !self.preview.paused
                    && !self.preview.failed
                    && self.hub.last_move.elapsed().as_millis() >= 2650
                {
                    dirty = true;
                }
                if *count > 1
                    && self.scroll == 0
                    && self.hub.enabled("rotate")
                    && !style::reduced()
                    && self.hub.since.elapsed().as_secs() >= 30
                    && self.hub.last_move.elapsed().as_secs() >= 3
                    && self.preview.ended()
                {
                    self.preview_manual = false;
                    self.feature += 1;
                    self.hub.since = std::time::Instant::now();
                    dirty = true;
                }
            }
        } else {
            self.hub.since = std::time::Instant::now();
        }
        if let Some(start) = self.hover_started {
            if self.scrolling()
                || !self.prefs[3]
                || style::reduced()
                || start.elapsed().as_millis() >= 85
            {
                self.hover_started = None;
            }
            dirty = true;
        }
        let smooth = self.prefs[3] && !style::reduced();
        let now = std::time::Instant::now();
        if self.settings
            && !self.activity.open
            && self.web_home.is_none()
            && self.hub.editing.is_empty()
        {
            let st = &mut self.settings_state;
            st.target = st.target.clamp(0, st.limit);
            if st.target != st.scroll {
                let dt = st
                    .clock
                    .replace(now)
                    .map_or(0.01, |t| now.duration_since(t).as_secs_f64());
                let next = st.motion.step(st.scroll, st.target, dt, smooth);
                dirty |= next != st.scroll;
                st.scroll = next;
            }
        } else if !self.busy && self.detail.is_none() && !self.settings && !self.activity.open {
            self.target = self.target.clamp(0, self.limit);
            if self.target != self.scroll {
                let dt = self
                    .scroll_clock
                    .replace(now)
                    .map_or(0.01, |t| now.duration_since(t).as_secs_f64());
                let next = self
                    .scroll_motion
                    .step(self.scroll, self.target, dt, smooth);
                dirty |= next != self.scroll;
                self.scroll = next;
            }
        }
        dirty
    }
    pub(crate) unsafe fn icon_button(&mut self, d: &Brush, r: Box4, code: u32, act: Act) {
        let hot = inside(r, self.mouse);
        style::optical(d, r, r[3], hot);
        d.glyph(r, code, 17, if hot { accent() } else { FG });
        self.hits.push((r, act));
    }
    unsafe fn show_title_backdrop(
        &mut self,
        d: &Brush,
        r: Box4,
        below: i32,
        art: String,
        hue: u32,
        text_end: i32,
    ) {
        let image = self.art.get(&art).and_then(Option::as_ref);
        if let Some(image) = image {
            // A cached frame still uses this artwork, so trim_art must keep it.
            image.touch();
        }
        let loaded = image.is_some();
        // Fades change every frame, and resizing draws a low-quality stretch.
        // The graphics device composes the layers each frame.
        if self.art_fades.contains_key(&art) || RESIZING.get() || d.0.is_null() {
            self.draw_title_backdrop(d, r, below, art, hue, text_end);
            return;
        }
        let [x, y, a, b] = r;
        let top = if style::opaque() { y } else { 0 };
        let height = y + b + below;
        let key = (
            art.clone(),
            loaded,
            hue,
            style::palette().1,
            [x, y, a, b, below, top, text_end],
        );
        let cache = match self.title_backdrop.take() {
            Some(cache) if cache.key == key => {
                // Drawing requests missing artwork; a cached frame must too.
                self.request_art(art, [x - 16, top, a + 32, y + b - top], false);
                cache
            }
            old => {
                let mut surface = old.map_or_else(|| window::Surface::new(d.0), |c| c.surface);
                if !surface.reserve(d.0, x + a, height) {
                    self.draw_title_backdrop(d, r, below, art, hue, text_end);
                    return;
                }
                self.draw_title_backdrop(&Brush(surface.dc), r, below, art, hue, text_end);
                TitleBackdrop { surface, key }
            }
        };
        scale::blit(
            d.0,
            x,
            top,
            a,
            height - top,
            cache.surface.dc,
            x,
            top,
            SRCCOPY,
        );
        self.title_backdrop = Some(cache);
    }
    unsafe fn draw_title_backdrop(
        &mut self,
        d: &Brush,
        [x, y, a, b]: Box4,
        below: i32,
        key: String,
        hue: u32,
        text_end: i32,
    ) {
        let base_colour = style::palette().1;
        // Extend only the art behind navigation, keeping text below the controls.
        let top_edge = if style::opaque() { y } else { 0 };
        let art_h = b + y - top_edge;
        let color = quiet(style::mix(base_colour, hue, 34), base_colour);
        let shore = quiet(style::mix(base_colour, hue, 32), base_colour);
        d.panel([x, top_edge, a, art_h], base_colour, 0);
        let rect = [x - 16, top_edge, a + 32, art_h];
        let glare = match self.art.get(&key) {
            Some(Some(art)) => art.glare(),
            _ => {
                self.sky.show(d.0, rect);
                self.sky.glare()
            }
        };
        self.image(d, rect, key);
        let saved = d.clip([x, top_edge, a, art_h]);
        d.wash(
            [x, top_edge, a * 86 / 100, art_h],
            0xff000000 | color,
            color,
            false,
        );
        d.wash(
            [x, top_edge, a * 70 / 100, art_h],
            0xf8000000 | color,
            color,
            false,
        );
        // Bright artwork shows through at the end of the text column: hold it
        // down there, then let it clear. Dark artwork needs nothing extra.
        let extra = veil(glare, 92, 24, color) << 24 | color;
        if extra >> 24 > 0 {
            let edge = text_end - x;
            d.wash([x, top_edge, edge, art_h], extra, extra, false);
            d.wash([x + edge, top_edge, a / 5, art_h], extra, color, false);
        }
        d.wash(
            [x, y + b / 2, a, b - b / 2],
            shore,
            0xff000000 | shore,
            true,
        );
        if top_edge < y {
            let tint = style::mix(base_colour, hue, 7);
            d.wash([x, 0, a, 192], 0xeb000000 | tint, tint, true);
            d.wash([x, 0, a, 104], 0x73000000 | tint, tint, true);
        }
        d.unclip(saved);
        d.wash(
            [x, y + b, a, below],
            0xff000000 | shore,
            0xff000000 | base_colour,
            true,
        );
    }
    unsafe fn hero(&mut self, d: &Brush, [x, y, a, b]: Box4, v: &Value, below: i32) {
        let series = txt(v, "Type") == "Series";
        let ep = txt(v, "Type") == "Episode";
        let big = a > 1700 && b > 490;
        let inset = margin(a);
        let ph = if a >= 1080 && !ep {
            (b * 67 / 100).min(a / 5).min(470)
        } else {
            0
        };
        let pw = ph * 2 / 3;
        let left = x + inset + if ph > 0 { pw + inset } else { 0 };
        let width = (a * if ep { 58 } else { 49 } / 100)
            .clamp(380, 1020)
            .min(a - left - inset);
        let base_colour = style::palette().1;
        let key = if v["BackdropImageTags"][0].is_string() {
            hub::image_path(
                v,
                "Backdrop/0",
                &format!(
                    "maxWidth={}&quality=90",
                    if scale::px(a) > 1920 { 3840 } else { 1920 }
                ),
            )
        } else if ep && v["SeriesId"].is_string() && v["ImageTags"]["Primary"].is_null() {
            hub::tagged_image(
                txt(v, "SeriesId"),
                "Backdrop/0",
                "maxWidth=1920&quality=90",
                v["ParentBackdropImageTags"][0].as_str(),
            )
        } else {
            hub::image_path(v, "Primary", "maxWidth=1280&quality=90")
        };
        let mut hue = base_colour;
        if self.hub.enabled("ambient") && !style::opaque() {
            let poster = hub::image_path(v, "Primary", "maxWidth=400&quality=88");
            let online = if self.hub.enabled("online_posters") {
                hub::online_key(&poster)
            } else {
                poster.clone()
            };
            for source in [&online, &poster, &key] {
                if let Some(Some(image)) = self.art.get(source) {
                    hue = *self
                        .hub
                        .fx
                        .glows
                        .entry(source.clone())
                        .or_insert_with(|| image.hue(d.0));
                    break;
                }
            }
        }
        if hue != base_colour && self.hub.enabled("dynamic_accent") {
            ART_ACCENT.set(Some(style::mix(hue, FG, 52)));
        }
        self.show_title_backdrop(d, [x, y, a, b], below, key, hue, left + width);
        if ph > 0 {
            let px = x + inset;
            let lift = self
                .hub
                .fx
                .transition
                .filter(|_| !style::reduced())
                .map_or(0, |stamp| {
                    (16. * (1. - stamp.elapsed().as_secs_f32() / 0.21)
                        .clamp(0., 1.)
                        .powi(3)) as i32
                });
            let py = y + (b - ph) / 2 + lift;
            if hue != base_colour {
                for n in (1..=12).rev() {
                    let spread = n * (inset / 14).clamp(2, 5);
                    d.soft_panel(
                        [px - spread, py - spread, pw + 2 * spread, ph + 2 * spread],
                        0x09000000 | hue,
                        24 + 2 * spread,
                    );
                }
            }
            let mut poster = [px, py, pw, ph];
            if let (Some(src), Some(t)) = (
                self.hub.origin,
                self.hub.fx.transition.filter(|_| !style::reduced()),
            ) {
                let f = (1. - t.elapsed().as_secs_f32() / 0.21)
                    .clamp(0., 1.)
                    .powi(3);
                for i in 0..4 {
                    poster[i] += ((src[i] - poster[i]) as f32 * f).round() as i32;
                }
            }
            self.poster(d, poster, v, false, false);
        }
        let fs = if big {
            76
        } else if a > 1050 {
            47
        } else {
            34
        };
        let body = if big {
            24
        } else if a > 1150 {
            19
        } else {
            17
        };
        let maxh = if big { 590 } else { 450 };
        let top = y + (b - maxh).max(0) / 2 + if b < 350 { 18 } else { 26 };
        let caption = if txt(v, "Type") == "Person" {
            "BIOGRAPHY"
        } else if ep {
            txt(v, "SeriesName")
        } else if series {
            "SERIES"
        } else {
            "MOVIE"
        };
        d.label(
            [left, top, width, 26],
            caption,
            if big { 18 } else { 14 },
            accent(),
            true,
            false,
        );
        let heading = if ep {
            txt(v, "Name").to_owned()
        } else {
            title(v)
        };
        let fs = if d.label_width(&heading, fs, true) > width {
            (fs * 4 / 5).max(27)
        } else {
            fs
        };
        let th = if b > 420 && d.label_width(&heading, fs, true) > width {
            fs * 2 + 12
        } else {
            fs + 18
        };
        let logo = hub::image_path(v, "Logo", "maxWidth=780&format=Png");
        let has = !ep && v["ImageTags"]["Logo"].is_string();
        let th = if has && b > 460 {
            th.max(if big { 118 } else { 86 })
        } else {
            th
        };
        if !has || !matches!(self.art.get(&logo), Some(Some(_))) {
            d.label([left, top + 30, width, th], &heading, fs, FG, true, false);
        }
        if has {
            self.image(d, [left, top + 30, width * 85 / 100, th], logo);
        }
        let meta = top + th + 38;
        let btn = if big { 64 } else { 46 };
        let by = (y + b - 23 - btn).min(y + (b + maxh) / 2 - btn - 19);
        let episode = if series {
            self.hub.data["episodes"]
                .as_array()
                .and_then(|rows| {
                    let regular =
                        |v: &&Value| v["ParentIndexNumber"] != 0 && v["IsMissing"] != true;
                    rows.iter()
                        .filter(regular)
                        .find(|v| pos(v) > 0)
                        .or_else(|| {
                            rows.iter()
                                .filter(regular)
                                .find(|v| v["UserData"]["Played"] != true)
                        })
                        .or_else(|| rows.iter().find(regular))
                })
                .cloned()
        } else {
            None
        };
        let mut tags = badges(v);
        if ep {
            tags.insert(
                0,
                (
                    format!(
                        "S{:02} E{:02}",
                        num(v, "ParentIndexNumber"),
                        num(v, "IndexNumber")
                    ),
                    FG,
                ),
            );
        }
        if let Some(e) = &episode {
            let streams = json!({"MediaStreams":e["MediaStreams"]});
            for tag in badges(&streams) {
                if !tags.contains(&tag) {
                    tags.push(tag)
                }
            }
        }
        let mut cursor = left;
        let line = if big { 36 } else { 29 };
        let size = if big { 19 } else { 15 };
        for (tag, col) in &tags {
            let len = (d.label_width(tag, size, true) + 24).max(54);
            if cursor + len > left + width {
                break;
            }
            let r = [cursor, meta, len, line];
            style::matte(d, r, line, false);
            d.label(r, tag, size, *col, true, true);
            cursor += len + 9;
        }
        let y2 = meta + if cursor > left { line + 6 } else { 0 };
        d.label(
            [left, y2, width, body + 10],
            &specifics(v),
            body - 1,
            0xd4deeb,
            true,
            false,
        );
        let mut start = y2 + body + 20;
        let runtime = num(v, "RunTimeTicks");
        let played = pos(v);
        if !series && played > 0 && played < runtime && by - start > body + 52 {
            let track = (width - 154).min(380);
            let fill = ((played as f64 / runtime as f64) * track as f64).round() as i32;
            d.soft_panel([left, start + 10, track, 5], 0x55ffffff, 5);
            d.soft_panel(
                [left, start + 10, fill.clamp(5, track), 5],
                0xff000000 | accent(),
                5,
            );
            let minutes = (runtime - played - 1) / 600_000_000 + 1;
            d.label(
                [left + track + 12, start, 142, 25],
                &format!("{minutes} min left"),
                15,
                FG,
                true,
                false,
            );
            start += 34;
        }
        if by - start > body + 8 {
            d.paragraph(
                [left, start, width, by - start - 9],
                txt(v, "Overview"),
                body,
                0xd4dbe7,
            )
        }
        if txt(v, "Type") == "Person" {
            self.button(d, [left, by, 144, btn], "Biography", Act::Bio, true);
            return;
        }
        let p = pos(v);

        let caption = if let Some(ref e) = episode {
            format!(
                "{} S{:02} E{:02}",
                if pos(e) > 0 { "Resume" } else { "Play" },
                num(e, "ParentIndexNumber"),
                num(e, "IndexNumber")
            )
        } else if series {
            "Episodes".to_string()
        } else if p > 0 {
            format!("Resume  {}:{:02}", p / 600000000, p / 10000000 % 60)
        } else {
            "Play".into()
        };
        let bw = if episode.is_some() {
            if big {
                268
            } else {
                208
            }
        } else if p > 0 && !series {
            194
        } else if big {
            172
        } else {
            142
        };
        let r = [left, by, bw, btn];
        let hot = inside(r, self.mouse);
        d.soft_panel(
            r,
            0xff000000
                | if hot {
                    style::mix(accent(), FG, 24)
                } else {
                    accent()
                },
            btn,
        );
        let font = if big { 20 } else { 17 };
        let label_width = (d.label_width(&caption, font, true) + 4).min(bw - 44);
        let start = left + (bw - label_width - 32) / 2;
        d.glyph(
            [start, by, 24, btn],
            if series && episode.is_none() {
                0xe8fd
            } else {
                0xe768
            },
            19,
            BG,
        );
        d.label(
            [start + 32, by, label_width, btn],
            &caption,
            if big { 20 } else { 17 },
            BG,
            true,
            true,
        );
        self.hits.push((
            r,
            if let Some(e) = episode {
                Act::Now(e)
            } else if !series {
                Act::Play(p)
            } else if series {
                Act::Open(v.clone())
            } else {
                Act::Now(v.clone())
            },
        ));
        if !series && p > 0 {
            self.button(
                d,
                [left + bw + 15, by, 141, btn],
                "Start over",
                Act::Play(0),
                false,
            )
        }
        if a >= 1000 && !ep {
            let saved = self.api.as_ref().is_some_and(|api| {
                self.hub.config["watchlist"][hub::key(api)]
                    .as_array()
                    .is_some_and(|arr| arr.iter().any(|item| item["Id"] == v["Id"]))
            });
            let fav = v["UserData"]["IsFavorite"] == true;
            let anchor = left + bw + if !series && p > 0 { 170 } else { 14 };
            for (i, (label, active, act)) in [
                (
                    if saved { "On watchlist" } else { "+ Watchlist" },
                    saved,
                    Act::SaveTitle,
                ),
                (
                    if fav { "Favourited" } else { "Favourite" },
                    fav,
                    Act::Favourite,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let w = if big { 172 } else { 140 };
                let r = [anchor + i as i32 * (w + 10), by, w, btn];
                style::optical(d, r, btn, inside(r, self.mouse) || active);
                d.label(
                    r,
                    label,
                    font,
                    if active { accent() } else { FG },
                    true,
                    true,
                );
                self.hits.push((r, act));
            }
        }
        if ep && !txt(v, "SeriesId").is_empty() {
            self.button(
                d,
                [left + bw + if p > 0 { 170 } else { 15 }, by, 145, btn],
                "View season",
                Act::ViewSeason,
                false,
            );
        }
    }
}
/// Darken a page colour mixed from artwork until secondary text on it reaches
/// 4.5:1. Colours that are dark enough stay exactly as they are.
fn quiet(mut c: u32, base: u32) -> u32 {
    while luminance(c) > 0.05 {
        c = style::mix(c, base, 10);
    }
    c
}
#[test]
fn title_page_text_stays_readable_on_any_artwork() {
    let contrast = |a: u32, b: u32| (luminance(a) + 0.05) / (luminance(b) + 0.05);
    for (_, base, ..) in style::LOOKS {
        for hue in [0xffffff, 0xeef1f8, 0xfad7a1, 0xffff00, 0x00ff00, 0x203040] {
            let page = quiet(style::mix(base, hue, 34), base);
            assert!(contrast(DIM, page) >= 4.5, "{hue:06x} on {base:06x}");
        }
        assert_eq!(
            quiet(style::mix(base, 0x203040, 34), base),
            style::mix(base, 0x203040, 34)
        );
        for track in [TRACK, style::mix(style::LOOKS[1].2, FG, 40)] {
            assert!(contrast(track, base) >= 3., "{track:06x} on {base:06x}");
        }
    }
}
fn metadata(v: &Value, long: bool) -> String {
    let mut bits = Vec::new();
    if num(v, "ProductionYear") > 0 {
        bits.push(num(v, "ProductionYear").to_string())
    }
    let min = num(v, "RunTimeTicks") / 600000000;
    if txt(v, "Type") == "Series" {
        bits.push("Series".into())
    } else if min > 0 {
        bits.push(if min >= 60 {
            format!("{}h {}m", min / 60, min % 60)
        } else {
            format!("{min} min")
        })
    }
    if long {
        if !txt(v, "OfficialRating").is_empty() {
            bits.push(txt(v, "OfficialRating").into())
        }
        if let Some(g) = v["Genres"][0].as_str() {
            bits.push(g.into())
        }
    }
    bits.join("   •   ")
}

fn library_metadata(v: &Value, library: Option<&str>) -> String {
    if library == Some("Series") && txt(v, "Type") == "Series" {
        let year = num(v, "ProductionYear");
        return if year > 0 {
            year.to_string()
        } else {
            String::new()
        };
    }
    metadata(v, false)
}

#[test]
fn series_library_caption_omits_redundant_type() {
    let show = json!({"Type":"Series","ProductionYear":2024});
    assert_eq!(library_metadata(&show, Some("Series")), "2024");
    assert!(library_metadata(&show, None).contains("Series"));
    assert_eq!(
        library_metadata(&json!({"Type":"Series"}), Some("Series")),
        ""
    );
    let movie = json!({"Type":"Movie","ProductionYear":2024,"RunTimeTicks":54000000000i64});
    assert_eq!(
        library_metadata(&movie, Some("Movies")),
        metadata(&movie, false)
    );
}

fn card_lift(seconds: f32) -> i32 {
    let t = (seconds / 0.085).clamp(0., 1.);
    (4. - 3. * (1. - t).powi(2)).round() as i32
}
#[test]
fn hover_is_immediate_and_time_based() {
    assert_eq!(card_lift(0.), 1);
    assert_eq!(card_lift(0.042), 3);
    assert_eq!(card_lift(0.085), 4);
    assert_eq!(card_lift(0.25), 4);
}
fn margin(w: i32) -> i32 {
    (w / 40).clamp(20, 86)
}
fn spotlight_height(height: i32, resume_visible: bool) -> i32 {
    let percent = if resume_visible {
        52
    } else if height <= 930 {
        59
    } else {
        62
    };
    (height * percent / 100).clamp(355, 1060)
}

#[test]
fn spotlight_reserves_resume_space() {
    assert_eq!(spotlight_height(555, true), 355);
    for h in [800, 930, 1080, 1440] {
        assert!(spotlight_height(h, true) < spotlight_height(h, false));
        assert!(spotlight_height(h, true) + 70 + h * 32 / 100 <= h);
    }
}

fn search_rect(w: i32, pad: i32) -> (i32, i32) {
    let span = if w < 1050 {
        130
    } else if w >= 1800 {
        280
    } else if w >= 1300 {
        248
    } else {
        213
    };
    (w - pad.max(130) - span - 122, span)
}

fn badges(v: &Value) -> Vec<(String, u32)> {
    let mut out = vec![];
    if let Some(rating) = v["CommunityRating"].as_f64().filter(|n| *n > 0.) {
        out.push((format!("★ {rating:.1}"), 0xffd677));
    }
    if let Some(score) = v["CriticRating"].as_f64().filter(|n| *n > 0.) {
        out.push((format!("{score:.0}% critics"), 0xf7b49c));
    }
    let rating = txt(v, "OfficialRating");
    if !rating.is_empty() {
        out.push((rating.into(), FG))
    }
    if let Some(video) = v["MediaStreams"]
        .as_array()
        .and_then(|streams| streams.iter().find(|s| txt(s, "Type") == "Video"))
    {
        let width = num(video, "Width");
        let height = num(video, "Height");
        let resolution = if width >= 3800 || height >= 2160 {
            "4K"
        } else if width >= 1900 || height >= 1080 {
            "1080p"
        } else if width >= 1280 || height >= 720 {
            "720p"
        } else {
            ""
        };
        if !resolution.is_empty() {
            out.push((resolution.into(), accent()))
        }
        let range = txt(video, "VideoRangeType");
        if range.starts_with("DOVI") || range.starts_with("DolbyVision") {
            out.push(("Dolby Vision".into(), accent()))
        } else if range.starts_with("HDR10Plus") {
            out.push(("HDR10+".into(), accent()))
        } else if range.starts_with("HDR") || txt(video, "VideoRange") == "HDR" {
            out.push(("HDR".into(), accent()))
        }
    }
    if v["MediaStreams"].as_array().is_some_and(|a| {
        a.iter().any(|s| {
            txt(s, "Type") == "Audio"
                && ["DisplayTitle", "Profile", "Title"]
                    .iter()
                    .any(|k| txt(s, k).to_lowercase().contains("atmos"))
        })
    }) {
        out.push(("Dolby Atmos".into(), accent()));
    }
    if let Some(n) = v["MediaStreams"]
        .as_array()
        .and_then(|a| {
            a.iter()
                .filter(|s| txt(s, "Type") == "Audio")
                .map(|s| num(s, "Channels"))
                .max()
        })
        .filter(|n| *n >= 6)
    {
        out.push((if n >= 8 { "7.1" } else { "5.1" }.into(), accent()));
    }
    out
}
fn specifics(v: &Value) -> String {
    let mut bits = vec![];
    if num(v, "ProductionYear") > 0 {
        bits.push(num(v, "ProductionYear").to_string())
    }
    if txt(v, "Type") == "Series" {
        let seasons = num(v, "ChildCount");
        bits.push(match seasons {
            0 => "Series".into(),
            1 => "1 season".into(),
            n => format!("{n} seasons"),
        })
    } else if num(v, "RunTimeTicks") > 0 {
        let mins = num(v, "RunTimeTicks") / 600000000;
        bits.push(if mins >= 60 {
            format!("{}h {}m", mins / 60, mins % 60)
        } else {
            format!("{mins} min")
        })
    }
    if let Some(genres) = v["Genres"].as_array() {
        bits.extend(
            genres
                .iter()
                .filter_map(Value::as_str)
                .take(2)
                .map(str::to_owned),
        )
    }
    if let Some(studio) = v["Studios"][0]["Name"].as_str() {
        bits.push(studio.to_owned());
    }
    bits.join("   •   ")
}
#[test]
fn title_fields() {
    let v = json!({"Type":"Series","ChildCount":3,"OfficialRating":"GB-12","ProductionYear":2026,"Genres":["Drama","Fantasy"],"CommunityRating":8.3,"CriticRating":90,"MediaStreams":[{"Type":"Video","Width":3840,"VideoRange":"HDR"}]});
    assert!(specifics(&v).contains("3 seasons"));
    assert!(specifics(&v).contains("Fantasy"));
    let b = badges(&v);
    assert_eq!(b.len(), 5);
    assert!(b.iter().any(|t| t.0 == "4K"));
    assert!(badges(&json!({})).is_empty());
}
pub unsafe fn cinema_fade(d: &Brush, [x, y, a, b]: Box4, top: i32, tint: u32) {
    d.wash([x, y, a * 75 / 100, b], 0xea000000 | tint, tint, false);
    d.wash([x, y, a * 44 / 100, b], 0xc0090c12, 0x90090c12, false);
    d.wash(
        [x + a * 44 / 100, y, a * 22 / 100, b],
        0x90090c12,
        0x00090c12,
        false,
    );
    d.wash([x, y, a, top], 0xdc090c12, 0x00090c12, true);
    let fade = b * 50 / 100;
    let bg = style::palette().1;
    let alpha = [0u32, 26, 112, 213, 255];
    for i in 0..4 {
        let top = y + b - fade + fade * i as i32 / 4;
        let bottom = y + b - fade + fade * (i as i32 + 1) / 4;
        d.wash(
            [x, top, a, (bottom - top).max(1)],
            alpha[i] << 24 | bg,
            alpha[i + 1] << 24 | bg,
            true,
        );
    }
}

impl Ui {
    unsafe fn quick_draw(&mut self, d: &Brush, w: i32, h: i32) {
        if self.welcome && self.busy {
            return;
        }
        let pw = w.min(650) - 16;
        let x = (w - pw) / 2;
        let y = 80;
        d.wash([0, 0, w, h], 0xa1080c12, 0xc0080c12, true);
        self.hits.clear();
        self.hits.push(([0, 77, w, h - 77], Act::Back));
        self.hits.push(([0, 0, w, 76], Act::Back));
        if self.welcome {
            style::frosted(d, [x, y, pw, 300], 40);
            d.logo(x + 24, y + 24);
            d.label(
                [x + 24, y + 78, pw - 48, 44],
                "Make Fynvi yours",
                32,
                FG,
                true,
                false,
            );
            d.label([x+24,y+130,pw-48,58],"Choose your look, playback and subtitle preferences. Subtitles are enabled by default.",17,DIM,false,false);
            self.button(
                d,
                [x + 24, y + 216, (pw - 60) / 2, 46],
                "Browse library",
                Act::Welcome(false),
                true,
            );
            self.button(
                d,
                [x + 36 + (pw - 60) / 2, y + 216, (pw - 60) / 2, 46],
                "Personalise",
                Act::Welcome(true),
                false,
            );
            return;
        }
        style::frosted(d, [x, y, pw, 345], 40);
        d.label(
            [x + 24, y + 8, pw - 80, 44],
            "Search & commands",
            24,
            FG,
            true,
            false,
        );
        style::optical(d, [x + 16, y + 58, pw - 32, 44], 20, false);
        let typed = read(self.edits[3]);
        let found = commands(&typed);
        let runs = palette_runs(&typed);
        self.button(
            d,
            [x + 16, y + 111, pw - 32, 38],
            &if typed.trim().is_empty() {
                "Search library".to_owned()
            } else {
                format!("Search library for “{}”", typed.trim())
            },
            Act::Search,
            !runs,
        );
        if found.is_empty() {
            let r = [x + 16, y + 162, pw - 32, 44];
            d.label(r, "No command has this name.", 16, DIM, false, true);
        }
        for (i, (label, act)) in found.into_iter().take(6).enumerate() {
            let cw = (pw - 48) / 2;
            self.button(
                d,
                [
                    x + 16 + (i % 2) as i32 * (cw + 16),
                    y + 162 + (i / 2) as i32 * 54,
                    cw,
                    44,
                ],
                label,
                act,
                runs && i == 0,
            );
        }
        self.icon_button(d, [x + pw - 54, y + 10, 38, 38], 0xe711, Act::Back);
    }
    /// What Enter does in the palette's text field.
    pub unsafe fn palette_enter(&self) -> Act {
        let typed = read(self.edits[3]);
        match commands(&typed).into_iter().next() {
            Some((_, act)) if palette_runs(&typed) => act,
            _ => Act::Search,
        }
    }
}
/// Commands with a word that starts with the typed text, best match first.
fn commands(typed: &str) -> Vec<(&'static str, Act)> {
    let typed = typed.trim().to_lowercase();
    let mut all = vec![
        ("Home", Act::Go(Page::Home)),
        ("Movies", browse("Movies", "Movie")),
        ("Series", browse("Series", "Series")),
        ("Settings", Act::Settings),
        ("Server activity", Act::ServerActivity),
        ("Refresh library", Act::Reload),
        ("Favourites", favourites()),
        ("Watchlist", Act::Option(2, String::new())),
        ("Surprise me", Act::Pick("surprise")),
        ("Cinema Mode", Act::Pick("cinema")),
        ("Profiles", Act::Pick("profiles")),
        ("Jellyfin Web", Act::WebHome),
    ];
    let starts = |s: &str| s.to_lowercase().starts_with(&typed);
    all.retain(|(name, _)| starts(name) || name.split(' ').any(starts));
    all.sort_by_key(|(name, _)| !starts(name));
    all
}
/// Enter runs a command once three letters of its name are typed. Anything
/// else is a search of the library.
fn palette_runs(typed: &str) -> bool {
    let typed = typed.trim().to_lowercase();
    typed.chars().count() >= 3
        && commands(&typed)
            .first()
            .is_some_and(|(name, _)| name.to_lowercase().starts_with(&typed))
}
#[test]
fn palette_finds_commands_by_name() {
    assert_eq!(commands("").len(), 12);
    assert_eq!(commands("set")[0].0, "Settings");
    assert_eq!(commands("activ")[0].0, "Server activity");
    assert!(palette_runs("Home") && palette_runs("refresh lib"));
    assert!(!palette_runs("se") && !palette_runs("home alone") && !palette_runs(""));
}
fn favourites() -> Act {
    Act::Go(Page::Browse(
        "Favourites".into(),
        "Filters=IsFavorite&IncludeItemTypes=Movie,Series,Episode&SortBy=SortName".into(),
        0,
    ))
}
fn resume_text_layout(w: i32, h: i32, episode: bool, sofa: bool) -> (i32, i32) {
    let three = episode && h >= 150;
    let ideal = if sofa {
        (w / 19).clamp(21, 32)
    } else {
        (w / 19).clamp(16, 24)
    };
    let available = if three { (h - 85) / 3 } else { (h - 81) / 2 };
    let size = ideal.min(available).max(13);
    let y = h - 22 - if three { 3 * size + 20 } else { 2 * size + 16 };
    (size, y.max(43))
}
#[test]
fn foundation_compact_resume_layout() {
    for h in [128, 160, 198, 320] {
        for w in [260, 444, 520] {
            let (size, y) = resume_text_layout(w, h, true, false);
            assert!(y >= 43, "title overlaps time badge: {w}x{h}");
            assert!(size >= 13);
        }
    }
}
