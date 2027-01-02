use super::*;
pub const BG: u32 = 0x090c12;
pub const FG: u32 = 0xf5f6ff;
pub const DIM: u32 = 0xa4abc1;
thread_local! {static COLOUR:std::cell::Cell<usize>=const{std::cell::Cell::new(0)};}
pub fn set_accent(i: usize) {
    COLOUR.set(i % 6)
}
thread_local! {pub static ART_ACCENT:std::cell::Cell<Option<u32>>=const{std::cell::Cell::new(None)};}
pub fn accent() -> u32 {
    if let Some(c) = ART_ACCENT.get() {
        return c;
    }
    [0x68ead1, 0xb69bff, 0x7dcaff, 0xffb981, 0xff92b8, 0xe1e4ed][COLOUR.get()]
}
pub const PANEL: u32 = 0x191f2a;
/// Scrollbars, progress tracks and field outlines: at least 3:1 on every theme.
pub const TRACK: u32 = 0x6b7488;
/// Text that reports a problem.
pub const ALERT: u32 = 0xffb491;
pub type Box4 = [i32; 4];
pub fn rgb(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
pub fn inside([x, y, a, b]: Box4, (i, j): (i32, i32)) -> bool {
    i >= x && i < x + a && j >= y && j < y + b
}
pub(crate) fn text_weight(size: i32, bold: bool) -> i32 {
    if !bold {
        400
    } else if size >= 26 {
        700
    } else {
        600
    }
}
/// Away from 100%, text has room for the real semibold. At 100%, Windows
/// thickens the regular weight by one pixel, which is what 4.4 looks like.
pub(crate) fn real_semibold() -> bool {
    scale::factor() != 1.
}
pub unsafe fn font(size: i32, bold: bool) -> HFONT {
    let weight = text_weight(size, bold);
    let family = if weight == 600 && real_semibold() {
        "Segoe UI Semibold"
    } else {
        "Segoe UI"
    };
    CreateFontW(
        -size,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        w(family).as_ptr(),
    )
}
struct FontCache(std::collections::HashMap<(i32, bool, bool), HFONT>);
impl Drop for FontCache {
    fn drop(&mut self) {
        unsafe {
            for f in self.0.values() {
                DeleteObject(*f);
            }
        }
    }
}
thread_local! { static LABEL_FONTS: std::cell::RefCell<FontCache> = std::cell::RefCell::new(FontCache(Default::default())); }
unsafe fn label_font(size: i32, bold: bool) -> HFONT {
    LABEL_FONTS.with(|cache| {
        let mut c = cache.borrow_mut();
        let key = (size, bold, real_semibold());
        if c.0.len() >= 96 && !c.0.contains_key(&key) {
            for (_, f) in c.0.drain() {
                DeleteObject(f);
            }
        }
        *c.0.entry(key).or_insert_with(|| font(size, bold))
    })
}
fn visible(dc: HDC, [x, y, w, h]: Box4) -> bool {
    w > 0
        && h > 0
        && unsafe {
            RectVisible(
                dc,
                &RECT {
                    left: x,
                    top: y,
                    right: x + w + 1,
                    bottom: y + h + 1,
                },
            ) != 0
        }
}
// Artwork is repeatedly blitted from cached bitmaps while scrolling. Reuse
// the memory DC instead of constructing a new GDI context for every card.
struct CardDc(HDC);
impl Drop for CardDc {
    fn drop(&mut self) {
        CARD_DC.with(|slot| {
            let old = slot.0.replace(self.0);
            if !old.is_null() {
                unsafe {
                    DeleteDC(old);
                }
            }
        });
    }
}
struct CardDcSlot(std::cell::Cell<HDC>);
impl Drop for CardDcSlot {
    fn drop(&mut self) {
        let dc = self.0.get();
        if !dc.is_null() {
            unsafe {
                DeleteDC(dc);
            }
        }
    }
}
thread_local! { static CARD_DC: CardDcSlot = const { CardDcSlot(std::cell::Cell::new(null_mut())) }; }
impl CardDc {
    unsafe fn acquire(dc: HDC) -> Self {
        let cached = CARD_DC.with(|slot| slot.0.replace(null_mut()));
        Self(if cached.is_null() {
            CreateCompatibleDC(dc)
        } else {
            cached
        })
    }
}
/// Brightness of a colour from 0 to 255, weighted roughly as the eye sees it.
pub fn brightness(c: u32) -> u32 {
    ((c >> 16 & 255) * 2 + (c >> 8 & 255) * 5 + (c & 255)) / 8
}
/// Opacity of an extra layer of `tint` that brings artwork as bright as `glare`
/// down to `target`, when `covered` percent of it is hidden already. Zero for
/// artwork that is dark enough.
pub fn veil(glare: u32, target: u32, covered: u32, tint: u32) -> u32 {
    let tint = brightness(tint).min(target - 1);
    if glare <= target {
        return 0;
    }
    // The share of the artwork that may still show through both layers.
    let share = 255 * (target - tint) / (glare - tint);
    255u32.saturating_sub(share * 100 / (100 - covered))
}
#[test]
fn veil_only_covers_bright_artwork() {
    assert_eq!(veil(90, 96, 0, 0), 0);
    assert_eq!(veil(120, 96, 25, 0), 0);
    assert!(veil(255, 96, 25, 0) > veil(180, 96, 25, 0));
    for tint in [0u32, 0x303030] {
        let a = veil(255, 96, 0, tint);
        let shown = (255 * (255 - a) + brightness(tint) * a) / 255;
        assert!((93..=97).contains(&shown), "{shown}");
    }
}
/// Relative luminance, as WCAG contrast uses it.
pub fn luminance(c: u32) -> f32 {
    let f = |shift: u32| {
        let v = (c >> shift & 255) as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(16) + 0.7152 * f(8) + 0.0722 * f(0)
}
pub struct Brush(pub HDC);
impl Brush {
    /// Outline drawn just inside `rect`, following its rounded corners.
    pub unsafe fn ring(&self, [x, y, w, h]: Box4, argb: u32, corner: i32, width: i32) {
        if w <= width || h <= width {
            return;
        }
        let radius = corner.clamp(0, w.min(h)) as f32 / 2.;
        if self.0.is_null() {
            native::submit(fynvi_core::scene::Command::Ring {
                rect: [x, y, w, h],
                argb,
                radius,
                width,
            });
            return;
        }
        let (mut g, mut path, mut pen) = (null_mut(), null_mut(), null_mut());
        if gp::GdipCreateFromHDC(self.0, &mut g) != 0 {
            return;
        }
        gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias8x8);
        gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHalf);
        let half = width as f32 / 2.;
        let c = (2. * (radius - half)).max(1.);
        let (x, y) = (x as f32 + half, y as f32 + half);
        let (w, h) = ((w - width) as f32, (h - width) as f32);
        if gp::GdipCreatePath(gp::FillModeWinding, &mut path) == 0
            && gp::GdipCreatePen1(argb, width as f32, gp::UnitPixel, &mut pen) == 0
        {
            for (ax, ay, start) in [
                (x, y, 180.),
                (x + w - c, y, 270.),
                (x + w - c, y + h - c, 0.),
                (x, y + h - c, 90.),
            ] {
                gp::GdipAddPathArc(path, ax, ay, c, c, start, 90.);
            }
            gp::GdipClosePathFigure(path);
            gp::GdipDrawPath(g, pen, path);
        }
        if !pen.is_null() {
            gp::GdipDeletePen(pen);
        }
        if !path.is_null() {
            gp::GdipDeletePath(path);
        }
        gp::GdipDeleteGraphics(g);
    }
    // Only migrated screens receive a native brush. Legacy paths continue to
    // use a valid memory DC, including player overlays and bitmap artwork.
    pub fn native() -> Self {
        Self(null_mut())
    }
    pub unsafe fn clip(&self, [x, y, w, h]: Box4) -> i32 {
        if self.0.is_null() {
            native::submit(fynvi_core::scene::Command::PushClip([x, y, w, h]));
            0
        } else {
            let saved = SaveDC(self.0);
            IntersectClipRect(self.0, x, y, x + w, y + h);
            saved
        }
    }
    /// Cut a card or portrait to its rounded outline until `unclip`.
    pub unsafe fn round_clip(&self, [x, y, w, h]: Box4, corner: i32) -> i32 {
        if self.0.is_null() {
            native::submit(fynvi_core::scene::Command::PushRound(
                [x, y, w, h],
                corner as f32 / 2.,
            ));
            return 0;
        }
        let saved = SaveDC(self.0);
        let region = scale::round_region(self.0, [x, y, w, h], corner);
        SelectClipRgn(self.0, region);
        DeleteObject(region);
        saved
    }
    pub unsafe fn unclip(&self, saved: i32) {
        if self.0.is_null() {
            native::submit(fynvi_core::scene::Command::PopClip);
        } else {
            RestoreDC(self.0, saved);
        }
    }
    /// Antialiased, alpha-aware rounded surface for prominent controls.
    /// Leave the fast GDI panel path for dense scrolling thumbnail grids.
    pub unsafe fn soft_panel(&self, [x, y, w, h]: Box4, argb: u32, corner: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        if self.0.is_null() {
            native::submit(fynvi_core::scene::Command::Fill {
                rect: [x, y, w, h],
                argb,
                radius: corner.clamp(0, w.min(h)) as f32 / 2.,
            });
            return;
        }
        let mut g = null_mut();
        let mut path = null_mut();
        let mut brush = null_mut();
        if gp::GdipCreateFromHDC(self.0, &mut g) != 0 {
            self.panel([x, y, w, h], argb & 0xffffff, 0);
            return;
        }
        gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias8x8);
        let c = corner.clamp(1, w.min(h)) as f32;
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        if gp::GdipCreatePath(gp::FillModeWinding, &mut path) == 0
            && gp::GdipCreateSolidFill(argb, &mut brush) == 0
        {
            for (ax, ay, start) in [
                (x, y, 180.),
                (x + w - c, y, 270.),
                (x + w - c, y + h - c, 0.),
                (x, y + h - c, 90.),
            ] {
                gp::GdipAddPathArc(path, ax, ay, c, c, start, 90.);
            }
            gp::GdipClosePathFigure(path);
            gp::GdipFillPath(g, brush as _, path);
        }
        if !brush.is_null() {
            gp::GdipDeleteBrush(brush as _);
        }
        if !path.is_null() {
            gp::GdipDeletePath(path);
        }
        gp::GdipDeleteGraphics(g);
    }
    pub unsafe fn panel(&self, [x, y, a, b]: Box4, c: u32, r: i32) {
        if a <= 0 || b <= 0 {
            return;
        }
        if self.0.is_null() {
            // GDI fills square panels one pixel further right and down.
            let edge = (r == 0 && native::compatible()) as i32;
            native::submit(fynvi_core::scene::Command::Fill {
                rect: [x, y, a + edge, b + edge],
                argb: 0xff000000 | style::tone(c),
                radius: r.clamp(0, a.min(b)) as f32 / 2.,
            });
            return;
        }
        if r > 1 && a > 1 && b > 1 {
            self.soft_panel([x, y, a, b], 0xff000000 | style::tone(c), r);
            return;
        }
        let brush = GetStockObject(DC_BRUSH) as HBRUSH;
        let old_colour = SetDCBrushColor(self.0, rgb(style::tone(c)));
        if r == 0 {
            FillRect(
                self.0,
                &RECT {
                    left: x,
                    top: y,
                    right: x + a + 1,
                    bottom: y + b + 1,
                },
                brush,
            );
            SetDCBrushColor(self.0, old_colour);
            return;
        }
        let prev = SelectObject(self.0, brush);
        let pen = SelectObject(self.0, GetStockObject(NULL_PEN));
        RoundRect(self.0, x, y, x + a + 1, y + b + 1, r, r);
        SelectObject(self.0, pen);
        SelectObject(self.0, prev);
        SetDCBrushColor(self.0, old_colour);
    }
    pub unsafe fn paragraph(&self, [x, y, width, height]: Box4, text: &str, size: i32, color: u32) {
        let line = size + 6;
        let rows = (height / line).max(1);
        let words: Vec<_> = text.split_whitespace().collect();
        let mut first = 0;
        for row in 0..rows {
            if first >= words.len() {
                break;
            }
            let mut end = first + 1;
            if row == rows - 1 {
                end = words.len();
            } else {
                while end < words.len()
                    && self.label_width(&words[first..=end].join(" "), size, false) <= width
                {
                    end += 1;
                }
            }
            self.label(
                [x, y + row * line, width, line.min(height - row * line)],
                &words[first..end].join(" "),
                size,
                color,
                false,
                false,
            );
            first = end;
        }
    }
    /// The lines that `text` needs at this width; its own line breaks stay.
    pub unsafe fn lines(&self, text: &str, size: i32, width: i32) -> Vec<String> {
        let mut lines = vec![];
        for part in text.trim().lines() {
            let mut line = String::new();
            for word in part.split_whitespace() {
                let next = format!("{line}{}{word}", if line.is_empty() { "" } else { " " });
                if !line.is_empty() && self.label_width(&next, size, false) > width {
                    lines.push(std::mem::replace(&mut line, word.to_owned()));
                } else {
                    line = next;
                }
            }
            lines.push(line);
        }
        lines
    }
    pub unsafe fn label_width(&self, text: &str, size: i32, bold: bool) -> i32 {
        let dc = if self.0.is_null() {
            GetDC(null_mut())
        } else {
            self.0
        };
        if dc.is_null() {
            return text.chars().count() as i32 * size / 2;
        }
        if self.0.is_null() {
            scale::prepare(dc);
        }
        let old = SelectObject(dc, label_font(size, bold));
        let text = w(text);
        let mut extent = SIZE::default();
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32 - 1, &mut extent);
        SelectObject(dc, old);
        if self.0.is_null() {
            ReleaseDC(null_mut(), dc);
        }
        extent.cx
    }
    pub unsafe fn label(
        &self,
        [x, y, a, b]: Box4,
        s: &str,
        size: i32,
        c: u32,
        bold: bool,
        center: bool,
    ) {
        let c = style::ink(c);
        if self.0.is_null() && !native::compatible() {
            native::submit(fynvi_core::scene::Command::Text {
                rect: [x, y, a, b],
                text: s.to_owned(),
                size,
                argb: 0xff000000 | c,
                bold,
                center,
                icon: false,
            });
            return;
        }
        let native = self.0.is_null();
        if native && !native::visible([x, y, a, b]) || !native && !visible(self.0, [x, y, a, b]) {
            return;
        }
        // Direct2D gets the same lines at the same height, measured with GDI.
        let measure = native.then(|| CardDc::acquire(null_mut()));
        let dc = measure.as_ref().map_or(self.0, |d| d.0);
        let state = measure.as_ref().map_or(0, |_| SaveDC(dc));
        if state != 0 {
            scale::prepare(dc);
        }
        let f = label_font(size, bold);
        let prev = SelectObject(dc, f);
        let mut metrics = TEXTMETRICW::default();
        let wraps = b >= 60 && !center;
        if native || wraps {
            GetTextMetricsW(dc, &mut metrics);
        }
        let rows = b / metrics.tmHeight.max(1);
        // A single line is centred in the whole box.
        let (line, count) = if wraps && rows > 1 {
            (metrics.tmHeight, rows)
        } else {
            (b.max(1), 1)
        };
        if !native {
            SetTextColor(dc, rgb(c));
            SetBkMode(dc, 1);
        }
        let draw = |text: &str, top: i32| {
            if native {
                let height = metrics.tmHeight.max(1);
                native::submit(fynvi_core::scene::Command::Text {
                    rect: [x, top + (line - height) / 2, a, height],
                    text: text.to_owned(),
                    size,
                    argb: 0xff000000 | c,
                    bold,
                    center,
                    icon: false,
                });
                return;
            }
            let mut rect = RECT {
                left: x,
                top,
                right: x + a,
                bottom: top + line,
            };
            DrawTextW(
                dc,
                w(text).as_ptr(),
                -1,
                &mut rect,
                DT_NOPREFIX
                    | DT_END_ELLIPSIS
                    | DT_SINGLELINE
                    | DT_VCENTER
                    | if center { DT_CENTER } else { 0 },
            );
        };
        if count < 2 {
            draw(s, y);
        } else {
            let words = s.split_whitespace().collect::<Vec<_>>();
            let mut start = 0;
            for i in 0..count {
                if start == words.len() {
                    break;
                }
                let mut end = start + 1;
                if i + 1 == count {
                    end = words.len()
                } else {
                    while end < words.len() {
                        let candidate = w(&words[start..=end].join(" "));
                        let mut ext = SIZE::default();
                        GetTextExtentPoint32W(
                            dc,
                            candidate.as_ptr(),
                            candidate.len() as i32 - 1,
                            &mut ext,
                        );
                        if ext.cx > a {
                            break;
                        }
                        end += 1;
                    }
                }
                draw(&words[start..end].join(" "), y + i * line);
                start = end;
            }
        }
        SelectObject(dc, prev);
        if state != 0 {
            RestoreDC(dc, state);
        }
    }
    pub unsafe fn logo(&self, x: i32, y: i32) {
        // Three separate strokes form a compact, cinematic F mark.
        self.panel([x, y + 6, 6, 26], accent(), 6);
        self.panel(
            [x + 9, y + 6, 22, 6],
            style::mix(accent(), style::palette().4, 50),
            6,
        );
        self.panel([x + 9, y + 17, 15, 6], style::palette().4, 6);
        self.label([x + 40, y, 100, 36], "F Y N V I", 18, FG, true, false)
    }
}
#[link(name = "shlwapi")]
extern "system" {
    fn SHCreateMemStream(p: *const u8, n: u32) -> *mut std::ffi::c_void;
}
struct Logo(*mut gp::GpImage, *mut std::ffi::c_void);
impl Drop for Logo {
    fn drop(&mut self) {
        unsafe {
            gp::GdipDisposeImage(self.0);
            release_stream(self.1);
        }
    }
}
unsafe fn release_stream(stream: *mut std::ffi::c_void) {
    let table = *(stream as *const *const usize);
    let release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 =
        std::mem::transmute(*table.add(2));
    release(stream);
}
thread_local! {pub static RESIZING:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
pub struct Image(
    HBITMAP,
    i32,
    i32,
    std::cell::Cell<(HBITMAP, i32, i32, bool)>,
    Option<Logo>,
    std::cell::Cell<std::time::Instant>,
    std::cell::Cell<u64>,
    std::cell::Cell<Option<u32>>,
);
/// A new texture name for each picture, so a rescaled one is uploaded again.
fn picture_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
/// Draw with GDI+ on a transparent picture, for the graphics device to blend.
unsafe fn transparent(w: i32, h: i32, draw: impl FnOnce(*mut gp::GpGraphics)) -> Vec<u32> {
    const PREMULTIPLIED: i32 = 0xe200b;
    let mut pixels = vec![0u32; (w * h) as usize];
    let (mut bitmap, mut g) = (null_mut(), null_mut());
    if gp::GdipCreateBitmapFromScan0(
        w,
        h,
        w * 4,
        PREMULTIPLIED,
        pixels.as_mut_ptr().cast(),
        &mut bitmap,
    ) == 0
    {
        if gp::GdipGetImageGraphicsContext(bitmap as _, &mut g) == 0 {
            draw(g);
            gp::GdipDeleteGraphics(g);
        }
        gp::GdipDisposeImage(bitmap as _);
    }
    pixels
}
// SAFETY: bitmaps, GDI+ images and memory streams belong to the process, not
// to a thread, and an Image has one owner: the loader, then the interface.
unsafe impl Send for Image {}
impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
            let (cached, _, _, _) = self.3.get();
            if !cached.is_null() {
                DeleteObject(cached);
            }
        }
    }
}
impl Image {
    pub fn last_used(&self) -> std::time::Instant {
        self.5.get()
    }
    pub fn touch(&self) {
        self.5.set(std::time::Instant::now());
    }
    pub fn pixel_bytes(&self) -> u64 {
        let (_, w, h, _) = self.3.get();
        4 * (self.1 as u64 * self.2 as u64 + w as u64 * h as u64)
    }
    pub unsafe fn decode(bytes: Vec<u8>, logo: bool) -> Option<Self> {
        let stream = SHCreateMemStream(bytes.as_ptr(), bytes.len() as _);
        if stream.is_null() {
            return None;
        }
        let mut img = null_mut();
        let mut bitmap = null_mut();
        let (mut x, mut y) = (0, 0);
        if gp::GdipLoadImageFromStream(stream, &mut img) == 0 {
            gp::GdipGetImageWidth(img, &mut x);
            gp::GdipGetImageHeight(img, &mut y);
            if x > 0 && y > 0 && x <= 4096 && y <= 4096 {
                if logo {
                    return Some(Self(
                        null_mut(),
                        x as _,
                        y as _,
                        Default::default(),
                        Some(Logo(img, stream)),
                        std::cell::Cell::new(std::time::Instant::now()),
                        picture_id().into(),
                        Default::default(),
                    ));
                }
                gp::GdipCreateHBITMAPFromBitmap(img as _, &mut bitmap, 0xff171924);
            }
            gp::GdipDisposeImage(img);
        }
        release_stream(stream);
        if bitmap.is_null() {
            None
        } else {
            Some(Self(
                bitmap,
                x as _,
                y as _,
                Default::default(),
                None,
                std::cell::Cell::new(std::time::Instant::now()),
                picture_id().into(),
                Default::default(),
            ))
        }
    }
    pub unsafe fn hue(&self, dc: HDC) -> u32 {
        let m = CreateCompatibleDC(dc);
        let prev = SelectObject(m, self.0);
        let mut best = 0;
        let mut c = accent();
        for i in 1..6 {
            for j in 1..6 {
                let v = rgb(GetPixel(m, self.1 * i / 6, self.2 * j / 6));
                let [b, g, r, _] = v.to_le_bytes();
                let score = r.max(g).max(b) - r.min(g).min(b);
                if score > best {
                    best = score;
                    c = v;
                }
            }
        }
        SelectObject(m, prev);
        DeleteDC(m);
        c
    }
    /// How bright the lit parts of the left three quarters are, from 0 to 255.
    /// A few bright specks don't count. Text there needs a darker backdrop.
    pub unsafe fn glare(&self) -> u32 {
        if let Some(known) = self.7.get() {
            return known;
        }
        let m = CreateCompatibleDC(null_mut());
        let prev = SelectObject(m, self.0);
        let mut light = Vec::with_capacity(144);
        for i in 0..12 {
            for j in 0..12 {
                let c = rgb(GetPixel(
                    m,
                    self.1 * 3 * (2 * i + 1) / 96,
                    self.2 * (2 * j + 1) / 24,
                ));
                light.push(brightness(c));
            }
        }
        SelectObject(m, prev);
        DeleteDC(m);
        light.sort_unstable();
        let glare = light[136];
        self.7.set(Some(glare));
        glare
    }
    /// Scale to the drawn size ahead of the first paint, off the interface thread.
    pub unsafe fn prepare(&self, (a, b, resume): (i32, i32, bool)) {
        if self.4.is_some() || a <= 0 || b <= 0 {
            return;
        }
        let size = (scale::px(a), scale::px(b), resume);
        let screen = GetDC(null_mut());
        let d = CreateCompatibleDC(screen);
        self.scale(screen, d, size);
        DeleteDC(d);
        ReleaseDC(null_mut(), screen);
    }
    /// Replace the cached card bitmap, drawing through the spare context `d`.
    /// The size is in pixels.
    unsafe fn scale(&self, dc: HDC, d: HDC, (a, b, resume): (i32, i32, bool)) {
        let old = self.3.get().0;
        if !old.is_null() {
            DeleteObject(old);
        }
        let cache = CreateCompatibleBitmap(dc, a, b);
        self.3.set((cache, a, b, resume));
        self.6.set(picture_id());
        if cache.is_null() {
            return;
        }
        let source = CreateCompatibleDC(dc);
        let old = SelectObject(source, self.0);
        let saved = SelectObject(d, cache);
        let sw = self.1.min(self.2 * a / b);
        let sh = self.2.min(self.1 * b / a);
        SetStretchBltMode(d, HALFTONE);
        SetBrushOrgEx(d, 0, 0, null_mut());
        StretchBlt(
            d,
            0,
            0,
            a,
            b,
            source,
            (self.1 - sw) / 2,
            (self.2 - sh) * (if a > scale::px(700) { 34 } else { 50 }) / 100,
            sw,
            sh,
            SRCCOPY,
        );
        if resume {
            let fade = b * 3 / 4;
            Brush(d).wash([0, b - fade, a, fade], 0x00050911, 0xff050911, true);
            Brush(d).wash([0, b - b / 2, a, b / 2], 0x00050911, 0xf0050911, true);
            // The title sits above the dense part of the fade.
            let extra = veil(self.glare(), 105, 28, 0x050911) << 24 | 0x050911;
            if extra >> 24 > 0 {
                let top = b * 38 / 100;
                Brush(d).wash([0, b / 8, a, top - b / 8], 0x00050911, extra, true);
                Brush(d).wash([0, top, a, b - top], extra, extra, true);
            }
        }
        SelectObject(source, old);
        DeleteDC(source);
        SelectObject(d, saved);
    }
    pub unsafe fn show(&self, dc: HDC, r: Box4) {
        self.show_card(dc, r, false)
    }
    pub unsafe fn show_card(&self, dc: HDC, r: Box4, resume: bool) {
        self.show_card_alpha(dc, r, resume, 255);
    }
    /// The scaled card bitmap's pixels, top row first.
    unsafe fn scaled_pixels(&self) -> Vec<u32> {
        let (cache, w, h, _) = self.3.get();
        let mut pixels = vec![0u32; (w * h) as usize];
        let mut info = BITMAPINFO::default();
        let head = &mut info.bmiHeader;
        head.biSize = 40;
        head.biWidth = w;
        head.biHeight = -h;
        head.biPlanes = 1;
        head.biBitCount = 32;
        let dc = CardDc::acquire(null_mut());
        GetDIBits(
            dc.0,
            cache,
            0,
            h as u32,
            pixels.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        );
        pixels
    }
    unsafe fn show_native(&self, [x, y, a, b]: Box4, resume: bool, alpha: u8) {
        if a <= 0 || b <= 0 || !native::visible([x, y, a, b]) {
            return;
        }
        self.touch();
        let (_, w, h, shaded) = self.3.get();
        if let Some(logo) = &self.4 {
            let aw = a.min(self.1 * b / self.2).max(1);
            let bh = b.min(self.2 * a / self.1).max(1);
            let (pw, ph) = (scale::px(aw), scale::px(bh));
            if (w, h) != (pw, ph) {
                self.3.set((null_mut(), pw, ph, false));
                self.6.set(picture_id());
            }
            native::image(
                [x, y + (b - bh) / 2, aw, bh],
                0.,
                1.,
                (self.6.get(), (pw, ph), false),
                || {
                    transparent(pw, ph, |g| {
                        gp::GdipSetInterpolationMode(g, gp::InterpolationModeHighQualityBicubic);
                        gp::GdipDrawImageRectI(g, logo.0, 0, 0, pw, ph);
                    })
                },
            );
            return;
        }
        let near =
            (w - scale::px(a)).abs() <= 12 && (h - scale::px(b)).abs() <= 12 && shaded == resume;
        if self.3.get().0.is_null() || !near {
            self.prepare((a, b, resume));
        }
        let (cache, w, h, _) = self.3.get();
        if cache.is_null() {
            return;
        }
        native::image(
            [x, y, a, b],
            style::CARD_CORNER as f32 / 2.,
            alpha as f32 / 255.,
            (self.6.get(), (w, h), true),
            || self.scaled_pixels(),
        );
    }
    pub unsafe fn show_card_alpha(&self, dc: HDC, [x, y, a, b]: Box4, resume: bool, alpha: u8) {
        if dc.is_null() {
            self.show_native([x, y, a, b], resume, alpha);
            return;
        }
        // The cached picture has one value for each pixel, so place it in pixels.
        let s = scale::of(dc);
        let r = [x, y, a, b].map(|v| (v as f32 * s).round() as i32);
        let corner = (style::CARD_CORNER as f32 * s).round() as i32;
        scale::in_pixels(dc, || self.show_pixels(dc, r, resume, alpha, corner))
    }
    unsafe fn show_pixels(
        &self,
        dc: HDC,
        [x, y, a, b]: Box4,
        resume: bool,
        alpha: u8,
        corner: i32,
    ) {
        if !visible(dc, [x, y, a, b]) {
            return;
        }
        self.touch();
        if let Some(logo) = &self.4 {
            let mut g = null_mut();
            let aw = a.min(self.1 * b / self.2).max(1);
            let bh = b.min(self.2 * a / self.1).max(1);
            if gp::GdipCreateFromHDC(dc, &mut g) == 0 {
                gp::GdipSetInterpolationMode(g, gp::InterpolationModeHighQualityBicubic);
                gp::GdipDrawImageRectI(g, logo.0, x, y + (b - bh) / 2, aw, bh);
                gp::GdipDeleteGraphics(g);
            }
            return;
        }
        let card_dc = CardDc::acquire(dc);
        let d = card_dc.0;
        if d.is_null() {
            return;
        }
        if RESIZING.get() {
            // Preserve the high-quality cache and avoid allocating an image for every drag step.
            let saved = SaveDC(dc);
            let prev = SelectObject(d, self.0);
            let clip = CreateRoundRectRgn(x, y, x + a + 1, y + b + 1, corner, corner);
            ExtSelectClipRgn(dc, clip, RGN_AND);
            let sw = self.1.min(self.2 * a / b);
            let sh = self.2.min(self.1 * b / a);
            SetStretchBltMode(dc, COLORONCOLOR);
            StretchBlt(
                dc,
                x,
                y,
                a,
                b,
                d,
                (self.1 - sw) / 2,
                (self.2 - sh) * (if a > scale::px(700) { 34 } else { 50 }) / 100,
                sw,
                sh,
                SRCCOPY,
            );
            RestoreDC(dc, saved);
            DeleteObject(clip);
            SelectObject(d, prev);
            return;
        }
        let (_, w, h, shaded) = self.3.get();
        let near = (w - a).abs() <= 12 && (h - b).abs() <= 12 && shaded == resume;
        if self.3.get().0.is_null() || !near {
            self.scale(dc, d, (a, b, resume));
        }
        let cache = self.3.get().0;
        if cache.is_null() {
            return;
        }
        let prev = SelectObject(d, cache);
        let state = SaveDC(dc);
        let clip = CreateRoundRectRgn(x, y, x + a + 1, y + b + 1, corner, corner);
        ExtSelectClipRgn(dc, clip, RGN_AND);
        let (_, cw, ch, _) = self.3.get();
        if alpha == 255 && cw == a && ch == b {
            BitBlt(dc, x, y, a, b, d, 0, 0, SRCCOPY);
        } else {
            AlphaBlend(
                dc,
                x,
                y,
                a,
                b,
                d,
                0,
                0,
                cw,
                ch,
                BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: alpha,
                    AlphaFormat: 0,
                },
            );
        }
        RestoreDC(dc, state);
        DeleteObject(clip);
        SelectObject(d, prev);
    }
    // Procedural twilight landscape for the welcome screen.
    pub unsafe fn dusk() -> Self {
        let (sx, sy) = (1000, 1100);
        let mut pixels = vec![0u32; sx * sy];
        let mut seed = 132u32;
        for j in 0..sy {
            for i in 0..sx {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let x = i as f32 / sx as f32;
                let y = j as f32 / sy as f32;
                let d = ((x - 0.57).powi(2) + (1.1 * (y - 0.425)).powi(2)).sqrt();
                let glow = (-d * 4.).exp();
                let grain = ((seed >> 24) as f32 - 128.) / 44.;
                let mut col = [
                    16. + 135. * glow + 70. * y,
                    22. + 105. * glow + 48. * y,
                    50. + 182. * glow + 100. * y,
                ];
                if seed.is_multiple_of(1831) && y < 0.53 {
                    col = [192., 228., 252.]
                }
                if d < 0.149 {
                    col = [156. + 85. * y, 254. - 30. * y, 235. + 20. * y]
                }
                for l in 0..6 {
                    let t = l as f32;
                    let u = x * 6. + t * 1.7;
                    let ridge = 0.56 + 0.073 * t - 0.22 * (x - 0.54).abs()
                        + 0.057 * u.sin()
                        + 0.018 * (u * 3.).cos()
                        + 0.009 * (u * 8.).sin()
                        + 0.004 * (u * 25.).sin()
                        + 0.002 * (u * 59.).cos();
                    if y > ridge {
                        let light = 1. - t / 6.;
                        col = [8. + light * 70., 13. + light * 65., 28. + light * 120.];
                    }
                }
                pixels[j * sx + i] = col
                    .into_iter()
                    .fold(0, |v, c| v * 256 + (c + grain).clamp(0., 255.) as u32);
            }
        }
        let mut info = BITMAPINFO::default();
        let h = &mut info.bmiHeader;
        h.biSize = 40;
        h.biWidth = sx as _;
        h.biHeight = -(sy as i32);
        h.biPlanes = 1;
        h.biBitCount = 32;
        let dc = GetDC(null_mut());
        let b = CreateCompatibleBitmap(dc, sx as _, sy as _);
        SetDIBits(
            dc,
            b,
            0,
            sy as _,
            pixels.as_ptr() as _,
            &info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(null_mut(), dc);
        Self(
            b,
            sx as _,
            sy as _,
            Default::default(),
            None,
            std::cell::Cell::new(std::time::Instant::now()),
            picture_id().into(),
            Default::default(),
        )
    }
}
/// Icons drawn as strokes, centred on a point.
unsafe fn draw_icon(g: *mut gp::GpGraphics, (x, y): (i32, i32), code: u32, size: i32, color: u32) {
    let mut p = null_mut();
    let mut brush = null_mut();
    gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias8x8);
    gp::GdipTranslateWorldTransform(g, x as f32, y as f32, gp::MatrixOrderAppend);
    let s = size as f32 / 20.;
    gp::GdipCreatePen1(0xff000000 | color, (s * 2.).max(1.5), gp::UnitPixel, &mut p);
    gp::GdipCreateSolidFill(0xff000000 | color, &mut brush);
    gp::GdipSetPenLineCap197819(p, gp::LineCapRound, gp::LineCapRound, 0);
    gp::GdipSetPenLineJoin(p, gp::LineJoinRound);
    let line = |x: f32, y: f32, u: f32, v: f32| {
        gp::GdipDrawLine(g, p, x * s, y * s, u * s, v * s);
    };
    let arc = |x: f32, y: f32, r: f32, start: f32, sweep: f32| {
        gp::GdipDrawArc(
            g,
            p,
            (x - r) * s,
            (y - r) * s,
            2. * r * s,
            2. * r * s,
            start,
            sweep,
        );
    };
    let dot = |x: f32, y: f32, r: f32| {
        gp::GdipFillEllipse(
            g,
            brush as _,
            (x - r) * s,
            (y - r) * s,
            r * 2. * s,
            r * 2. * s,
        );
    };
    match code {
        0xe768 | 0xe735 => {
            let mut pts = [gp::PointF { X: 0., Y: 0. }; 10];
            let n = if code == 0xe768 { 3 } else { 10 };
            for (i, pt) in pts.iter_mut().take(n).enumerate() {
                let angle = i as f32 * std::f32::consts::TAU / n as f32
                    - if n == 10 {
                        std::f32::consts::FRAC_PI_2
                    } else {
                        0.
                    };
                let r = if n == 3 {
                    9.
                } else if i % 2 == 0 {
                    10.
                } else {
                    4.6
                };
                pt.X = (r * angle.cos() - if n == 3 { 1. } else { 0. }) * s;
                pt.Y = r * angle.sin() * s;
            }
            gp::GdipFillPolygon2(g, brush as _, pts.as_ptr(), n as i32);
            if n == 3 {
                gp::GdipDrawPolygon(g, p, pts.as_ptr(), 3);
            }
        }
        0xe721 => {
            arc(-2., -2., 7., 0., 360.);
            line(3., 3., 9., 9.);
        }
        0xe73e => {
            line(-8., 0., -3., 5.);
            line(-3., 5., 8., -6.);
        }
        0xe946 => {
            arc(0., 0., 9., 0., 360.);
            dot(0., -4., 1.35);
            line(0., 0., 0., 5.);
        }
        0xe8fd => {
            for y in [-6., 0., 6.] {
                dot(-8., y, 1.2);
                line(-4., y, 9., y);
            }
        }
        0xe774 => {
            arc(0., 0., 9., 0., 360.);
            line(-4., 4., -1., -1.);
            line(-1., -1., 4., -4.);
            line(4., -4., 1., 1.);
            line(1., 1., -4., 4.);
        }
        0xe713 => {
            arc(0., 0., 7., 0., 360.);
            arc(0., 0., 2.6, 0., 360.);
            for i in 0..8 {
                let (x, y) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                line(x * 7., y * 7., x * 10., y * 10.);
            }
        }
        0xe72c => {
            arc(0., 0., 8., -42., 303.);
            line(6., -5., 6., -10.);
            line(6., -5., 1., -5.);
        }
        0xe71a => {
            gp::GdipFillRectangle(g, brush as _, -7. * s, -7. * s, 14. * s, 14. * s);
        }
        0xe8bd => {
            for x in [-8., -4., 0., 4., 8.] {
                let h = if x == 0. { 9. } else { 5. };
                line(x, -h, x, h);
            }
        }
        _ => {
            let dir = if matches!(code, 0xe72a | 0xe76c) {
                1.
            } else {
                -1.
            };
            let arrow = matches!(code, 0xe72a | 0xe72b);
            let t = if arrow { 9. } else { 3. };
            if arrow {
                line(-dir * 9., 0., dir * 9., 0.);
            }
            for y in [-7., 7.] {
                line(dir * (t - 7.), y, dir * t, 0.);
            }
        }
    }
    gp::GdipDeletePen(p);
    gp::GdipDeleteBrush(brush as _);
}
impl Brush {
    pub unsafe fn glyph(&self, [x, y, a, b]: Box4, code: u32, size: i32, color: u32) {
        let drawn = matches!(
            code,
            0xe768
                | 0xe76b
                | 0xe76c
                | 0xe72a
                | 0xe72b
                | 0xe721
                | 0xe73e
                | 0xe946
                | 0xe8fd
                | 0xe774
                | 0xe713
                | 0xe72c
                | 0xe71a
                | 0xe735
                | 0xe8bd
        );
        if self.0.is_null() && drawn && native::compatible() {
            // The same strokes as the processor path, kept as a small picture.
            let half = size / 2 + 4;
            let side = 2 * half;
            let wide = scale::px(size);
            let key = 1 << 63 | (wide as u64 & 0xfff) << 40 | (code as u64) << 24 | color as u64;
            native::image(
                [x + a / 2 - half, y + b / 2 - half, side, side],
                0.,
                1.,
                (key, (scale::px(side), scale::px(side)), false),
                || {
                    let (side, half) = (scale::px(side), scale::px(half));
                    transparent(side, side, |g| {
                        draw_icon(g, (half, half), code, wide, color)
                    })
                },
            );
            return;
        }
        if self.0.is_null() {
            native::submit(fynvi_core::scene::Command::Text {
                rect: [x, y, a, b],
                text: char::from_u32(code).unwrap_or('?').to_string(),
                size,
                argb: 0xff000000 | color,
                bold: false,
                center: true,
                icon: true,
            });
            return;
        }
        if drawn {
            let mut g = null_mut();
            if gp::GdipCreateFromHDC(self.0, &mut g) == 0 {
                draw_icon(g, (x + a / 2, y + b / 2), code, size, color);
                gp::GdipDeleteGraphics(g);
                return;
            }
        }
        let f = CreateFontW(
            -size,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w("Segoe MDL2 Assets").as_ptr(),
        );
        let prev = SelectObject(self.0, f);
        SetTextColor(self.0, rgb(color));
        SetBkMode(self.0, 1);
        let mut rect = RECT {
            left: x,
            top: y,
            right: x + a,
            bottom: y + b,
        };
        DrawTextW(
            self.0,
            [code as u16, 0].as_ptr(),
            1,
            &mut rect,
            DT_SINGLELINE | DT_VCENTER | DT_CENTER,
        );
        SelectObject(self.0, prev);
        DeleteObject(f);
    }
    pub unsafe fn wash(&self, [x, y, a, b]: Box4, from: u32, to: u32, vertical: bool) {
        if self.0.is_null() {
            native::submit(fynvi_core::scene::Command::Gradient {
                rect: [x, y, a, b],
                from,
                to,
                vertical,
                round: None,
            });
            return;
        }
        if !visible(self.0, [x, y, a, b]) {
            return;
        }
        let p = gp::Point { X: x, Y: y };
        let q = gp::Point {
            X: if vertical { x } else { x + a },
            Y: if vertical { y + b } else { y },
        };
        let mut g = null_mut();
        let mut brush = null_mut();
        if gp::GdipCreateFromHDC(self.0, &mut g) == 0 {
            if gp::GdipCreateLineBrushI(&p, &q, from, to, gp::WrapModeTileFlipXY, &mut brush) == 0 {
                gp::GdipFillRectangleI(g, brush as _, x, y, a, b);
                gp::GdipDeleteBrush(brush as _);
            }
            gp::GdipDeleteGraphics(g);
        }
    }
}
impl Image {
    pub unsafe fn tile(&self, dc: HDC, [x, y, w, h]: Box4, [sx, sy, sw, sh]: Box4) {
        let mem = CreateCompatibleDC(dc);
        let old = SelectObject(mem, self.0);
        StretchBlt(dc, x, y, w, h, mem, sx, sy, sw, sh, SRCCOPY);
        SelectObject(mem, old);
        DeleteDC(mem);
    }
}
