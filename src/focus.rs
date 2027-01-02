//! Keyboard focus: what Tab and the arrow keys reach, how the page follows,
//! and the outline. A focused control is known by its rectangle in `Ui::hits`.
use super::*;

/// Top of the scrolling page; the navigation above it stays in place.
const PAGE_TOP: i32 = 77;

/// What to do once a scroll that the keyboard started has finished.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seek {
    Tab(bool),
    Move(i32, i32),
    /// A row turned to its next (1) or previous (-1) cards.
    Row(i32),
}
#[derive(Default)]
pub struct Focus {
    seek: Option<Seek>,
    /// Where the page was in the last frame, and whether focus scrolls with it.
    at: i32,
    in_page: bool,
    reveal: bool,
    /// Another frame is needed to show the new focus.
    pub dirty: bool,
    /// The control a menu opened from, while its action runs.
    pub anchor: Option<Box4>,
    /// The card a title page was opened from with the keyboard.
    pub origin: Option<Box4>,
    /// Icon under the pointer, when it got there, and whether its name shows.
    tip: Option<(Box4, std::time::Instant, bool)>,
}
fn centre([x, y, w, h]: Box4) -> (i32, i32) {
    (x + w / 2, y + h / 2)
}
fn within(a: Box4, b: Box4) -> bool {
    a != b
        && a[0] >= b[0]
        && a[1] >= b[1]
        && a[0] + a[2] <= b[0] + b[2]
        && a[1] + a[3] <= b[1] + b[3]
}
/// The nearest rectangle in one direction. Sideways stays on the same row.
pub fn nearest(from: Box4, all: &[Box4], dx: i32, dy: i32) -> Option<Box4> {
    let gap = |a: i32, al: i32, b: i32, bl: i32| (b - a - al).max(a - b - bl).max(0);
    let (fx, fy) = centre(from);
    all.iter()
        .copied()
        .filter(|r| *r != from)
        .filter_map(|r| {
            let (x, y) = centre(r);
            let (along, aside, drift) = if dx != 0 {
                let edge = if dx > 0 {
                    r[0] - from[0] - from[2]
                } else {
                    from[0] - r[0] - r[2]
                };
                if edge < -8 || gap(from[1], from[3], r[1], r[3]) > 0 {
                    return None;
                }
                (edge, 0, (y - fy).abs())
            } else {
                let edge = if dy > 0 {
                    r[1] - from[1] - from[3]
                } else {
                    from[1] - r[1] - r[3]
                };
                if edge < -8 {
                    return None;
                }
                (edge, gap(from[0], from[2], r[0], r[2]), (x - fx).abs())
            };
            Some((along.max(0) + 2 * aside + drift / 8, r))
        })
        .min()
        .map(|(_, r)| r)
}
#[test]
fn arrows_follow_rows_and_columns() {
    let cards: Vec<Box4> = (0..8)
        .map(|i| [20 + i % 4 * 120, 100 + i / 4 * 220, 100, 200])
        .collect();
    assert_eq!(nearest(cards[1], &cards, 1, 0), Some(cards[2]));
    assert_eq!(nearest(cards[1], &cards, 0, 1), Some(cards[5]));
    assert_eq!(nearest(cards[6], &cards, 0, -1), Some(cards[2]));
    // The end of a row does not jump to another row.
    assert_eq!(nearest(cards[3], &cards, 1, 0), None);
    // Navigation is a long way up, and one control there is closest.
    let nav = [[30, 20, 40, 30], [200, 20, 40, 30]];
    assert_eq!(nearest(cards[0], &nav, 0, -1), Some(nav[0]));
}

impl Ui {
    /// Controls that Tab visits: navigation from left to right, then the page
    /// in the order it is drawn, which keeps a card's own buttons beside it.
    pub fn focus_order(&self, width: i32, height: i32) -> Vec<Box4> {
        let mut rects: Vec<_> = self
            .hits
            .iter()
            .enumerate()
            .filter_map(|(i, (r, a))| {
                let (x, y) = centre(*r);
                let allowed = !self.busy
                    || matches!(
                        a,
                        Act::CancelLoad
                            | Act::Back
                            | Act::Go(_)
                            | Act::Search
                            | Act::Reload
                            | Act::Logout
                    );
                // A click beside a sheet closes it; Escape does that here. The
                // logo repeats Home, and the arrows repeat the pictures.
                let repeat = matches!(a, Act::Back) && r[2] >= width
                    || matches!(a, Act::Go(Page::Home))
                        && self.hits[i + 1..]
                            .iter()
                            .any(|(o, b)| o[1] < PAGE_TOP && matches!(b, Act::Go(Page::Home)))
                    || matches!(a, Act::Spotlight(_)) && r[2] == r[3];
                (allowed
                    && !repeat
                    && r[2] > 0
                    && r[3] > 0
                    && x >= 0
                    && x < width
                    && y >= 0
                    && y < height)
                    .then_some(*r)
            })
            .collect();
        rects.sort_by_key(|r| if r[1] < PAGE_TOP { (0, r[0]) } else { (1, 0) });
        rects.dedup();
        rects
    }
    /// Scroll position of the page that the focused control moves with.
    fn focus_scroll(&self, r: Box4) -> Option<(i32, i32)> {
        if self.settings {
            let [x, y, ..] = self.settings_state.view?;
            (r[0] >= x && r[1] >= y)
                .then_some((self.settings_state.scroll, self.settings_state.limit))
        } else {
            (self.api.is_some()
                && self.detail.is_none()
                && !self.activity.open
                && !self.quick
                && !self.welcome
                && (r[1] < 0 || r[1] + r[3] > PAGE_TOP))
                .then_some((self.scroll, self.limit))
        }
    }
    /// Keep focus on its control when the page has scrolled since last frame.
    pub(crate) fn focus_follow(&mut self) {
        let at = self.page_scroll();
        let moved = at - std::mem::replace(&mut self.focus.at, at);
        if let Some(r) = self.key_focus.as_mut().filter(|_| self.focus.in_page) {
            r[1] -= moved;
        }
    }
    fn page_scroll(&self) -> i32 {
        if self.settings {
            self.settings_state.scroll
        } else {
            self.scroll
        }
    }
    /// The drawn control at a focus rectangle, also when an edge clips it.
    fn focus_target(&self, r: Box4) -> Option<Box4> {
        let same =
            |o: &Box4| o[0] == r[0] && o[2] == r[2] && (o[1] == r[1] || o[1] + o[3] == r[1] + r[3]);
        self.hits
            .iter()
            .map(|(o, _)| *o)
            .find(|o| *o == r)
            .or_else(|| self.hits.iter().map(|(o, _)| *o).find(same))
    }
    /// Whether keyboard focus is on this card or on a button inside it.
    pub(crate) fn focused(&self, r: Box4) -> bool {
        self.key_focus.is_some_and(|f| {
            f == r || within(f, r) || f[0] == r[0] && f[2] == r[2] && { f[1] + f[3] == r[1] + r[3] }
        })
    }
    fn focus_on(&mut self, r: Box4) {
        self.key_focus = Some(r);
        self.focus.reveal = true;
        self.focus.dirty = true;
    }
    pub unsafe fn focus_step(&mut self, h: HWND, reverse: bool) {
        let (width, height) = client(h);
        let order = self.focus_order(width, height);
        let login = self.api.is_none() && self.hub.editing.is_empty();
        let current = GetFocus();
        let input = self
            .edits
            .iter()
            .position(|e| *e == current && IsWindowVisible(*e) != 0);
        if self.settings && !self.hub.editing.is_empty() {
            let index = self
                .key_focus
                .and_then(|r| order.iter().position(|o| *o == r));
            if index.is_some_and(|i| {
                if reverse {
                    i == 0
                } else {
                    i + 1 == order.len()
                }
            }) {
                self.key_focus = None;
                SetFocus(self.edits[0]);
                return;
            }
        }
        if login && !self.busy {
            if let Some(i) = input.filter(|i| *i < 3) {
                if (!reverse && i < 2) || (reverse && i > 0) {
                    SetFocus(self.edits[if reverse { i - 1 } else { i + 1 }]);
                    self.key_focus = None;
                    return;
                }
            }
        }
        if order.is_empty() {
            self.key_focus = None;
            return;
        }
        let index = self
            .key_focus
            .and_then(|r| order.iter().position(|other| *other == r));
        if login
            && !self.busy
            && index.is_some_and(|i| (!reverse && i + 1 == order.len()) || (reverse && i == 0))
        {
            self.key_focus = None;
            SetFocus(self.edits[if reverse { 2 } else { 0 }]);
            return;
        }
        SetFocus(h);
        self.focus_tab(&order, reverse, height, true);
    }
    /// Step through `order`, scrolling where the page continues off-screen.
    fn focus_tab(&mut self, order: &[Box4], reverse: bool, height: i32, scroll: bool) {
        let index = self
            .key_focus
            .and_then(|r| order.iter().position(|o| *o == r));
        let page: Vec<usize> = (0..order.len())
            .filter(|i| self.focus_scroll(order[*i]).is_some())
            .collect();
        let room = match (page.first(), page.last()) {
            (Some(a), Some(b)) => self
                .focus_scroll(order[*a])
                .filter(|(at, limit)| {
                    if reverse {
                        *at > 0 && index == Some(*a)
                    } else {
                        at < limit && index == Some(*b)
                    }
                })
                .is_some(),
            _ => false,
        };
        if room && scroll {
            self.focus.seek = Some(Seek::Tab(reverse));
            self.focus.dirty = true;
            self.scroll_by(if reverse { -height / 2 } else { height / 2 });
            return;
        }
        let n = order.len();
        let next = match index {
            Some(i) if reverse => (i + n - 1) % n,
            Some(i) => (i + 1) % n,
            // Continue from what is on screen after scrolling away.
            None => {
                let from = self.key_focus.map(|r| r[1]);
                let scrolled = page
                    .first()
                    .and_then(|i| self.focus_scroll(order[*i]))
                    .is_some_and(|(at, _)| at > 0);
                match (reverse, from) {
                    (true, Some(y)) => page
                        .iter()
                        .rev()
                        .copied()
                        .find(|i| order[*i][1] <= y)
                        .unwrap_or(n - 1),
                    (true, None) => n - 1,
                    (false, Some(y)) => page
                        .iter()
                        .copied()
                        .find(|i| order[*i][1] >= y)
                        .or(page.first().copied())
                        .unwrap_or(0),
                    (false, None) if scrolled => page[0],
                    (false, None) => 0,
                }
            }
        };
        self.focus_on(order[next]);
    }
    /// Arrow keys. Returns false when the key should do something else.
    pub(crate) unsafe fn focus_key(&mut self, h: HWND, key: usize) -> bool {
        let (dx, dy) = match key {
            37 => (-1, 0),
            38 => (0, -1),
            39 => (1, 0),
            40 => (0, 1),
            _ => return false,
        };
        let (width, height) = client(h);
        self.focus_move(dx, dy, width, height, true)
    }
    fn focus_move(&mut self, dx: i32, dy: i32, width: i32, height: i32, scroll: bool) -> bool {
        let order = self.focus_order(width, height);
        let cards: Vec<Box4> = self
            .hits
            .iter()
            .filter(|(_, a)| matches!(a, Act::Open(_) | Act::Info(_)))
            .map(|(r, _)| *r)
            .collect();
        // A card is one stop: Enter opens it and the Menu key lists its actions.
        let stops: Vec<Box4> = order
            .iter()
            .copied()
            .filter(|r| !cards.iter().any(|c| within(*r, *c)))
            .collect();
        let Some(from) = self.key_focus else {
            if dy > 0 {
                let first = stops
                    .iter()
                    .find(|r| r[1] >= PAGE_TOP)
                    .or(stops.first())
                    .copied();
                if let Some(r) = first {
                    self.focus_on(r);
                    return true;
                }
            }
            return false;
        };
        let from = self.focus_target(from).unwrap_or(from);
        let page = self.focus_scroll(from);
        let found = nearest(from, &stops, dx, dy).filter(|r| {
            // Going up, the rest of the page comes before the navigation.
            !(dy < 0 && r[1] < PAGE_TOP && !self.settings && page.is_some_and(|(at, _)| at > 0))
        });
        if let Some(r) = found {
            self.focus_on(r);
            return true;
        }
        if dy != 0 && scroll && page.is_some_and(|(at, end)| if dy > 0 { at < end } else { at > 0 })
        {
            self.focus.seek = Some(Seek::Move(dx, dy));
            self.focus.dirty = true;
            self.scroll_by(dy * height / 2);
            return true;
        }
        if dx != 0 {
            self.focus_turn(from, dx);
        }
        true
    }
    /// Past the end of a row, show its next or previous cards.
    fn focus_turn(&mut self, from: Box4, dx: i32) {
        let (x, _) = centre(from);
        let turn = self
            .hits
            .iter()
            .filter_map(|(r, a)| {
                let distance = match a {
                    // Home keeps the arrows in the heading, just above its row.
                    Act::Shift(name, to) => {
                        let now = self.offsets.get(name).copied().unwrap_or(0);
                        ((*to > now) == (dx > 0) && (0..90).contains(&(from[1] - r[1])))
                            .then_some(from[1] - r[1])
                    }
                    Act::More(_) => ((centre(*r).0 - x) * dx > -20
                        && centre(*r).1 > from[1]
                        && centre(*r).1 < from[1] + from[3])
                        .then_some(0),
                    _ => None,
                };
                distance.map(|d| (d, a.clone()))
            })
            .min_by_key(|(d, _)| *d);
        match turn {
            Some((_, Act::Shift(name, to))) => {
                self.offsets.insert(name, to);
            }
            Some((_, Act::More(to))) => self.hub.offset = to,
            _ => return,
        }
        self.focus.seek = Some(Seek::Row(dx));
        self.focus.dirty = true;
    }
    pub unsafe fn activate_focus(&mut self) -> bool {
        let Some(rect) = self.key_focus else {
            return false;
        };
        let Some((_, act)) = self.hits.iter().rev().find(|(r, _)| *r == rect).cloned() else {
            return false;
        };
        if let Act::Menu(v) = act {
            self.open_popup(v, (rect[0], rect[1] + rect[3]));
            self.popup_first();
            return true;
        }
        let opens = matches!(act, Act::Open(_) | Act::Info(_)) && self.detail.is_none();
        self.focus.anchor = Some(rect);
        self.action(act);
        self.focus.anchor = None;
        if opens && self.detail.is_some() {
            self.focus.origin = Some(rect);
        } else if self.key_focus.is_none() && GetFocus() == GetParent(self.edits[0]) {
            self.key_focus = Some(rect);
        }
        true
    }
    /// Menu key: the focused card's menu opens beside it.
    pub(crate) fn focus_menu(&mut self) {
        let Some(r) = self.key_focus.and_then(|r| self.focus_target(r)) else {
            self.popup_at(self.mouse);
            return;
        };
        self.popup_at(centre(r));
        self.popup_first();
    }
    /// How round the outline is, as a corner diameter like the other drawing.
    fn focus_corner(&self, r: Box4) -> i32 {
        let act = self
            .hits
            .iter()
            .rev()
            .find(|(o, _)| *o == r)
            .map(|(_, a)| a);
        let small = r[3] <= 70;
        if r[2] == r[3] && small {
            return r[3];
        }
        match act {
            Some(
                Act::Now(_)
                | Act::Play(_)
                | Act::Info(_)
                | Act::Open(_)
                | Act::Trailer
                | Act::SaveTitle
                | Act::Favourite
                | Act::Focus,
            ) if small && r[2] > 2 * r[3] => r[3],
            Some(Act::Open(_) | Act::Info(_)) => style::CARD_CORNER,
            Some(Act::Spotlight(_)) => style::CARD_CORNER,
            Some(Act::Menu(_)) => style::CARD_CORNER,
            _ => style::CONTROL_CORNER,
        }
    }
    pub unsafe fn draw_focus(&mut self, d: &Brush, width: i32, height: i32) {
        let settled = !self.scrolling() && !self.busy;
        if settled {
            if let Some(seek) = self.focus.seek.take() {
                let order = self.focus_order(width, height);
                match seek {
                    Seek::Tab(reverse) if !order.is_empty() => {
                        self.focus_tab(&order, reverse, height, false)
                    }
                    Seek::Move(dx, dy) => {
                        self.focus_move(dx, dy, width, height, false);
                    }
                    Seek::Row(dx) => {
                        let y = self.key_focus.map_or(0, |r| r[1]);
                        let row = self.hits.iter().filter_map(|(r, a)| {
                            (matches!(a, Act::Open(_) | Act::Info(_)) && (r[1] - y).abs() < 5)
                                .then_some(*r)
                        });
                        if let Some(r) = row.min_by_key(|r| r[0] * dx) {
                            self.focus_on(r);
                        }
                    }
                    Seek::Tab(_) => {}
                }
            }
        }
        if let Some(r) = self.key_focus {
            if let Some(r) = self
                .focus_target(r)
                .filter(|r| centre(*r).1 < height && centre(*r).1 >= 0)
            {
                self.key_focus = Some(r);
                self.focus.in_page = self.focus_scroll(r).is_some();
                // A menu lies over the control it belongs to.
                if self.hub.ctx.popup.is_some() {
                    return;
                }
                let c = self.focus_corner(r);
                let [x, y, a, b] = r;
                // White on a dark edge reads on any artwork; the gap keeps the
                // outline apart from white controls.
                d.ring([x - 6, y - 6, a + 12, b + 12], 0xb0000000, c + 12, 4);
                d.ring([x - 5, y - 5, a + 10, b + 10], 0xff000000 | FG, c + 10, 2);
                if settled && self.focus.reveal {
                    self.focus.reveal = self.reveal(r, height);
                }
            } else if settled && (0..height).contains(&centre(r).1) {
                self.key_focus = None;
            }
        }
        self.draw_tip(d, width, height);
    }
    /// Bring a focused control fully into view. True while there is more to do.
    fn reveal(&mut self, r: Box4, height: i32) -> bool {
        let Some((at, limit)) = self.focus_scroll(r) else {
            return false;
        };
        let (top, bottom) = match self.settings_state.view.filter(|_| self.settings) {
            Some([_, y, _, h]) => (y + 1, y + h),
            None => (PAGE_TOP + 62, height - 12),
        };
        let fits = r[3] < bottom - top;
        let step = if r[1] < top && at > 0 && fits {
            // Clipped by the edge: how much is hidden is not known yet.
            -(top - r[1]).max(if r[1] <= PAGE_TOP || self.settings {
                90
            } else {
                1
            })
        } else if r[1] + r[3] > bottom && at < limit && r[1] > top + 40 {
            r[1] + r[3] - bottom + 12
        } else if self.settings && r[1] + r[3] == bottom && at < limit && r[3] < 60 {
            90
        } else {
            return false;
        };
        self.scroll_by(step);
        self.focus.dirty = true;
        true
    }
    /// What a control does, in a few words.
    pub fn act_name(&self, act: &Act) -> String {
        let on = |on: bool| if on { "on" } else { "off" };
        match act {
            Act::Back if self.activity.open || self.quick => "Close".into(),
            Act::Back => "Back".into(),
            Act::Settings => "Settings".into(),
            Act::ActivityPopover | Act::ServerActivity => "Server activity".into(),
            Act::ActivityRefresh | Act::Reload => "Refresh".into(),
            Act::ActivityPage(n) => if *n < 0 { "Previous" } else { "Next" }.into(),
            Act::Search => "Search".into(),
            Act::Focus => "Search titles".into(),
            Act::Explore => "Explore".into(),
            Act::Menu(v) => format!("More options for {}", txt(v, "Name")),
            Act::Now(v) => format!(
                "{} {}",
                if num(&v["UserData"], "PlaybackPositionTicks") > 0 {
                    "Resume"
                } else {
                    "Play"
                },
                ui::title(v)
            ),
            Act::Open(v) if txt(v, "Type") == "Episode" => {
                format!("{} {}", txt(v, "SeriesName"), ui::title(v))
            }
            Act::Open(v) => ui::title(v),
            Act::Info(v) => format!("Details of {}", ui::title(v)),
            Act::Play(0) => "Play".into(),
            Act::Play(_) => "Resume".into(),
            Act::Spotlight(i) => {
                let n = self.reels.len().max(1) as i32;
                let name = self.reels.get(i.rem_euclid(n) as usize);
                format!("Feature {}", name.map_or("title", |r| r.0.as_str()))
            }
            Act::Shift(name, to) => {
                let forward = *to > self.offsets.get(name).copied().unwrap_or(0);
                format!("{} {name}", if forward { "More" } else { "Previous" })
            }
            Act::More(to) => if *to > self.hub.offset {
                "Next"
            } else {
                "Previous"
            }
            .into(),
            Act::Go(Page::Home) => "Home".into(),
            Act::Go(Page::Browse(n, ..) | Page::Series(_, n)) => n.clone(),
            Act::Trailer => "Preview".into(),
            Act::Tab(0) => "Episodes".into(),
            Act::Tab(1) => "Cast".into(),
            Act::Tab(_) => "Similar".into(),
            Act::Season => "Choose season".into(),
            Act::ViewSeason => "View season".into(),
            Act::SaveTitle => "Watchlist".into(),
            Act::Favourite => "Favourite".into(),
            Act::Bio => "Biography".into(),
            Act::PlayNext => "Play now".into(),
            Act::CancelNext | Act::CancelLoad => "Cancel".into(),
            Act::Pick("filters") => "Filter".into(),
            Act::Pick("clear") => "Reset filters".into(),
            Act::Pick("profiles") => "Profiles".into(),
            Act::Login => "Sign in".into(),
            Act::Logout => "Sign out".into(),
            Act::TestConnection => "Test connection".into(),
            Act::ToggleProxy => format!(
                "Windows system proxy, {}",
                on(self.hub.config["system_proxy"] == true)
            ),
            Act::WebHome => "Jellyfin Web".into(),
            Act::Dashboard => "Jellyfin dashboard".into(),
            Act::SettingsPage(c) => settings::Category::ALL
                .iter()
                .find(|t| t.0 == *c)
                .map_or("Settings", |t| t.1)
                .into(),
            Act::Look(i) => format!("{} theme", style::LOOKS[i % 5].0),
            Act::Accent(i) => format!("{} accent colour", settings::ACCENTS[i % 6].0),
            Act::Toggle(i) => format!(
                "{}, {}",
                [
                    "Preview sound",
                    "Featured titles",
                    "Large artwork",
                    "Smooth scrolling",
                    "Autoplay previews"
                ][i % 5],
                on(self.prefs[i % 5])
            ),
            Act::ConfigToggle(k) => {
                let name = match *k {
                    "online_posters" => "Prefer online posters",
                    "ambient" => "Ambient lighting",
                    "dynamic_accent" => "Artwork accents",
                    "home_resume" => "Continue watching on Home",
                    "home_episodes" => "Next up and new episodes on Home",
                    "home_recent" => "Recently added on Home",
                    "home_other" => "Recommendations and other rows on Home",
                    "subtitles" => "Show subtitles automatically",
                    "rotate" => "Rotate spotlight",
                    "next" => "Autoplay next episode",
                    "auto_intro" => "Skip intros",
                    "auto_credits" => "Skip credits",
                    "auto_cinema" => "Automatic cinema mode",
                    "series_tracks" => "Remember track languages",
                    "gpu" => "GPU presentation",
                    "controller" => "Controller input",
                    "trakt_sync" => "Scrobble playback",
                    "discord" => "Discord Rich Presence",
                    "discord_private" => "Private activity",
                    "discord_art" => "Discord artwork",
                    "windows_media" => "Windows media controls",
                    "preview_updates" => "Preview releases",
                    other => other,
                };
                format!("{name}, {}", on(self.hub.enabled(k)))
            }
            Act::Reduce => format!("Reduced motion, {}", on(style::reduced())),
            Act::Transparency => format!("Reduced transparency, {}", on(style::opaque())),
            Act::HomeOrder => format!("Row order, {}", style::home_order_name(&self.hub.config)),
            Act::SubtitleLanguage => format!(
                "Subtitle language, {}",
                style::subtitle_language(&self.hub.config).0
            ),
            Act::EditSetting(k) => match *k {
                "seerr" => "Configure Seerr",
                "seerr_key" => "Set Seerr API key",
                "trakt_id" => "Configure Trakt client ID",
                "trakt_secret" => "Configure Trakt app secret",
                _ => "Configure trusted update folder",
            }
            .into(),
            Act::EditDone(save) => if *save { "Save" } else { "Cancel" }.into(),
            Act::CheckUpdate => "Check for updates".into(),
            Act::DownloadUpdate => if self.settings_state.downloaded.is_some() {
                "Install update"
            } else {
                "Download update"
            }
            .into(),
            Act::ReleasePage => "View release".into(),
            Act::Repair => "Repair instructions".into(),
            Act::Diagnostics => "Export diagnostics".into(),
            Act::Service("connect", _) => "Connect Trakt".into(),
            Act::Service("disconnect", _) => "Disconnect Trakt".into(),
            Act::Welcome(settings) => if *settings {
                "Personalise"
            } else {
                "Browse library"
            }
            .into(),
            _ => String::new(),
        }
    }
    /// The name of an icon the pointer rests on, or that has keyboard focus.
    pub(crate) fn tip_due(&mut self) -> bool {
        match &mut self.focus.tip {
            Some((_, since, shown)) if !*shown && since.elapsed().as_millis() >= 450 => {
                *shown = true;
                true
            }
            _ => false,
        }
    }
    unsafe fn draw_tip(&mut self, d: &Brush, width: i32, height: i32) {
        let icon = |r: &Box4| r[2] <= 52 && (r[2] - r[3]).abs() <= 6;
        if self.scrolling() || self.hub.ctx.popup.is_some() {
            self.focus.tip = None;
            return;
        }
        let under = self
            .hits
            .iter()
            .rev()
            .map(|(r, _)| *r)
            .find(|r| inside(*r, self.mouse))
            .filter(icon);
        match under {
            Some(r) if self.focus.tip.is_none_or(|t| t.0 != r) => {
                self.focus.tip = Some((r, std::time::Instant::now(), false))
            }
            None => self.focus.tip = None,
            _ => {}
        }
        let target = self
            .focus
            .tip
            .filter(|t| t.2)
            .map(|t| t.0)
            .or(self.key_focus.filter(icon));
        let Some(r) = target else { return };
        let Some((_, act)) = self.hits.iter().rev().find(|(o, _)| *o == r) else {
            return;
        };
        let name = self.act_name(act);
        if name.is_empty() {
            return;
        }
        let w = (d.label_width(&name, 14, true) + 24).min(width - 16);
        let x = (r[0] + r[2] / 2 - w / 2).clamp(8, (width - w - 8).max(8));
        let y = if r[1] + r[3] + 42 < height {
            r[1] + r[3] + 10
        } else {
            r[1] - 40
        };
        style::matte(d, [x, y, w, 30], style::SMALL_CORNER, false);
        d.label([x + 10, y, w - 20, 30], &name, 14, FG, true, true);
    }
}
pub unsafe fn client(h: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    (r.right, r.bottom)
}
/// A library is walked with the keyboard alone, from check::window_render.
#[cfg(test)]
pub unsafe fn keyboard_keeps_its_place(u: &mut Ui, mem: HDC) {
    const SIZE: (i32, i32) = (1180, 774);
    let card = |u: &Ui| {
        let r = u.key_focus.expect("focus");
        u.hits
            .iter()
            .rev()
            .find(|(o, _)| *o == r)
            .map(|(_, a)| match a {
                Act::Open(v) => txt(v, "Id").parse().unwrap(),
                _ => 999,
            })
    };
    // Draw until the scroll and the focus that follows it have settled.
    let settle = |u: &mut Ui| {
        for _ in 0..200 {
            u.render(&Brush(mem), SIZE.0, SIZE.1);
            u.draw_focus(&Brush(mem), SIZE.0, SIZE.1);
            u.scroll_clock = Some(std::time::Instant::now() - std::time::Duration::from_millis(33));
            if !u.animate() && !u.scrolling() {
                return;
            }
        }
        panic!("never settled");
    };
    let old = std::mem::take(&mut u.sections);
    let items = (0..60)
        .map(|i| json!({"Id":i.to_string(),"Name":"Title","Type":"Movie"}))
        .collect();
    u.sections = vec![("Movies".into(), items)];
    u.stack
        .push((Page::Browse("Movies".into(), String::new(), 0), 0));
    u.key_focus = None;
    settle(u);
    // Down goes to the page, then to the card below; Right to its neighbour.
    while u.key_focus.is_none() || card(u) != Some(0) {
        u.focus_move(0, 1, SIZE.0, SIZE.1, true);
        settle(u);
        while card(u).is_some_and(|n| n != 0 && n < 999) {
            u.focus_move(-1, 0, SIZE.0, SIZE.1, true);
            settle(u);
        }
    }
    u.focus_move(1, 0, SIZE.0, SIZE.1, true);
    settle(u);
    assert_eq!(card(u), Some(1));
    let mut seen = vec![1];
    while seen.last() != Some(&0) && seen.len() < 40 && (u.scroll < u.limit || seen.len() < 3) {
        u.focus_move(0, 1, SIZE.0, SIZE.1, true);
        settle(u);
        let now: i32 = card(u).expect("the focused card stays on screen");
        let r = u.key_focus.unwrap();
        assert!(
            r[1] >= PAGE_TOP && r[1] + r[3] <= SIZE.1,
            "{now} is cut off: {r:?}"
        );
        seen.push(now);
    }
    let step = seen[1] - seen[0];
    assert!(
        step >= 3 && seen.windows(2).all(|p| p[1] - p[0] == step || p[1] >= 54),
        "{seen:?}"
    );
    // Tab walks every card in order, scrolling the page to reach it.
    u.scroll = 0;
    u.target = 0;
    u.key_focus = None;
    settle(u);
    let mut order = vec![];
    for _ in 0..400 {
        let stops = u.focus_order(SIZE.0, SIZE.1);
        u.focus_tab(&stops, false, SIZE.1, true);
        settle(u);
        if let Some(n) = card(u).filter(|n| *n < 999) {
            if order.last() != Some(&n) {
                order.push(n);
            }
            if n == 59 {
                break;
            }
        }
    }
    assert_eq!(order, (0..60).collect::<Vec<i32>>());
    // Opening a title and going back returns to its card.
    let at = (u.scroll, u.key_focus);
    u.activate_focus();
    assert!(u.detail.is_some());
    u.render(&Brush(mem), SIZE.0, SIZE.1);
    u.draw_focus(&Brush(mem), SIZE.0, SIZE.1);
    u.action(Act::Back);
    settle(u);
    assert_eq!((u.scroll, u.key_focus), at);
    assert_eq!(card(u), Some(59));
    // The Menu key opens beside the card, and only Escape leaves the menu.
    u.focus_menu();
    for key in [65, 40, 9] {
        u.popup_input(WM_KEYDOWN, key, (0, 0));
        assert!(u.hub.ctx.popup.is_some());
    }
    u.popup_input(WM_KEYDOWN, 27, (0, 0));
    assert!(u.hub.ctx.popup.is_none());
    assert_eq!(card(u), Some(59));
    u.key_focus = None;
    u.stack.pop();
    u.sections = old;
    u.scroll = 0;
    u.target = 0;
    u.hub.history.clear();
}
