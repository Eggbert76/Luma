use super::*;
use std::collections::VecDeque;
const RESUME: &str = "Continue watching";
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    Resume,
    Start,
    All,
    Clear,
    Played(bool),
    Fav(bool),
    Info,
    Web,
}
impl Command {
    fn label(self) -> (&'static str, u32) {
        match self {
            Self::Resume => ("Resume", 0xe768),
            Self::Start => ("Play from beginning", 0xe72c),
            Self::All => ("Play all from here", 0xe8fd),
            Self::Clear => ("Remove from Continue Watching", 0xed1a),
            Self::Played(true) => ("Mark as watched", 0xe73e),
            Self::Played(false) => ("Mark as unwatched", 0xe7b3),
            Self::Fav(true) => ("Add to favourites", 0xeb51),
            Self::Fav(false) => ("Remove from favourites", 0xeb52),
            Self::Info => ("Details", 0xe946),
            Self::Web => ("Open in Jellyfin Web", 0xe774),
        }
    }
    fn success(self) -> &'static str {
        match self {
            Self::Played(true) => "Marked as watched",
            Self::Played(false) => "Marked as unwatched",
            Self::Fav(true) => "Added to favourites",
            Self::Fav(false) => "Removed from favourites",
            _ => "Removed from Continue Watching",
        }
    }
}
pub enum Popup {
    Item(ItemMenu),
    Seasons(Seasons),
    Sheet(Sheet),
}
/// Text to read, or a question with buttons. `None` only closes the sheet.
pub struct Sheet {
    title: String,
    text: String,
    buttons: Vec<(&'static str, Option<Act>)>,
    selected: usize,
    rows: Vec<Box4>,
    panel: Box4,
    /// Text already broken into lines for this width.
    lines: (i32, Vec<String>),
    first: usize,
    shown: usize,
}
impl Sheet {
    /// The last button is chosen first, so Enter never does more than close.
    pub fn new(title: &str, text: &str, buttons: Vec<(&'static str, Option<Act>)>) -> Self {
        Self {
            title: title.into(),
            text: text.into(),
            selected: buttons.len() - 1,
            buttons,
            rows: vec![],
            panel: [0; 4],
            lines: (0, vec![]),
            first: 0,
            shown: 1,
        }
    }
    unsafe fn draw(&mut self, d: &Brush, w: i32, h: i32) {
        const LINE: i32 = 26;
        let pw = (w - 48).min(620);
        let inner = pw - 64;
        if self.lines.0 != inner {
            self.lines = (inner, d.lines(&self.text, 17, inner));
        }
        let total = self.lines.1.len();
        self.shown = total.min(((h - 300) / LINE).clamp(1, 16) as usize);
        self.first = self.first.min(total - self.shown);
        let ph = 76 + self.shown as i32 * LINE + 84;
        let (x, y) = ((w - pw) / 2, ((h - ph) / 2).max(60));
        self.panel = [x, y, pw, ph];
        d.wash([0, 0, w, h], 0xa1080c12, 0xc0080c12, true);
        style::frosted(d, self.panel, 40);
        d.label(
            [x + 32, y + 20, inner, 44],
            &self.title,
            24,
            FG,
            true,
            false,
        );
        for (i, line) in self.lines.1[self.first..][..self.shown].iter().enumerate() {
            let r = [x + 32, y + 76 + i as i32 * LINE, inner, LINE];
            d.label(r, line, 17, 0xd4dbe7, false, false);
        }
        if self.shown < total {
            let track = self.shown as i32 * LINE;
            let thumb = (track * self.shown as i32 / total as i32).max(24);
            let at = (track - thumb) * self.first as i32 / (total - self.shown) as i32;
            d.soft_panel([x + pw - 16, y + 76 + at, 4, thumb], 0xff000000 | TRACK, 4);
        }
        self.rows.clear();
        let mut right = x + pw - 28;
        for (i, (label, _)) in self.buttons.iter().enumerate().rev() {
            let bw = (d.label_width(label, 17, true) + 48).max(120);
            right -= bw;
            let r = [right, y + ph - 66, bw, 42];
            let on = self.selected == i;
            if on {
                d.soft_panel(r, 0xff000000 | accent(), 42);
            } else {
                style::optical(d, r, 42, false);
            }
            d.label(r, label, 17, if on { BG } else { FG }, true, true);
            self.rows.insert(0, r);
            right -= 12;
        }
    }
    /// Whether the sheet stays open, and the action to run when it closes.
    fn input(&mut self, message: u32, key: usize, pt: (i32, i32)) -> (bool, Option<Act>) {
        let n = self.buttons.len();
        let last = self.lines.1.len().saturating_sub(self.shown);
        let at = self.rows.iter().position(|r| inside(*r, pt));
        match (message, key) {
            (WM_MOUSEMOVE, _) => self.selected = at.unwrap_or(self.selected),
            (WM_LBUTTONUP, _) => match at {
                Some(i) => return (false, self.buttons[i].1.clone()),
                None => return (inside(self.panel, pt), None),
            },
            (WM_MOUSEWHEEL, _) => {
                let up = (key >> 16) as i16 > 0;
                self.first = self
                    .first
                    .saturating_add_signed(if up { -3 } else { 3 })
                    .min(last);
            }
            (WM_KEYDOWN, 38) => self.first = self.first.saturating_sub(1),
            (WM_KEYDOWN, 40) => self.first = (self.first + 1).min(last),
            (WM_KEYDOWN, 33) => self.first = self.first.saturating_sub(self.shown),
            (WM_KEYDOWN, 34) => self.first = (self.first + self.shown).min(last),
            (WM_KEYDOWN, 36) => self.first = 0,
            (WM_KEYDOWN, 35) => self.first = last,
            (WM_KEYDOWN, 37) => self.selected = (self.selected + n - 1) % n,
            (WM_KEYDOWN, 9 | 39) => self.selected = (self.selected + 1) % n,
            (WM_KEYDOWN, 13 | 32) => return (false, self.buttons[self.selected].1.clone()),
            (WM_KEYDOWN, 27) => return (false, None),
            _ => {}
        }
        (true, None)
    }
}
#[test]
fn sheet_closes_without_acting_by_default() {
    let mut s = Sheet::new(
        "Update",
        "Text",
        vec![("Go", Some(Act::Reload)), ("Not now", None)],
    );
    s.rows = vec![[0, 0, 10, 10], [20, 0, 10, 10]];
    s.panel = [0, 0, 100, 100];
    assert!(matches!(s.input(WM_KEYDOWN, 13, (0, 0)), (false, None)));
    assert!(matches!(s.input(WM_KEYDOWN, 65, (0, 0)), (true, None)));
    assert!(matches!(s.input(WM_LBUTTONUP, 0, (50, 50)), (true, None)));
    assert!(matches!(s.input(WM_LBUTTONUP, 0, (150, 50)), (false, None)));
    s.input(WM_KEYDOWN, 9, (0, 0));
    assert!(matches!(
        s.input(WM_KEYDOWN, 13, (0, 0)),
        (false, Some(Act::Reload))
    ));
}
pub struct ItemMenu {
    item: Value,
    anchor: (i32, i32),
    commands: Vec<Command>,
    selected: Option<usize>,
    rows: Vec<Box4>,
}
pub struct Seasons {
    entries: Vec<(i64, usize)>,
    choices: Vec<(String, Act)>,
    anchor: Box4,
    opened: std::time::Instant,
    focus: usize,
    selected_choice: Option<usize>,
    first: usize,
    rows: Vec<Box4>,
    wheel: i32,
}

pub fn season_label(number: i64) -> String {
    if number == 0 {
        "Specials".into()
    } else {
        format!("Season {number}")
    }
}

/// Every menu lies on the page with the same soft edge.
unsafe fn shadow(d: &Brush, [x, y, w, h]: Box4) {
    for n in [6, 3] {
        d.soft_panel([x - n, y + 3 - n, w + n * 2, h + n * 2], 0x36000000, 32);
    }
}
impl Seasons {
    fn reveal(&mut self, count: usize) {
        self.first = self
            .first
            .min(self.focus)
            .max((self.focus + 1).saturating_sub(count))
            .min(self.entries.len().saturating_sub(count));
    }
    unsafe fn draw(&mut self, d: &Brush, w: i32, h: i32, button: Box4, current: i64) {
        let [bx, by, _, bh] = button;
        let above = by - 88;
        let below = h - by - bh - 18;
        let step = if w >= 2100 { 50 } else { 42 };
        let step = if self
            .choices
            .iter()
            .any(|(_, a)| matches!(a, Act::Pick("clear")))
        {
            step.min(((below - 22) / 9).max(34))
        } else {
            step
        };
        let count = self
            .entries
            .len()
            .min(9)
            .min(((above.max(below) - 16) / step).max(1) as usize);
        self.reveal(count);
        let width = if !self.choices.is_empty() {
            340
        } else if w >= 2100 {
            320
        } else {
            274
        };
        let height = 16 + count as i32 * step;
        let x = bx.min(w - width - 12).max(8);
        let offset = if style::reduced() {
            0
        } else {
            (6. * (1. - (self.opened.elapsed().as_secs_f32() / 0.16).min(1.)).powi(2)) as i32
        };
        let y = offset
            + if below >= height || below >= above {
                by + bh + 8
            } else {
                by - height - 8
            };
        shadow(d, [x, y, width, height]);
        style::frosted(d, [x, y, width, height], style::GLASS_CORNER);
        self.rows.clear();
        for (slot, &(number, episodes)) in
            self.entries.iter().skip(self.first).take(count).enumerate()
        {
            let r = [x + 8, y + 8 + slot as i32 * step, width - 16, step - 2];
            self.rows.push(r);
            let active = number == current;
            if self.first + slot == self.focus {
                d.soft_panel(
                    r,
                    0xff000000 | style::mix(style::palette().2, accent(), 20),
                    16,
                );
            }
            if let Some((label, action)) = self.choices.get(self.first + slot) {
                let hot = self.first + slot == self.focus;
                let profile = matches!(action,Act::Profile(id) if !id.is_empty());
                let pad = if profile {
                    let diameter = r[3] - 10;
                    let avatar = [x + 15, r[1] + 5, diameter, diameter];
                    d.soft_panel(
                        avatar,
                        0xff000000 | style::mix(style::palette().2, accent(), 32),
                        diameter,
                    );
                    d.label(
                        avatar,
                        &label.chars().take(1).collect::<String>().to_uppercase(),
                        16,
                        FG,
                        true,
                        true,
                    );
                    diameter + 10
                } else {
                    0
                };
                if let Some((name, value)) = label.split_once("    ·    ") {
                    d.label([x + 18, r[1], 110, r[3]], name, 15, FG, true, false);
                    d.label(
                        [x + 132, r[1], width - 160, r[3]],
                        value,
                        15,
                        if hot { FG } else { DIM },
                        false,
                        false,
                    );
                    d.glyph([x + width - 28, r[1], 18, r[3]], 0xe76c, 11, DIM);
                    continue;
                }
                d.label(
                    [x + 18 + pad, r[1], width - 62 - pad, r[3]],
                    label,
                    if w >= 2100 { 19 } else { 16 },
                    if hot { accent() } else { FG },
                    hot,
                    false,
                );
                if self.selected_choice == Some(self.first + slot) {
                    d.glyph([x + width - 42, r[1], 28, r[3]], 0xe73e, 16, accent());
                }
                continue;
            }
            if active {
                d.glyph([x + 12, r[1], 30, r[3]], 0xe73e, 15, accent());
            }
            d.label(
                [x + 44, r[1], width - 150, r[3]],
                &season_label(number),
                if w >= 2100 { 19 } else { 16 },
                if active { accent() } else { FG },
                true,
                false,
            );
            let suffix = if episodes == 1 { "episode" } else { "episodes" };
            d.label(
                [x + width - 108, r[1], 92, r[3]],
                &format!("{episodes} {suffix}"),
                14,
                DIM,
                false,
                true,
            );
        }
        if count < self.entries.len() {
            let track = height - 20;
            let thumb = (track * count as i32 / self.entries.len() as i32).max(16);
            let offset = (track - thumb) * self.first as i32 / (self.entries.len() - count) as i32;
            d.soft_panel(
                [x + width - 6, y + 10 + offset, 3, thumb],
                0xaa000000 | DIM,
                3,
            );
        }
    }
}
#[derive(Default)]
pub struct Context {
    pub popup: Option<Popup>,
    pub queue: VecDeque<Value>,
    pub pending: Option<String>,
}
impl Api {
    fn change_item(&self, id: &str, cmd: Command) -> Res<()> {
        let k = enc(id);
        let u = enc(&self.user);
        let response = match cmd {
            Command::Clear => self.raw(
                &format!("/UserItems/{k}/UserData?UserId={u}"),
                Some(json!({"PlaybackPositionTicks":0})),
            )?,
            Command::Played(on) => self.request(
                &format!("/UserPlayedItems/{k}?UserId={u}"),
                if on { "POST" } else { "DELETE" },
                None,
            )?,
            Command::Fav(on) => self.request(
                &format!("/UserFavoriteItems/{k}?UserId={u}"),
                if on { "POST" } else { "DELETE" },
                None,
            )?,
            _ => return Err("Unknown action".into()),
        };
        if cmd == Command::Clear && !response.is_empty() {
            let data: Value =
                serde_json::from_slice(&response).map_err(|_| "Unexpected reply from Jellyfin")?;
            if data["PlaybackPositionTicks"]
                .as_i64()
                .is_some_and(|t| t != 0)
            {
                return Err("Jellyfin kept the resume point".into());
            }
        }
        Ok(())
    }
}
impl Ui {
    pub fn popup_at(&mut self, pt: (i32, i32)) {
        if self.busy || self.api.is_none() || self.deck.is_some() {
            return;
        }
        let v = self.hits.iter().rev().find_map(|(r, act)| {
            if !inside(*r, pt) {
                return None;
            }
            match act {
                Act::Open(v) | Act::Info(v) | Act::Now(v) | Act::Menu(v) => Some(v.clone()),
                _ => None,
            }
        });
        if let Some(v) = v {
            self.open_popup(v, pt);
        }
    }
    pub fn open_popup(&mut self, v: Value, anchor: (i32, i32)) {
        use Command::*;
        let id = txt(&v, "Id");
        if id.is_empty() {
            return;
        }
        let mut commands = vec![];
        let row = self.sections.iter().find(|s| s.0 == RESUME).and_then(|s| {
            s.1.iter()
                .position(|it| it["Id"] == v["Id"])
                .map(|i| (i, s.1.len()))
        });
        if matches!(
            txt(&v, "Type"),
            "Episode" | "Movie" | "Video" | "MusicVideo"
        ) || row.is_some()
        {
            if num(&v["UserData"], "PlaybackPositionTicks") > 0 {
                commands.push(Resume);
            }
            commands.push(Start);
            if let Some((idx, count)) = row {
                if idx + 1 < count {
                    commands.push(All);
                }
                commands.push(Clear);
            }
            commands.push(Played(v["UserData"]["Played"] != true));
        }
        commands.extend([Fav(v["UserData"]["IsFavorite"] != true), Info, Web]);
        self.target = self.scroll;
        self.hub.ctx.popup = Some(Popup::Item(ItemMenu {
            item: v,
            anchor,
            commands,
            selected: None,
            rows: vec![],
        }));
    }
    pub unsafe fn choices(&mut self, choices: Vec<(String, Act)>) {
        if choices.is_empty() {
            self.hub.fx.toast("Nothing available yet");
            return;
        }
        self.target = self.scroll;
        let parent = GetParent(self.edits[0]);
        if !parent.is_null() {
            SetFocus(parent);
        }
        self.hub.ctx.popup = Some(Popup::Seasons(Seasons {
            entries: vec![(0, 0); choices.len()],
            choices,
            // Under the control that opened it, along its right edge when wide.
            anchor: match self.focus.anchor {
                Some([x, y, w, h]) => [x + (w - 340).max(0), y, w, h],
                None if self.api.is_none() => [625, self.mouse.1.max(78), 0, 0],
                None => [self.mouse.0.max(24), self.mouse.1.max(78), 0, 0],
            },
            opened: std::time::Instant::now(),
            focus: 0,
            selected_choice: None,
            first: 0,
            rows: vec![],
            wheel: 0,
        }));
    }
    /// A menu opened with the keyboard starts on its first command.
    pub(crate) fn popup_first(&mut self) {
        if let Some(Popup::Item(m)) = self.hub.ctx.popup.as_mut() {
            m.selected = Some(0);
        }
    }
    /// The open menu or sheet, for screen readers.
    pub(crate) fn popup_controls(&self) -> Option<Vec<reader::Control>> {
        let item = |rect: &Box4, name: String, kind, focused| reader::Control {
            rect: *rect,
            name,
            kind,
            focused,
        };
        use reader::Kind::{Button, MenuItem, Text};
        Some(match self.hub.ctx.popup.as_ref()? {
            Popup::Item(m) => m
                .rows
                .iter()
                .zip(&m.commands)
                .enumerate()
                .map(|(i, (r, c))| item(r, c.label().0.into(), MenuItem, m.selected == Some(i)))
                .collect(),
            Popup::Seasons(m) => m
                .rows
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let at = m.first + i;
                    let name = match m.choices.get(at) {
                        Some((name, _)) => name.replace("    ·    ", ", "),
                        None => season_label(m.entries[at].0),
                    };
                    item(r, name, MenuItem, m.focus == at)
                })
                .collect(),
            Popup::Sheet(s) => {
                let text = item(&s.panel, format!("{}. {}", s.title, s.text), Text, false);
                let buttons = s.rows.iter().zip(&s.buttons).enumerate();
                let buttons = buttons
                    .map(|(i, (r, (name, _)))| item(r, (*name).into(), Button, s.selected == i));
                std::iter::once(text).chain(buttons).collect()
            }
        })
    }
    #[cfg(test)]
    pub(crate) fn popup_row(&self, index: usize) -> Option<Box4> {
        match &self.hub.ctx.popup {
            Some(Popup::Seasons(m)) => index
                .checked_sub(m.first)
                .and_then(|i| m.rows.get(i))
                .copied(),
            _ => None,
        }
    }
    pub(crate) fn filter_popup_open(&self) -> bool {
        matches!(&self.hub.ctx.popup, Some(Popup::Seasons(m)) if m.choices.iter().any(|(_, a)| matches!(a, Act::Pick("clear") | Act::Filter(..))))
    }
    pub(crate) fn select_choice(&mut self, index: usize) {
        if let Some(Popup::Seasons(m)) = self.hub.ctx.popup.as_mut() {
            m.focus = index.min(m.entries.len().saturating_sub(1));
            m.first = m.focus;
            m.selected_choice = Some(m.focus);
        }
    }
    pub fn popup_moving(&self) -> bool {
        !style::reduced()
            && matches!(&self.hub.ctx.popup,Some(Popup::Seasons(m)) if m.opened.elapsed().as_millis()<180)
    }
    pub fn open_seasons(&mut self) {
        let mut counts = std::collections::BTreeMap::new();
        for ep in self.hub.data["episodes"].as_array().into_iter().flatten() {
            *counts.entry(num(ep, "ParentIndexNumber")).or_insert(0usize) += 1;
        }
        if counts.is_empty() {
            return;
        }
        let focus = counts
            .keys()
            .position(|&n| n == self.hub.season)
            .unwrap_or(0);
        self.hub.ctx.popup = Some(Popup::Seasons(Seasons {
            entries: counts.into_iter().collect(),
            choices: vec![],
            anchor: [0; 4],
            opened: std::time::Instant::now(),
            focus,
            selected_choice: None,
            first: 0,
            rows: vec![],
            wheel: 0,
        }));
    }
    pub unsafe fn popup_draw(&mut self, d: &Brush, w: i32, h: i32) {
        if let Some(Popup::Seasons(menu)) = self.hub.ctx.popup.as_mut() {
            if !menu.choices.is_empty() {
                let filter = menu
                    .choices
                    .iter()
                    .any(|(_, a)| matches!(a, Act::Pick("clear") | Act::Filter(..)));
                let anchor = if filter {
                    self.hits
                        .iter()
                        .find_map(|(r, a)| {
                            matches!(a, Act::Pick("filters")).then_some([
                                r[0] + r[2] - 340,
                                r[1],
                                340,
                                r[3],
                            ])
                        })
                        .unwrap_or(menu.anchor)
                } else {
                    menu.anchor
                };
                menu.draw(d, w, h, anchor, -1)
            } else if let Some((button, _)) =
                self.hits.iter().find(|(_, a)| matches!(a, Act::Season))
            {
                menu.draw(d, w, h, *button, self.hub.season);
            } else {
                self.hub.ctx.popup = None;
            }
            return;
        }
        if let Some(Popup::Sheet(s)) = self.hub.ctx.popup.as_mut() {
            s.draw(d, w, h);
            return;
        }
        let Some(Popup::Item(m)) = self.hub.ctx.popup.as_mut() else {
            return;
        };
        let a = 344;
        let b = 66 + 42 * m.commands.len() as i32;
        let x = m.anchor.0.clamp(10, (w - a - 12).max(10));
        let y = m.anchor.1.clamp(79, (h - b - 12).max(79));
        shadow(d, [x, y, a, b]);
        style::frosted(d, [x, y, a, b], style::GLASS_CORNER);
        d.label(
            [x + 20, y + 6, a - 40, 40],
            &title(&m.item),
            16,
            FG,
            true,
            false,
        );
        d.panel([x + 16, y + 49, a - 32, 1], 0x414853, 0);
        m.rows.clear();
        for (i, c) in m.commands.iter().enumerate() {
            let r = [x + 7, y + 56 + i as i32 * 42, a - 14, 40];
            m.rows.push(r);
            let hot = m.selected == Some(i);
            if hot {
                d.panel(r, style::mix(style::palette().2, accent(), 20), 16);
            }
            let (label, icon) = c.label();
            d.glyph(
                [x + 13, r[1], 38, 40],
                icon,
                17,
                if hot { accent() } else { DIM },
            );
            d.label(
                [x + 58, r[1], a - 65, 40],
                label,
                16,
                if hot { accent() } else { FG },
                hot,
                false,
            );
        }
    }
    pub unsafe fn popup_input(&mut self, message: u32, key: usize, pt: (i32, i32)) -> bool {
        if let Some(Popup::Seasons(menu)) = self.hub.ctx.popup.as_mut() {
            let last = menu.entries.len() - 1;
            if message == WM_KEYDOWN
                && key == 37
                && matches!(menu.choices.first(), Some((_, Act::Filter(..))))
            {
                self.action(Act::Pick("filters"));
                return true;
            }
            let page = menu.rows.len().max(1);
            let choice = match message {
                WM_MOUSEMOVE | WM_LBUTTONUP => {
                    let row = menu
                        .rows
                        .iter()
                        .position(|r| inside(*r, pt))
                        .map(|i| i + menu.first);
                    if message == WM_MOUSEMOVE {
                        if let Some(i) = row {
                            return std::mem::replace(&mut menu.focus, i) != i;
                        }
                        return false;
                    }
                    row
                }
                WM_MOUSEWHEEL => {
                    menu.wheel += (key >> 16) as i16 as i32;
                    let delta = menu.wheel / 120;
                    menu.wheel %= 120;
                    if delta == 0 {
                        return false;
                    }
                    let first = menu
                        .first
                        .saturating_add_signed(-delta as isize)
                        .min(menu.entries.len().saturating_sub(page));
                    menu.focus = first + menu.focus.saturating_sub(menu.first).min(page - 1);
                    menu.first = first;
                    return true;
                }
                WM_KEYDOWN
                    if matches!(key, 13 | 32)
                        || (key == 39
                            && matches!(menu.choices.first(), Some((_, Act::Pick("sort"))))) =>
                {
                    Some(menu.focus)
                }
                WM_KEYDOWN if (33..=40).contains(&key) => {
                    menu.focus = match key {
                        36 => 0,
                        35 => last,
                        33 => menu.focus.saturating_sub(page),
                        34 => (menu.focus + page).min(last),
                        38 | 37 => menu.focus.saturating_sub(1),
                        _ => (menu.focus + 1).min(last),
                    };
                    return true;
                }
                WM_KEYDOWN if key == 9 => {
                    let back = GetKeyState(16) < 0;
                    menu.focus = (menu.focus + if back { last } else { 1 }) % (last + 1);
                    return true;
                }
                WM_KEYDOWN if !matches!(key, 27 | 93 | 121) => return false,
                _ => None,
            };
            if let Some(i) = choice {
                if let Some((_, a)) = menu.choices.get(i).cloned() {
                    let focus = self.key_focus.filter(|_| message == WM_KEYDOWN);
                    self.hub.ctx.popup = None;
                    self.focus.anchor = focus;
                    self.action(a);
                    self.focus.anchor = None;
                    self.key_focus = self.key_focus.or(focus.filter(|_| self.detail.is_none()));
                    return true;
                }
                if !style::reduced() {
                    self.hub.fx.transition = Some(std::time::Instant::now());
                }
                self.hub.season = menu.entries[i].0;
                self.hub.offset = 0;
            }
            self.hub.ctx.popup = None;
            if message == WM_KEYDOWN && self.key_focus.is_none() {
                self.key_focus = self
                    .hits
                    .iter()
                    .find(|(_, a)| matches!(a, Act::Season | Act::Pick("filters")))
                    .map(|(r, _)| *r);
            }
            return true;
        }
        if let Some(Popup::Sheet(s)) = self.hub.ctx.popup.as_mut() {
            let (open, act) = s.input(message, key, pt);
            if !open {
                let focus = self.key_focus;
                self.hub.ctx.popup = None;
                if let Some(act) = act {
                    self.action(act);
                }
                self.key_focus = self.key_focus.or(focus);
            }
            return true;
        }
        let Some(Popup::Item(m)) = self.hub.ctx.popup.as_mut() else {
            return false;
        };
        let old = m.selected;
        match message {
            WM_MOUSEMOVE | WM_LBUTTONUP => {
                m.selected = m.rows.iter().position(|r| inside(*r, pt));
                if message == WM_MOUSEMOVE {
                    return old != m.selected;
                }
            }
            WM_KEYDOWN if matches!(key, 9 | 35 | 36 | 38 | 40) => {
                let n = m.commands.len();
                let back = key == 38 || key == 9 && unsafe { GetKeyState(16) } < 0;
                m.selected = Some(match key {
                    36 => 0,
                    35 => n - 1,
                    _ if back => (old.unwrap_or(0) + n - 1) % n,
                    _ => old.map_or(0, |i| (i + 1) % n),
                });
                return true;
            }
            WM_KEYDOWN if matches!(key, 13 | 32) && old.is_some() => {}
            // Any other key than Escape and the Menu key leaves the menu open.
            WM_KEYDOWN if !matches!(key, 27 | 93 | 121) => return false,
            _ => {
                self.hub.ctx.popup = None;
                return true;
            }
        }
        let Some(Popup::Item(m)) = self.hub.ctx.popup.take() else {
            return false;
        };
        if let Some(cmd) = m.selected.map(|i| m.commands[i]) {
            self.run_item(m.item, cmd);
        }
        true
    }
    unsafe fn run_item(&mut self, item: Value, cmd: Command) {
        use Command::*;
        let Some(api) = self.api.clone() else { return };
        let id = txt(&item, "Id").to_owned();
        match cmd {
            Resume => self.action(Act::Now(item)),
            Start => {
                self.detail = Some(item);
                self.action(Act::Play(0));
            }
            All => {
                if let Some(row) = self.sections.iter().find(|s| s.0 == RESUME) {
                    self.hub.ctx.queue = row
                        .1
                        .iter()
                        .skip_while(|v| v["Id"] != item["Id"])
                        .skip(1)
                        .cloned()
                        .collect();
                    self.action(Act::Now(item));
                }
            }
            Info => self.action(Act::Info(item)),
            Web => {
                let h = GetParent(self.edits[0]);
                let mut r = RECT::default();
                scale::client(h, &mut r);
                self.hub.seerr = false;
                self.web_home = web::Web::open(
                    h,
                    &format!(
                        "{}#/details?id={}{}",
                        web::home_url(&api.base),
                        enc(&id),
                        item["ServerId"]
                            .as_str()
                            .map(|id| format!("&serverId={}", enc(id)))
                            .unwrap_or_default()
                    ),
                    [0, 46, r.right, r.bottom - 46],
                    false,
                );
                if self.web_home.is_none() {
                    self.hub.fx.toast("Jellyfin Web unavailable");
                }
            }
            _ => {
                if self.hub.ctx.pending.is_some() {
                    self.hub.fx.toast("Waiting for Jellyfin");
                    return;
                }
                self.hub.ctx.pending = Some(id.clone());
                let tx = self.tx.clone();
                let user = hub::key(&api);
                thread::spawn(move || {
                    let result = api.change_item(&id, cmd);
                    let _ = tx.send(Msg::Changed(user, id, cmd, result));
                });
            }
        }
    }
    pub fn changed(&mut self, user: String, id: String, cmd: Command, result: Res<()>) {
        self.hub.ctx.pending = None;
        if self.api.as_ref().map(hub::key) != Some(user) {
            return;
        }
        if let Err(e) = result {
            self.status = format!("Jellyfin could not save the change. {e}");
            return;
        }
        let clear = matches!(cmd, Command::Clear | Command::Played(_));
        let update = |it: &mut Value| {
            if txt(it, "Id") != id {
                return;
            }
            if clear {
                it["UserData"]["PlaybackPositionTicks"] = json!(0);
                it["UserData"]["PlayedPercentage"] = Value::Null;
            }
            match cmd {
                Command::Played(done) => it["UserData"]["Played"] = json!(done),
                Command::Fav(on) => it["UserData"]["IsFavorite"] = json!(on),
                _ => {}
            }
        };
        for (name, items) in &mut self.sections {
            if clear && name == RESUME {
                items.retain(|v| txt(v, "Id") != id);
            }
            for it in items {
                update(it)
            }
        }
        self.sections.retain(|s| s.0 != RESUME || !s.1.is_empty());
        if let Some(it) = self.detail.as_mut() {
            update(it);
        }
        if let Some(episodes) = self.hub.data["episodes"].as_array_mut() {
            for it in episodes {
                update(it)
            }
        }
        self.hub.fx.toast(cmd.success());
    }
}
#[test]
fn resume_update_only_writes_position() {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
    };
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let api = Api {
        base: format!("http://{}", server.local_addr().unwrap()),
        user: "me".into(),
        ..Default::default()
    };
    let task = thread::spawn(move || {
        let (mut socket, _) = server.accept().unwrap();
        let mut r = BufReader::new(&socket);
        let mut header = String::new();
        while !header.ends_with("\r\n\r\n") {
            assert!(r.read_line(&mut header).unwrap() > 0);
        }
        assert!(header.starts_with("POST /UserItems/ep/UserData?UserId=me "));
        let n = header
            .lines()
            .find_map(|l| {
                l.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .and_then(|s| s.trim().parse::<usize>().ok())
            })
            .unwrap();
        let mut b = vec![0; n];
        r.read_exact(&mut b).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&b).unwrap(),
            json!({"PlaybackPositionTicks":0})
        );
        let reply = json!({"PlaybackPositionTicks":0,"Played":true,"PlayCount":2}).to_string();
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            reply.len(),
            reply
        )
        .unwrap();
    });
    api.change_item("ep", Command::Clear).unwrap();
    task.join().unwrap();
}
