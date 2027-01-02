use super::*;
#[derive(Default)]
pub(super) struct Pause {
    pub(super) layer: HWND,
    bitmap: Option<window::Surface>,
    phase: f32,
    alpha: u8,
    stamp: Option<std::time::Instant>,
    key: (i32, i32, i64, String, bool),
    pub logo: Option<Image>,
    pub display: String,
    pub subtitle: String,
    pub overview: String,
}
impl Drop for Pause {
    fn drop(&mut self) {
        unsafe {
            if !self.layer.is_null() {
                DestroyWindow(self.layer);
            }
        }
    }
}
impl Pause {
    pub fn step(&mut self, paused: bool) -> bool {
        let now = std::time::Instant::now();
        let dt = self
            .stamp
            .replace(now)
            .map_or(0.016, |t| now.duration_since(t).as_secs_f32())
            .min(0.06);
        let before = self.phase;
        self.phase = if style::reduced() {
            if paused {
                1.
            } else {
                0.
            }
        } else if paused {
            (before + dt / 0.32).min(1.)
        } else {
            (before - dt / 0.20).max(0.)
        };
        self.phase != before
    }
    pub unsafe fn draw(&mut self, parent: HWND, a: i32, b: i32, left: i64) {
        if self.phase <= 0. || a < 680 || b < 307 {
            if !self.layer.is_null()
                && GetWindowLongW(self.layer, GWL_STYLE) as u32 & WS_VISIBLE != 0
            {
                ShowWindow(self.layer, SW_HIDE);
            }
            return;
        }
        if self.layer.is_null() {
            let name = w("FynviPause");
            let instance = GetModuleHandleW(null());
            RegisterClassW(&WNDCLASSW {
                hInstance: instance,
                lpszClassName: name.as_ptr(),
                lpfnWndProc: Some(console::pane_proc),
                ..Default::default()
            });
            self.layer = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                name.as_ptr(),
                null(),
                WS_CHILD | WS_DISABLED | WS_CLIPSIBLINGS,
                0,
                0,
                a,
                b,
                parent,
                null_mut(),
                instance,
                null(),
            );
            if self.layer.is_null() {
                return;
            }
        }
        let end = finishes(left).unwrap_or_default();
        let key = (a, b, left / 10000000, end.clone(), self.logo.is_some());
        if self.key != key {
            let dc = GetDC(parent);
            let buf = self.bitmap.get_or_insert_with(|| window::Surface::new(dc));
            let ok = buf.reserve(dc, a, b);
            ReleaseDC(parent, dc);
            if !ok {
                return;
            }
            let d = Brush(buf.dc);
            d.wash(
                [0, 0, a, b],
                0xff000000 | style::palette().1,
                0xff000000 | style::mix(style::palette().1, accent(), 10),
                false,
            );
            let x = (a / 17).clamp(38, 205);
            let size = (b / 22).clamp(30, 72);
            let y = (b * 42 / 100 - size).max(44);
            let tw = (a * 60 / 100).min(1300);
            d.label(
                [x, y - 36, tw, 30],
                "Ⅱ     P A U S E D",
                17,
                accent(),
                true,
                false,
            );
            d.panel([x, y - 4, 54, 3], accent(), 3);
            let rect = [x, y + 4, tw, size * 2];
            if let Some(im) = &self.logo {
                im.show(d.0, rect)
            } else {
                d.label(rect, &self.display, size, FG, true, false);
            }
            let mut line = y + size * 2 + 6;
            if !self.subtitle.is_empty() {
                d.label(
                    [x, line, tw, 36],
                    &self.subtitle,
                    (size / 2).clamp(18, 28),
                    FG,
                    true,
                    false,
                );
                line += 40;
            }
            if !end.is_empty() {
                d.label(
                    [x, line, tw, 30],
                    &format!(
                        "{} min left     ·     Finishes at {end}",
                        left.saturating_add(599999999) / 600000000
                    ),
                    19,
                    accent(),
                    true,
                    false,
                );
            }
            if !self.overview.is_empty() && b >= 500 {
                d.label(
                    [x, line + 45, tw.min(720), (b - line - 155).clamp(35, 110)],
                    &self.overview,
                    18,
                    FG,
                    false,
                    false,
                );
            }
            SetWindowLongPtrW(self.layer, GWLP_USERDATA, buf.dc as isize);
            scale::place(
                self.layer,
                HWND_TOP,
                0,
                0,
                a,
                b,
                SWP_NOACTIVATE
                    | if GetWindowLongW(self.layer, GWL_STYLE) as u32 & WS_VISIBLE != 0 {
                        SWP_NOZORDER
                    } else {
                        0
                    },
            );
            InvalidateRect(self.layer, null(), 0);
            self.key = key;
        }
        let f = self.phase;
        let alpha = (183. * f * f * (3. - 2. * f)) as u8;
        if self.alpha != alpha {
            SetLayeredWindowAttributes(self.layer, 0, alpha, LWA_ALPHA);
            self.alpha = alpha;
        }
        if GetWindowLongW(self.layer, GWL_STYLE) as u32 & WS_VISIBLE == 0 {
            ShowWindow(self.layer, SW_SHOWNOACTIVATE);
        }
        UpdateWindow(self.layer);
    }
}
impl Pause {
    pub(super) fn rescaled(&mut self) {
        self.key = Default::default();
    }
}
#[test]
fn pause_fade() {
    let mut p = Pause::default();
    assert!(p.step(true));
    assert!(p.phase > 0. && p.phase < 1.);
    p.stamp = None;
    assert!(p.step(false));
    assert_eq!(p.phase, 0.);
}
