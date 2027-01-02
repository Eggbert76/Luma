use super::*;
use std::{cell::Cell, time::Instant};
pub const CARD_CORNER: i32 = 24;
pub const SMALL_CORNER: i32 = 16;
pub const CONTROL_CORNER: i32 = 20;
pub const LOOKS: [(&str, u32, u32, u32, u32); 5] = [
    ("Obsidian", 0x050607, 0x1b1c20, 0xe1e4ed, 0x8992aa),
    ("Aurora", 0x070f14, 0x142630, 0x68ead1, 0xa786ff),
    ("Ember", 0x110c0a, 0x2c211e, 0xffba81, 0xe26c46),
    ("Midnight", 0x060c19, 0x142239, 0x8ed3ff, 0x607bff),
    ("Sakura", 0x120a14, 0x2e1b2c, 0xffaaca, 0xc08aff),
];
thread_local! {static LOOK:Cell<usize>=const{Cell::new(1)};static REDUCE:Cell<bool>=const{Cell::new(false)};static OPAQUE:Cell<bool>=const{Cell::new(false)};static CONTRAST:Cell<bool>=const{Cell::new(false)};}
pub fn opaque() -> bool {
    OPAQUE.get() || CONTRAST.get()
}
pub const GLASS_CORNER: i32 = 30;
pub use crate::glass::{frosted, frosted_sheet, matte, matte_canvas, optical};
pub fn reduced() -> bool {
    REDUCE.get()
}
/// Windows' own animation, transparency and high contrast settings.
unsafe fn windows_choices() -> [bool; 3] {
    use windows_sys::Win32::System::Registry::*;
    if cfg!(test) {
        return [true, true, false];
    }
    let mut animate = 1i32;
    SystemParametersInfoW(0x1042, 0, (&mut animate as *mut i32).cast(), 0);
    // HIGHCONTRASTW: size, flags, scheme name.
    let mut contrast: (u32, u32, *mut u16) = (16, 0, null_mut());
    SystemParametersInfoW(
        0x42,
        16,
        (&mut contrast as *mut (u32, u32, *mut u16)).cast(),
        0,
    );
    let (mut transparent, mut size) = (1u32, 4u32);
    RegGetValueW(
        HKEY_CURRENT_USER,
        w(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
        w("EnableTransparency").as_ptr(),
        RRF_RT_REG_DWORD,
        null_mut(),
        (&mut transparent as *mut u32).cast(),
        &mut size,
    );
    [animate != 0, transparent != 0, contrast.1 & 1 != 0]
}
/// Quiet text, which high contrast makes brighter.
pub fn ink(c: u32) -> u32 {
    if c == DIM && CONTRAST.get() {
        0xe4e8f2
    } else {
        c
    }
}
#[test]
fn settings_override_windows_choices() {
    apply(&json!({}));
    assert!(!reduced() && !opaque());
    apply(&json!({"reduce":true,"opaque":true}));
    assert!(reduced() && opaque());
    apply(&json!({"reduce":false,"opaque":false}));
    assert!(!reduced() && !opaque());
    CONTRAST.set(true);
    assert!(opaque() && ink(DIM) != DIM && tone(TRACK) != TRACK && ink(FG) == FG);
    apply(&json!({}));
    assert_eq!(ink(DIM), DIM);
}
pub fn apply(v: &Value) {
    let i = v["theme"].as_u64().unwrap_or(match num(v, "colour") {
        3 => 2,
        4 => 4,
        2 => 3,
        _ => 1,
    }) as usize
        % 5;
    LOOK.set(i);
    // Windows decides until the same choice is made in Fynvi's settings.
    let [animate, transparent, contrast] = unsafe { windows_choices() };
    REDUCE.set(v["reduce"].as_bool().unwrap_or(!animate));
    OPAQUE.set(v["opaque"].as_bool().unwrap_or(!transparent));
    CONTRAST.set(contrast);
    set_accent(v["colour"].as_u64().unwrap_or(0) as usize);
}
pub fn look() -> usize {
    LOOK.get()
}
pub fn palette() -> (&'static str, u32, u32, u32, u32) {
    LOOKS[LOOK.get()]
}
pub fn tone(c: u32) -> u32 {
    let p = palette();
    match c {
        BG => p.1,
        TRACK if CONTRAST.get() => 0xb4bccd,
        PANEL | 0x202937 | 0x10151e | 0x10151f => p.2,
        _ => c,
    }
}
pub fn mix(a: u32, b: u32, f: u32) -> u32 {
    let m = |s: u32| ((((a >> s) & 255) * (100 - f) + ((b >> s) & 255) * f) / 100) << s;
    m(16) | m(8) | m(0)
}
const SPLASH_REVEAL_MS: u128 = 800;
const SPLASH_TOTAL_MS: u128 = SPLASH_REVEAL_MS + 1600;

#[derive(Default)]
pub struct Effects {
    pub scroll_mark: Option<Instant>,
    pub placeholder: Option<Instant>,
    pub notice: Option<(String, Instant)>,
    pub startup: Option<Instant>,
    pub transition: Option<Instant>,
    pub tab_motion: Option<(Instant, usize, usize)>,
    pub pulse: Option<Instant>,
    pub last_id: String,
    pub logo: Option<Instant>,
    pub glows: std::collections::HashMap<String, u32>,
}
impl Effects {
    pub fn toast(&mut self, s: &str) {
        self.notice = Some((s.to_owned(), Instant::now()));
    }
    pub fn tick(&mut self, busy: bool) -> bool {
        let mut changed = false;
        if let Some(t) = self.scroll_mark {
            let ms = t.elapsed().as_millis();
            if ms >= 1450 {
                self.scroll_mark = None;
                changed = true;
            } else if ms >= 1220 && !reduced() {
                changed = true;
            }
        }
        if let Some((stamp, _, _)) = self.tab_motion {
            changed = true;
            if reduced() || stamp.elapsed().as_millis() >= 210 {
                self.tab_motion = None;
            }
        }
        if let Some(start) = self.startup {
            let elapsed = start.elapsed().as_millis();
            if reduced() || elapsed >= SPLASH_TOTAL_MS {
                self.startup = None;
                crate::timing::mark("splash_done", 0);
                if !reduced() {
                    self.transition = Some(Instant::now());
                }
                changed = true;
            } else {
                // Allow a final fully lit frame, then hold without animating.
                changed |= elapsed < SPLASH_REVEAL_MS + 50;
            }
        }
        for (time, duration) in [(&mut self.transition, 210), (&mut self.logo, 650)] {
            if time.is_some() {
                changed = true;
                if reduced() || time.unwrap().elapsed().as_millis() >= duration {
                    *time = None;
                }
            }
        }
        if let Some((_, t)) = &self.notice {
            let age = t.elapsed().as_millis();
            if age >= 2600 {
                self.notice = None;
                changed = true;
            } else if !reduced() && !(300..=2300).contains(&age) {
                changed = true;
            }
        }
        if busy && !reduced() && self.pulse.is_none_or(|t| t.elapsed().as_millis() > 60) {
            self.pulse = Some(Instant::now());
            changed = true;
        }
        changed
    }
    pub unsafe fn finish(&self, d: &Brush, w: i32, h: i32) {
        if let Some(t) = self.transition.filter(|_| !reduced()) {
            let v = (1. - t.elapsed().as_secs_f32() / 0.21).clamp(0., 1.);
            let c = ((v * v * (3. - 2. * v) * 158.) as u32) << 24 | palette().1;
            d.wash([0, 0, w, h], c, c, true);
        }
        if let Some((s, t)) = &self.notice {
            let age = t.elapsed().as_secs_f32();
            let dy = if reduced() {
                0
            } else {
                (90. * (1. - (age.min(2.6 - age) / 0.26).clamp(0., 1.)).powi(2)) as i32
            };
            let y = h - 90 + dy;
            d.panel(
                [w / 2 - 161, y - 1, 322, 52],
                mix(palette().2, accent(), 38),
                52,
            );
            optical(d, [w / 2 - 160, y, 320, 50], 50, false);
            d.glyph([w / 2 - 142, y, 36, 50], 0xe73e, 17, accent());
            d.label([w / 2 - 106, y, 248, 50], s, 16, FG, true, true);
        }
    }
}
pub unsafe fn splash(d: &Brush, w: i32, h: i32, t: Instant) {
    let p = palette();
    let f = (t.elapsed().as_secs_f32() * 1000. / SPLASH_REVEAL_MS as f32).min(1.);
    d.wash(
        [0, 0, w, h],
        0xff000000 | mix(p.1, p.4, 15),
        0xff000000 | p.1,
        true,
    );
    let x = w / 2 - 42;
    let y = h / 2 - 69;
    for (i, (r, color)) in [
        ([x, y, 15, 72], accent()),
        ([x + 23, y, 61, 15], mix(accent(), p.4, 50)),
        ([x + 23, y + 29, 42, 15], p.4),
    ]
    .into_iter()
    .enumerate()
    {
        let a = ((f - i as f32 * 0.1) * 2.).clamp(0., 1.);
        if a > 0. {
            d.panel(r, mix(p.1, color, (a * 100.) as u32), 15);
        }
    }
    d.label(
        [0, h / 2 + 26, w, 48],
        "F Y N V I",
        30,
        mix(p.1, FG, (100. * f) as u32),
        true,
        true,
    );
    d.label(
        [0, h / 2 + 76, w, 24],
        &format!("M A T E R I A L S    /    {}", env!("CARGO_PKG_VERSION")),
        13,
        mix(p.1, accent(), (f * f * 100.) as u32),
        true,
        true,
    );
}
pub unsafe fn themes(u: &mut Ui, d: &Brush, x: i32, y: i32, w: i32, h: i32) {
    let step = w / 5;
    for (i, &(name, bg, s, a, b)) in LOOKS.iter().enumerate() {
        let l = x + i as i32 * step;
        let r = [l, y, step - 8, h];
        let active = palette().0 == name;
        d.panel(
            r,
            if active {
                a
            } else if inside(r, u.mouse) {
                DIM
            } else {
                s
            },
            18,
        );
        d.panel([l + 2, y + 2, step - 12, h - 4], bg, 16);
        let preview = [l + 6, y + 6, step - 20, h - 38];
        crate::glass::gradient(
            d,
            preview,
            12,
            0xff000000 | mix(bg, b, 70),
            0xff000000 | mix(bg, a, 24),
        );
        let [px, py, pw, ph] = preview;
        d.soft_panel([px + 6, py + 6, pw / 3, 4], 0xe0ffffff, 4);
        d.soft_panel([px + 6, py + ph - 10, pw / 4, 5], 0xff000000 | a, 5);
        if active {
            let mark = [px + pw - 22, py + 4, 18, 18];
            d.soft_panel(mark, 0xff000000 | a, 18);
            d.glyph(mark, 0xe73e, 11, bg);
        }
        d.label(
            [l, y + h - 32, step - 8, 30],
            name,
            if h >= 100 { 20 } else { 15 },
            if active { a } else { FG },
            true,
            true,
        );
        u.hits.push((r, Act::Look(i)));
    }
}
pub unsafe fn shimmer(d: &Brush, [x, y, w, h]: Box4) {
    d.panel([x, y, w, h], PANEL, 18);
    if !reduced() {
        let f = (windows_sys::Win32::System::SystemInformation::GetTickCount64() % 1400) as i32;
        let t = x + f * (w + 160) / 1400 - 80;
        let saved = d.clip([x + 4, y + 4, w - 8, h - 8]);
        d.wash([t - 80, y, 80, h], 0x00ffffff, 0x12ffffff, false);
        d.wash([t, y, 80, h], 0x12ffffff, 0x00ffffff, false);
        d.unclip(saved);
    }
}

pub const SUB_LANGS: [(&str, &str); 7] = [
    ("English", "eng"),
    ("French", "fra"),
    ("German", "deu"),
    ("Spanish", "spa"),
    ("Japanese", "jpn"),
    ("Italian", "ita"),
    ("Any language", ""),
];
pub fn subtitle_language(v: &Value) -> (&'static str, &'static str) {
    SUB_LANGS[num(v, "subtitle_language").rem_euclid(SUB_LANGS.len() as i64) as usize]
}
pub const HOME_ORDERS: [&str; 3] = ["Resume first", "Episodes first", "Recently added first"];
pub fn home_order_name(v: &Value) -> &'static str {
    HOME_ORDERS[num(v, "home_order").rem_euclid(3) as usize]
}
pub fn home_row(label: &str, config: &Value) -> (bool, i32) {
    let group = match label {
        "Continue watching" => 0,
        "Next up" | "New episodes" => 1,
        s if s.starts_with("Recently added") => 2,
        _ => 3,
    };
    let order = [[0, 1, 2, 3], [1, 0, 2, 3], [1, 2, 0, 3]]
        [num(config, "home_order").rem_euclid(3) as usize];
    let key = ["home_resume", "home_episodes", "home_recent", "home_other"][group];
    (config[key].as_bool().unwrap_or(true), order[group])
}
#[test]
fn home_preferences() {
    assert_eq!(home_row("Continue watching", &json!({})), (true, 0));
    assert_eq!(
        home_row(
            "New episodes",
            &json!({"home_order":1,"home_episodes":false})
        ),
        (false, 0)
    );
    assert_eq!(
        home_row("Recently added movies", &json!({"home_order":2})),
        (true, 0)
    );
}
