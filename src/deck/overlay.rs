use super::*;

// Reusable child surface for the playback header and in-app picture-in-picture.
// The mpv HWND is never recreated, so moving into the dock preserves playback.
#[derive(Default)]
pub(super) struct Pane {
    window: HWND,
    surface: Option<window::Surface>,
    layered: bool,
    fallback: bool,
    pub(super) solid: bool,
    rect: Box4,
}
impl Drop for Pane {
    fn drop(&mut self) {
        unsafe {
            if !self.window.is_null() {
                DestroyWindow(self.window);
            }
        }
    }
}
impl Pane {
    pub(super) unsafe fn hide(&self) {
        if !self.window.is_null() {
            ShowWindow(self.window, SW_HIDE);
        }
    }
    pub(super) unsafe fn draw(
        &mut self,
        parent: HWND,
        rect: Box4,
        alpha: u8,
        paint: impl FnOnce(&Brush),
    ) {
        if alpha == 0 {
            self.hide();
            return;
        }
        let [x, y, a, b] = rect;
        let dc = GetDC(parent);
        let surface = self.surface.get_or_insert_with(|| window::Surface::new(dc));
        if !surface.reserve(dc, a, b) {
            ReleaseDC(parent, dc);
            return;
        }
        paint(&Brush(surface.dc));
        GdiFlush();
        // Preserve fully opaque ink over a light, transparent scrim. The
        // RGB pixels were drawn over black, so they are already premultiplied.
        if !self.fallback && !self.solid {
            for yy in 0..b {
                let edge = ((yy - b / 2).abs() as f32 / (b / 2).max(1) as f32).min(1.);
                let shade = (92. + 90. * edge * edge) as u32;
                for pixel in surface.row(yy, a) {
                    let rgb = *pixel & 0xffffff;
                    let ink = ((rgb >> 16) & 255).max((rgb >> 8) & 255).max(rgb & 255);
                    *pixel = (shade.max(ink) << 24) | rgb;
                }
            }
        }
        if self.solid {
            for yy in 0..b {
                for pixel in surface.row(yy, a) {
                    *pixel |= 0xff000000;
                }
            }
        }
        if self.window.is_null() {
            let name = w("FynviPlaybackPane");
            let inst = GetModuleHandleW(null());
            RegisterClassW(&WNDCLASSW {
                hInstance: inst,
                lpszClassName: name.as_ptr(),
                lpfnWndProc: Some(console::pane_proc),
                ..Default::default()
            });
            let create = |flags| {
                CreateWindowExW(
                    WS_EX_NOACTIVATE | flags,
                    name.as_ptr(),
                    null(),
                    WS_CHILD | WS_DISABLED | WS_CLIPSIBLINGS,
                    x,
                    y,
                    a,
                    b,
                    parent,
                    null_mut(),
                    inst,
                    null(),
                )
            };
            self.window = create(WS_EX_LAYERED);
            self.layered = !self.window.is_null();
            if self.window.is_null() {
                self.window = create(0);
            }
        }
        if !self.window.is_null() {
            SetWindowLongPtrW(self.window, GWLP_USERDATA, surface.dc as isize);
            if self.rect != rect {
                let region = CreateRoundRectRgn(0, 0, a + 1, b + 1, 12, 12);
                if SetWindowRgn(self.window, region, 0) == 0 {
                    DeleteObject(region);
                }
                self.rect = rect;
            }
            SetWindowPos(
                self.window,
                HWND_TOP,
                x,
                y,
                a,
                b,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            if self.layered && !self.fallback {
                let size = SIZE { cx: a, cy: b };
                let src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: alpha,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                if UpdateLayeredWindow(
                    self.window,
                    dc,
                    null(),
                    &size,
                    surface.dc,
                    &src,
                    0,
                    &blend,
                    ULW_ALPHA,
                ) == 0
                {
                    self.fallback = true;
                }
            }
            if self.fallback || !self.layered {
                if self.layered {
                    SetLayeredWindowAttributes(
                        self.window,
                        0,
                        (alpha as u32 * 205 / 255) as u8,
                        LWA_ALPHA,
                    );
                }
                let out = GetDC(self.window);
                BitBlt(out, 0, 0, a, b, surface.dc, 0, 0, SRCCOPY);
                ReleaseDC(self.window, out);
            }
        }
        ReleaseDC(parent, dc);
    }
}
// A separate per-pixel-alpha child window: no solid background whatsoever.
#[derive(Default)]
pub(super) struct FloatingHeader {
    window: HWND,
    surface: Option<window::Surface>,
    key: Option<(i32, String, String, bool)>,
    alpha: u8,
    fallback: bool,
}
impl Drop for FloatingHeader {
    fn drop(&mut self) {
        unsafe {
            if !self.window.is_null() {
                DestroyWindow(self.window);
            }
        }
    }
}
impl FloatingHeader {
    pub(super) unsafe fn hide(&mut self) {
        if !self.window.is_null() && GetWindowLongW(self.window, GWL_STYLE) as u32 & WS_VISIBLE != 0
        {
            ShowWindow(self.window, SW_HIDE);
        }
        self.alpha = 0;
    }
    pub(super) unsafe fn raise(&self) {
        if !self.window.is_null() && GetWindowLongW(self.window, GWL_STYLE) as u32 & WS_VISIBLE != 0
        {
            SetWindowPos(
                self.window,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
    }
    unsafe fn draw(&mut self, parent: HWND, a: i32, title: &str, sub: &str, hot: bool, alpha: u8) {
        let height = 76;
        let rect = [18, 16, a, height];
        let dc = GetDC(parent);
        let surface = self.surface.get_or_insert_with(|| window::Surface::new(dc));
        if !surface.reserve(dc, a, height) {
            ReleaseDC(parent, dc);
            return;
        }
        let changed = self
            .key
            .as_ref()
            .is_none_or(|(w, t, s, h)| *w != a || t != title || s != sub || *h != hot);
        if changed {
            paint_header(surface, a, title, sub, hot);
            self.key = Some((a, title.to_owned(), sub.to_owned(), hot));
        }
        if self.window.is_null() {
            let name = w("FynviFloatingHeader");
            let inst = GetModuleHandleW(null());
            RegisterClassW(&WNDCLASSW {
                hInstance: inst,
                lpszClassName: name.as_ptr(),
                lpfnWndProc: Some(console::pane_proc),
                ..Default::default()
            });
            self.window = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE,
                name.as_ptr(),
                null(),
                WS_CHILD | WS_DISABLED | WS_CLIPSIBLINGS,
                rect[0],
                rect[1],
                a,
                height,
                parent,
                null_mut(),
                inst,
                null(),
            );
        }
        if !self.window.is_null() {
            // The header always stays above the video and pause plate, but never takes input.
            let hidden = GetWindowLongW(self.window, GWL_STYLE) as u32 & WS_VISIBLE == 0;
            if hidden || changed {
                SetWindowPos(
                    self.window,
                    HWND_TOP,
                    rect[0],
                    rect[1],
                    a,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | if hidden { 0 } else { SWP_NOZORDER },
                );
            }
            if changed || self.alpha != alpha {
                if !self.fallback {
                    let size = SIZE { cx: a, cy: height };
                    let src = POINT { x: 0, y: 0 };
                    let blend = BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        BlendFlags: 0,
                        SourceConstantAlpha: alpha,
                        AlphaFormat: AC_SRC_ALPHA as u8,
                    };
                    if UpdateLayeredWindow(
                        self.window,
                        dc,
                        null(),
                        &size,
                        surface.dc,
                        &src,
                        0,
                        &blend,
                        ULW_ALPHA,
                    ) == 0
                    {
                        self.fallback = true;
                    }
                }
                if self.fallback {
                    // Color-key fallback preserves a transparent backdrop even on older systems.
                    SetWindowLongPtrW(self.window, GWLP_USERDATA, surface.dc as isize);
                    SetLayeredWindowAttributes(self.window, 0, alpha, LWA_COLORKEY | LWA_ALPHA);
                    let out = GetDC(self.window);
                    BitBlt(out, 0, 0, a, height, surface.dc, 0, 0, SRCCOPY);
                    ReleaseDC(self.window, out);
                }
                self.alpha = alpha;
            }
        }
        ReleaseDC(parent, dc);
    }
}
// Render the glyph and text into a monochrome mask, then add a soft, local
// shadow. The underlying video remains fully visible outside the lettering.
unsafe fn paint_header(
    surface: &mut window::Surface,
    width: i32,
    title: &str,
    sub: &str,
    hot: bool,
) {
    const H: i32 = 76;
    PatBlt(surface.dc, 0, 0, width, H, BLACKNESS);
    let d = Brush(surface.dc);
    d.glyph([6, 9, 46, 54], 0xe72b, if hot { 24 } else { 21 }, 0xffffff);
    if sub.is_empty() {
        d.label([67, 10, width - 82, 56], title, 24, 0xffffff, true, false);
    } else {
        d.label([67, 7, width - 82, 33], title, 23, 0xffffff, true, false);
        d.label([67, 39, width - 82, 28], sub, 16, 0xffffff, false, false);
    }
    GdiFlush();
    let w = width as usize;
    let h = H as usize;
    let mut mask = vec![0u32; w * h];
    for y in 0..h {
        for (x, &p) in surface.row(y as i32, width).iter().enumerate() {
            mask[y * w + x] = (((p >> 16) & 255) + ((p >> 8) & 255) + (p & 255)) / 3;
        }
    }
    // Separable 7-pixel blur. Recomputed only when the text or hovered arrow changes.
    let mut horizontal = vec![0u32; w * h];
    for y in 0..h {
        for x in 0..w {
            horizontal[y * w + x] = (x.saturating_sub(3)..=(x + 3).min(w - 1))
                .map(|i| mask[y * w + i])
                .sum::<u32>()
                / 7;
        }
    }
    for y in 0..h {
        let row = surface.row(y as i32, width);
        for x in 0..w {
            let coverage = mask[y * w + x];
            let blur = (y.saturating_sub(3)..=(y + 3).min(h - 1))
                .map(|i| horizontal[i * w + x])
                .sum::<u32>()
                / 7;
            let shadow = (blur * 2).min(210);
            let alpha = coverage + (255 - coverage) * shadow / 255;
            let ink = if !sub.is_empty() && y >= 39 && x >= 67 {
                coverage * 235 / 255
            } else {
                coverage
            };
            let tint = if hot && x < 58 { accent() } else { 0xffffff };
            let r = ink * ((tint >> 16) & 255) / 255;
            let g = ink * ((tint >> 8) & 255) / 255;
            let b = ink * (tint & 255) / 255;
            row[x] = (alpha << 24) | (r << 16) | (g << 8) | b;
        }
    }
}
#[test]
fn header_transparency() {
    unsafe {
        let dc = GetDC(null_mut());
        let mut surface = window::Surface::new(dc);
        assert!(surface.reserve(dc, 690, 76));
        paint_header(
            &mut surface,
            690,
            "Meridian Signal",
            "S07 E13   An Echo in the Static",
            false,
        );
        assert_eq!(surface.row(0, 690)[0], 0);
        assert_eq!(surface.row(70, 690)[680], 0);
        let mut transparent = 0;
        let mut ink = 0;
        let mut shadow = 0;
        for y in 0..76 {
            for &p in surface.row(y, 690).iter() {
                let alpha = p >> 24;
                if alpha == 0 {
                    transparent += 1;
                }
                if alpha > 200 && (p & 0xffffff) > 0xaaaaaa {
                    ink += 1;
                }
                if alpha > 0 && (p & 0xffffff) == 0 {
                    shadow += 1;
                }
                assert!(
                    ((p >> 16) & 255) <= alpha && ((p >> 8) & 255) <= alpha && (p & 255) <= alpha
                );
            }
        }
        assert!(transparent > 690 * 76 * 3 / 4 && ink > 100 && shadow > 100);
        // Film-independent sample showing the transparent text over light/dark artwork.
        if std::env::var_os("LUMA_PREVIEW").is_some() {
            let mut preview = window::Surface::new(dc);
            assert!(preview.reserve(dc, 820, 180));
            let d = Brush(preview.dc);
            d.panel([0, 0, 820, 180], 0x0f2333, 0);
            d.panel([185, 0, 635, 180], 0xb8b4a9, 0);
            AlphaBlend(
                preview.dc,
                18,
                16,
                690,
                76,
                surface.dc,
                0,
                0,
                690,
                76,
                BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                },
            );
            crate::check::dump(preview.dc, 820, 180, "floating-header");
        }
        ReleaseDC(null_mut(), dc);
    }
}
fn dock_geometry(a: i32, b: i32) -> Box4 {
    let width = (a * 32 / 100)
        .clamp(320, 480)
        .min(a - 36)
        .min((b - 110).max(1) * 16 / 9)
        .max(1);
    let height = (width * 9 / 16).max(1);
    [a - width - 18, b - height - 18, width, height]
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DockAction {
    Expand,
    Close,
    Back,
    Play,
    Forward,
    Mute,
    Seek,
}
struct DockLayout {
    buttons: [(Box4, DockAction); 6],
    seek: Box4,
}
impl DockLayout {
    fn new(w: i32, h: i32) -> Self {
        let center = w / 2;
        let y = h / 2;
        Self {
            buttons: [
                ([w - 92, 8, 38, 38], DockAction::Expand),
                ([w - 48, 8, 38, 38], DockAction::Close),
                ([center - 94, y - 22, 44, 44], DockAction::Back),
                ([center - 27, y - 27, 54, 54], DockAction::Play),
                ([center + 50, y - 22, 44, 44], DockAction::Forward),
                ([10, h - 51, 32, 28], DockAction::Mute),
            ],
            seek: [14, h - 21, w - 28, 17],
        }
    }
    fn hit(&self, pt: (i32, i32)) -> Option<DockAction> {
        if inside(self.seek, pt) {
            Some(DockAction::Seek)
        } else {
            self.buttons
                .iter()
                .find(|(r, _)| inside(*r, pt))
                .map(|(_, a)| *a)
        }
    }
}
#[derive(Default)]
pub(super) struct DockUi {
    grab: Option<(i32, i32)>,
    dragged: Option<(i32, i32)>,
    corner: (bool, bool),
    snap: Option<(std::time::Instant, i32, i32)>,
    last_move: Option<std::time::Instant>,
    pointer: Option<(i32, i32)>,
    pressed: Option<DockAction>,
    pressing: bool,
    seek_x: Option<i32>,
    visual: Option<DockVisual>,
}
#[derive(PartialEq, Eq)]
struct DockVisual {
    rect: Box4,
    alpha: u8,
    hot: Option<DockAction>,
    paused: bool,
    muted: bool,
    ready: bool,
    second: i64,
    duration: i64,
    seek_x: Option<i32>,
}
impl Deck {
    pub unsafe fn enter_dock(&mut self) {
        self.controls.preview.hide();
        if self.docked {
            return;
        }
        if self.controls.mini.is_some() {
            self.mini();
        }
        if self.full.is_some() {
            self.toggle();
        }
        self.docked = true;
        self.console.panel = None;
        self.controls.last_click = None;
        self.header.hide();
        for h in [self.console.glass, self.console.overlay, self.pause.layer] {
            if !h.is_null() {
                ShowWindow(h, SW_HIDE);
            }
        }
        self.dock_ui = DockUi {
            last_move: Some(std::time::Instant::now()),
            ..Default::default()
        };
        window::frame_mode(GetParent(self.host), true);
        SetFocus(GetParent(self.host));
        self.video_size = (0, 0);
    }
    pub unsafe fn leave_dock(&mut self) {
        if !self.docked {
            return;
        }
        self.docked = false;
        self.dock_controls.hide();
        if self.dock_ui.pressing && GetCapture() == GetParent(self.host) {
            ReleaseCapture();
        }
        self.dock_ui = Default::default();
        SetWindowRgn(self.host, null_mut(), 0);
        self.dock_rect = [0; 4];
        self.video_size = (0, 0);
        self.slide_phase = 1.;
        self.hidden = false;
        self.header_alpha = 255;
        self.motion();
        window::frame_mode(GetParent(self.host), false);
        SetFocus(GetParent(self.host));
    }
    pub fn pip_active(&self) -> bool {
        self.docked || self.controls.mini.is_some()
    }
    pub(super) unsafe fn reset_pip(&mut self) {
        self.dock_controls.hide();
        if self.dock_ui.pressing && GetCapture() == GetParent(self.host) {
            ReleaseCapture();
        }
        self.dock_ui = Default::default();
        SetWindowRgn(self.host, null_mut(), 0);
        self.dock_rect = [0; 4];
        self.video_size = (0, 0);
    }
    pub(super) unsafe fn start_compact_overlay(&mut self) {
        self.reset_pip();
        self.console.panel = None;
        self.controls.last_click = None;
        self.header.hide();
        for h in [self.console.glass, self.console.overlay, self.pause.layer] {
            if !h.is_null() {
                ShowWindow(h, SW_HIDE);
            }
        }
        self.dock_ui.last_move = Some(std::time::Instant::now());
    }
    pub(super) unsafe fn draw_compact(&mut self, parent: HWND, w: i32, h: i32) {
        self.place_pip(parent, [0, 0, w, h]);
    }
    pub fn dock_contains(&self, p: (i32, i32)) -> bool {
        self.pip_active() && inside(self.dock_rect, p)
    }
    pub fn dock_captured(&self) -> bool {
        self.pip_active() && self.dock_ui.pressing
    }
    fn dock_local(&self, p: (i32, i32)) -> (i32, i32) {
        (p.0 - self.dock_rect[0], p.1 - self.dock_rect[1])
    }
    pub unsafe fn dock_point(&mut self, p: (i32, i32)) {
        let local = self.dock_local(p);
        if let Some((gx, gy)) = self.dock_ui.grab {
            if self.dock_ui.dragged.is_some() || (local.0 - gx).abs() + (local.1 - gy).abs() > 5 {
                self.dock_ui.dragged = Some((p.0 - gx, p.1 - gy));
            }
        }
        if self.dock_ui.pointer != Some(local) {
            self.dock_ui.last_move = Some(std::time::Instant::now());
        }
        self.dock_ui.pointer = Some(local);
        if self.dock_ui.pressed == Some(DockAction::Seek) {
            self.dock_ui.seek_x = Some(local.0);
        }
    }
    pub unsafe fn dock_press(&mut self, p: (i32, i32)) {
        let visible = self.dock_ui.visual.as_ref().is_some_and(|v| v.alpha > 32);
        self.dock_point(p);
        self.dock_ui.pressing = true;
        if self.docked
            && DockLayout::new(self.dock_rect[2], self.dock_rect[3])
                .hit(self.dock_local(p))
                .is_none()
        {
            self.dock_ui.grab = Some(self.dock_local(p));
            self.dock_ui.snap = None;
        }
        SetCapture(GetParent(self.host));
        if visible {
            let layout = DockLayout::new(self.dock_rect[2], self.dock_rect[3]);
            self.dock_ui.pressed = layout.hit(self.dock_local(p));

            if self.dock_ui.pressed == Some(DockAction::Seek) {
                self.dock_ui.seek_x = Some(self.dock_local(p).0);
            }
        }
    }
    pub unsafe fn dock_click(&mut self, x: i32, y: i32) {
        let p = self.dock_local((x, y));
        let layout = DockLayout::new(self.dock_rect[2], self.dock_rect[3]);
        let armed = self.dock_ui.pressed.take();
        self.dock_ui.pressing = false;
        self.dock_ui.seek_x = None;
        if GetCapture() == GetParent(self.host) {
            ReleaseCapture();
        }
        self.dock_ui.grab = None;
        if let Some((left, top)) = self.dock_ui.dragged.take() {
            let mut rc = RECT::default();
            GetClientRect(GetParent(self.host), &mut rc);
            self.dock_ui.corner = (
                left * 2 + self.dock_rect[2] < rc.right,
                top * 2 + self.dock_rect[3] < rc.bottom,
            );
            self.dock_ui.snap = Some((std::time::Instant::now(), left, top));
            return;
        }
        self.dock_point((x, y));
        self.dock_ui.last_move = Some(std::time::Instant::now());
        if armed == Some(DockAction::Seek) && self.duration > 0 && self.ready {
            let f = ((p.0 - layout.seek[0]) as f64 / layout.seek[2].max(1) as f64).clamp(0., 1.);
            let _ = self
                .tx
                .send(format!("seek {} absolute", f * self.duration as f64 / 1e7));
        } else if armed == layout.hit(p) {
            match armed {
                Some(DockAction::Expand) => {
                    if self.docked {
                        self.leave_dock();
                    } else {
                        self.mini();
                    }
                }
                Some(DockAction::Close) => self.key(81),
                Some(DockAction::Play) => self.key(32),
                Some(DockAction::Back) => self.key(37),
                Some(DockAction::Forward) => self.key(39),
                Some(DockAction::Mute) => self.key(77),
                _ => {}
            }
        }
    }
    pub(crate) fn dock_bounds(&self) -> Option<Box4> {
        (self.docked && self.dock_rect[2] > 0).then_some(self.dock_rect)
    }
    pub unsafe fn tick_dock(&mut self) {
        let parent = GetParent(self.host);
        if IsIconic(parent) != 0 {
            return;
        }
        let mut pt = POINT::default();
        if self.dock_captured() && GetCapture() != parent {
            self.dock_ui.grab = None;
            self.dock_ui.dragged = None;
            self.dock_ui.pressed = None;
            self.dock_ui.pressing = false;
            self.dock_ui.seek_x = None;
        }
        if GetCursorPos(&mut pt) != 0 && ScreenToClient(parent, &mut pt) != 0 {
            if self.dock_contains((pt.x, pt.y)) || self.dock_captured() {
                self.dock_point((pt.x, pt.y));
            } else {
                self.dock_ui.pointer = None;
            }
        }
        if self.docked && (self.dock_ui.dragged.is_some() || self.dock_ui.snap.is_some()) {
            let mut rc = RECT::default();
            GetClientRect(parent, &mut rc);
            self.draw_docked(parent, rc.right, rc.bottom);
        } else {
            self.paint_dock(parent);
        }
    }
    pub unsafe fn draw_docked(&mut self, parent: HWND, a: i32, b: i32) {
        let mut r = dock_geometry(a, b);
        if self.dock_ui.corner.0 {
            r[0] = 18
        }
        if self.dock_ui.corner.1 {
            r[1] = 88
        }
        if let Some((x, y)) = self.dock_ui.dragged {
            r[0] = x;
            r[1] = y;
        } else if let Some((t, x, y)) = self.dock_ui.snap {
            let p = t.elapsed().as_secs_f32() / 0.18;
            if p >= 1. || style::reduced() {
                self.dock_ui.snap = None;
            } else {
                for (i, from) in [x, y].into_iter().enumerate() {
                    r[i] += ((from - r[i]) as f32 * (1. - p).powi(3)).round() as i32;
                }
            }
        }
        r[0] = r[0].clamp(0, (a - r[2]).max(0));
        r[1] = r[1].clamp(0, (b - r[3]).max(0));
        self.place_pip(parent, r);
    }
    unsafe fn place_pip(&mut self, parent: HWND, r: Box4) {
        if self.dock_rect != r || self.video_size == (0, 0) {
            let [x, y, w, h] = r;
            let resized = self.dock_rect[2..] != r[2..] || self.video_size == (0, 0);
            if SetWindowPos(
                self.host,
                HWND_TOP,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | if self.docked { SWP_NOCOPYBITS } else { 0 },
            ) == 0
            {
                return;
            }
            // A window region moves with its host. Replacing it mid-drag forces a background erase.
            if self.docked && resized {
                let region = CreateRoundRectRgn(0, 0, w + 1, h + 1, 18, 18);
                if SetWindowRgn(self.host, region, 1) == 0 {
                    DeleteObject(region);
                }
            }
            self.dock_rect = r;
            self.video_size = (w, h);
            self.dock_ui.visual = None;
        }
        self.paint_dock(parent);
    }
    unsafe fn paint_dock(&mut self, parent: HWND) {
        let [_, _, w, h] = self.dock_rect;
        if w < 180 || h < 100 {
            self.dock_controls.hide();
            return;
        }
        let elapsed = self
            .dock_ui
            .last_move
            .map_or(99., |t| t.elapsed().as_secs_f32());
        let alpha = if self.paused || !self.ready || self.dock_captured() {
            255
        } else if style::reduced() {
            if elapsed < 2.2 {
                255
            } else {
                0
            }
        } else {
            ((1. - ((elapsed - 2.0) / 0.28).clamp(0., 1.)) * 255.) as u8
        };
        if alpha == 0 {
            if self.dock_ui.visual.take().is_some() {
                self.dock_controls.hide();
            }
            return;
        }
        let layout = DockLayout::new(w, h);
        let hot = self.dock_ui.pointer.and_then(|p| layout.hit(p));
        let visual = DockVisual {
            rect: self.dock_rect,
            alpha,
            hot,
            paused: self.paused,
            muted: self.console.muted,
            ready: self.ready,
            second: self.pos / 10_000_000,
            duration: self.duration,
            seek_x: self.dock_ui.seek_x,
        };
        if self.dock_ui.visual.as_ref() == Some(&visual) {
            return;
        }
        let mut pane = std::mem::take(&mut self.dock_controls);
        pane.draw(parent, self.dock_rect, alpha, |d| {
            PatBlt(d.0, 0, 0, w, h, BLACKNESS);
            // Keep the seek controls directly on the video scrim, without
            // a separate glass container obscuring the bottom of the picture.
            d.label(
                [13, 8, w - 108, 22],
                &self.series_title,
                15,
                0xffffff,
                true,
                false,
            );
            if !self.episode_title.is_empty() {
                d.label(
                    [13, 30, w - 108, 17],
                    &self.episode_title,
                    12,
                    0xd5dce7,
                    false,
                    false,
                );
            }
            for (r, action) in layout.buttons {
                let hovered = hot == Some(action);
                match action {
                    DockAction::Expand | DockAction::Close => {
                        glass::optical_sheet(d, r, 38, hovered);
                        d.glyph(
                            r,
                            if action == DockAction::Close {
                                0xe711
                            } else {
                                0xe8a7
                            },
                            17,
                            0xffffff,
                        );
                    }
                    DockAction::Back => self.button(d, r, 37, hovered, false),
                    DockAction::Play => self.button(d, r, 32, hovered, false),
                    DockAction::Forward => self.button(d, r, 39, hovered, false),
                    DockAction::Mute => self.button(d, r, 77, hovered, self.console.muted),
                    _ => {}
                }
            }
            if let Some(action) = hot {
                let hint = match action {
                    DockAction::Expand => "Return to video",
                    DockAction::Close => "Close player",
                    DockAction::Back => "Back 10 seconds",
                    DockAction::Play if self.paused => "Play",
                    DockAction::Play => "Pause",
                    DockAction::Forward => "Forward 10 seconds",
                    DockAction::Mute if self.console.muted => "Unmute",
                    DockAction::Mute => "Mute",
                    DockAction::Seek => "Seek",
                };
                d.label([0, h / 2 + 29, w, 15], hint, 11, 0xffffff, true, true);
            }
            let pos = visual
                .seek_x
                .map(|x| {
                    let f =
                        ((x - layout.seek[0]) as f64 / layout.seek[2].max(1) as f64).clamp(0., 1.);
                    (self.duration as f64 * f) as i64
                })
                .unwrap_or(self.pos)
                .max(0);
            let label = if self.controls.reconnecting {
                "Reconnecting…".to_owned()
            } else if !self.ready {
                "Loading video…".to_owned()
            } else {
                format!("{} / {}", clock(pos), clock(self.duration.max(0)))
            };
            d.label([48, h - 49, w - 62, 25], &label, 12, 0xffffff, true, false);
            let [x, y, span, _] = layout.seek;
            let r = [x, y + 6, span, 4];
            d.soft_panel(r, 0xff637080, 4);
            if self.duration > 0 {
                let filled = ((pos as f64 / self.duration as f64).clamp(0., 1.) * span as f64)
                    .round() as i32;
                d.soft_panel([x, y + 6, filled, 4], 0xff000000 | accent(), 4);
                d.soft_panel([x + filled - 4, y + 3, 9, 10], 0xffffffff, 9);
            }
        });
        self.dock_controls = pane;
        self.dock_ui.visual = Some(visual);
    }
    #[cfg(test)]
    pub(crate) unsafe fn test_dock_action(&mut self, index: usize) {
        let [x, y, w, h] = self.dock_rect;
        let r = DockLayout::new(w, h).buttons[index].0;
        let p = (x + r[0] + r[2] / 2, y + r[1] + r[3] / 2);
        self.dock_press(p);
        self.dock_click(p.0, p.1);
    }
    #[cfg(test)]
    pub(crate) fn header_layer_state(&self) -> (bool, bool) {
        (!self.header.window.is_null(), self.header.fallback)
    }
    pub(super) unsafe fn draw_header(&mut self, parent: HWND, a: i32) {
        if self.header_alpha == 0 || self.controls.mini.is_some() {
            self.header.hide();
            return;
        }
        let wide = (a - 36).clamp(260, 690);
        let hot = inside([18, 16, 52, 58], self.pointer);
        self.header.draw(
            parent,
            wide,
            &self.series_title,
            &self.episode_title,
            hot,
            self.header_alpha,
        );
    }
}
#[test]
fn dock_layout() {
    for (a, b) in [(952, 598), (1440, 800), (3440, 1440)] {
        let [x, y, w, h] = dock_geometry(a, b);
        assert!(x >= 0 && y >= 78 && x + w <= a && y + h <= b);
        assert!(w >= 300 && h == w * 9 / 16);
        let l = DockLayout::new(w, h);
        for (r, action) in l.buttons {
            assert_eq!(l.hit((r[0] + r[2] / 2, r[1] + r[3] / 2)), Some(action));
        }
        assert_eq!(l.hit((w / 2, h - 12)), Some(DockAction::Seek));
        assert_eq!(l.hit((3, h / 2)), None);
    }
}

#[test]
fn dock_commands() {
    unsafe {
        let parent = CreateWindowExW(
            0,
            w("STATIC").as_ptr(),
            null(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            0,
            0,
            1000,
            650,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!parent.is_null());
        let (tx, _rx) = channel();
        let (mut deck, port) = Deck::open(
            parent,
            &json!({"Name":"Synthetic test","RunTimeTicks":1200000000u64}),
            0,
            tx,
        )
        .unwrap();
        let host = deck.host;
        deck.enter_dock();
        deck.ready = true;
        deck.duration = 1200000000;
        deck.draw_docked(parent, 990, 620);
        for (index, expected) in [
            (2, "seek -10"),
            (3, "cycle pause"),
            (4, "seek 10"),
            (5, "cycle mute"),
        ] {
            deck.test_dock_action(index);
            assert_eq!(port.commands.try_recv().unwrap(), expected);
            assert!(deck.docked);
        }
        let [x, y, width, height] = deck.dock_rect;
        deck.dock_press((x + width / 2, y + height - 12));
        deck.dock_click(x + width / 2, y + height - 12);
        let cmd = port.commands.try_recv().unwrap();
        assert!(
            cmd.starts_with("seek 60") && cmd.ends_with(" absolute"),
            "{cmd}"
        );
        deck.dock_press((x + 3, y + height / 2));
        deck.dock_click(x + 3, y + height / 2);
        assert!(deck.docked && port.commands.try_recv().is_err());
        deck.dock_ui.last_move =
            Some(std::time::Instant::now() - std::time::Duration::from_secs(4));
        deck.paint_dock(parent);
        assert!(deck.dock_ui.visual.is_none());
        deck.dock_press((x + width - 30, y + 24));
        deck.dock_click(x + width - 30, y + 24);
        assert!(port.commands.try_recv().is_err());
        deck.paint_dock(parent);
        assert!(deck.dock_ui.visual.is_some());
        deck.test_dock_action(0);
        assert!(!deck.docked && deck.host == host);
        deck.key(80);
        assert!(deck.pip_active());
        deck.draw(parent, 512, 288);
        deck.test_dock_action(0);
        assert!(!deck.pip_active() && deck.host == host);
        deck.enter_dock();
        deck.draw_docked(parent, 990, 620);
        let [x, y, _, h] = deck.dock_bounds().unwrap();
        deck.dock_press((x + 3, y + h / 2));
        deck.dock_point((73, 110 + h / 2));
        deck.draw_docked(parent, 990, 620);
        assert_eq!(deck.dock_rect[..2], [70, 110]);
        deck.dock_click(73, 110 + h / 2);
        deck.dock_ui.snap.as_mut().unwrap().0 -= std::time::Duration::from_millis(200);
        deck.draw_docked(parent, 990, 620);
        assert_eq!(deck.dock_rect[..2], [18, 88]);
        deck.test_dock_action(1);
        assert_eq!(port.commands.try_recv().unwrap(), "stop");
        deck.finish();
        DestroyWindow(parent);
    }
}
