//! Windows display scaling. Every layout, hit target and pointer position is
//! in the same units as at 100%. Only this module, the drawing surfaces and the
//! render target know how many pixels such a unit covers.
use super::*;
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;

// Artwork is scaled ahead on a loader thread, so this is not a thread local.
#[cfg(not(test))]
static DPI: AtomicI32 = AtomicI32::new(96);
// Tests share one process, and each needs its own scale.
#[cfg(test)]
thread_local! { static DPI: AtomicI32 = const { AtomicI32::new(96) }; }

pub fn set(dpi: i32) {
    let dpi = dpi.clamp(96, 480);
    #[cfg(not(test))]
    DPI.store(dpi, Relaxed);
    #[cfg(test)]
    DPI.with(|d| d.store(dpi, Relaxed));
}
fn dpi() -> i32 {
    #[cfg(not(test))]
    return DPI.load(Relaxed);
    #[cfg(test)]
    DPI.with(|d| d.load(Relaxed))
}
pub unsafe fn follow(h: HWND) {
    set(GetDpiForWindow(h) as i32);
}
pub fn factor() -> f32 {
    dpi() as f32 / 96.
}
/// Pixels covered by `v` units.
pub fn px(v: i32) -> i32 {
    (v * dpi() * 2 + 96).div_euclid(192)
}
/// The unit that holds this pixel.
pub fn unit(v: i32) -> i32 {
    (v * 96).div_euclid(dpi())
}
/// The pointer position of a mouse message.
pub fn point(l: isize) -> (i32, i32) {
    (unit(l as i16 as i32), unit((l >> 16) as i16 as i32))
}
pub unsafe fn cursor(h: HWND) -> Option<(i32, i32)> {
    let mut p = POINT::default();
    (GetCursorPos(&mut p) != 0 && ScreenToClient(h, &mut p) != 0).then(|| (unit(p.x), unit(p.y)))
}
/// Like GetClientRect; a unit that is only partly visible counts.
pub unsafe fn client(h: HWND, r: &mut RECT) {
    GetClientRect(h, r);
    r.right = -unit(-r.right);
    r.bottom = -unit(-r.bottom);
}
/// Like SetWindowPos for a window inside Fynvi's own.
#[allow(clippy::too_many_arguments)]
pub unsafe fn place(
    h: HWND,
    after: HWND,
    x: i32,
    y: i32,
    a: i32,
    b: i32,
    flags: SET_WINDOW_POS_FLAGS,
) -> i32 {
    SetWindowPos(h, after, px(x), px(y), px(a), px(b), flags)
}
/// Let `dc` take units. Surfaces and the window itself go through this.
pub unsafe fn prepare(dc: HDC) {
    if factor() != 1. || GetGraphicsMode(dc) == GM_ADVANCED {
        SetGraphicsMode(dc, GM_ADVANCED);
        transform(dc, factor());
    }
}
unsafe fn transform(dc: HDC, s: f32) {
    SetWorldTransform(
        dc,
        &XFORM {
            eM11: s,
            eM22: s,
            ..Default::default()
        },
    );
}
/// How many pixels a unit of `dc` covers: 1 for a plain bitmap.
pub unsafe fn of(dc: HDC) -> f32 {
    let mut t = XFORM::default();
    if GetGraphicsMode(dc) == GM_ADVANCED && GetWorldTransform(dc, &mut t) != 0 {
        t.eM11
    } else {
        1.
    }
}
/// Run `draw` with `dc` taking pixels, whatever it took before.
pub unsafe fn in_pixels<T>(dc: HDC, draw: impl FnOnce() -> T) -> T {
    if of(dc) == 1. {
        return draw();
    }
    let saved = SaveDC(dc);
    transform(dc, 1.);
    let out = draw();
    RestoreDC(dc, saved);
    out
}
/// Like BitBlt between two scaled surfaces: pixel for pixel, never stretched.
#[allow(clippy::too_many_arguments)]
pub unsafe fn blit(
    to: HDC,
    x: i32,
    y: i32,
    a: i32,
    b: i32,
    from: HDC,
    sx: i32,
    sy: i32,
    mode: ROP_CODE,
) -> i32 {
    let (l, t) = (px(x), px(y));
    let (a, b) = (px(x + a) - l, px(y + b) - t);
    in_pixels(to, || {
        in_pixels(from, || BitBlt(to, l, t, a, b, from, px(sx), px(sy), mode))
    })
}
/// Like CreateRoundRectRgn for the clip of `dc`, which Windows keeps in pixels.
pub unsafe fn round_region(dc: HDC, [x, y, a, b]: Box4, corner: i32) -> HRGN {
    let s = of(dc);
    let p = |v: i32| (v as f32 * s).round() as i32;
    let c = p(corner);
    if corner >= a.min(b) {
        CreateEllipticRgn(p(x), p(y), p(x + a), p(y + b))
    } else {
        CreateRoundRectRgn(p(x), p(y), p(x + a) + 1, p(y + b) + 1, c, c)
    }
}
/// The rounded outline of a window of `a` by `b` units.
pub unsafe fn window_region(a: i32, b: i32, corner: i32) -> HRGN {
    CreateRoundRectRgn(0, 0, px(a) + 1, px(b) + 1, px(corner), px(corner))
}
/// Like UpdateLayeredWindow for a surface of `a` by `b` units.
pub unsafe fn layer(h: HWND, mem: HDC, (a, b): (i32, i32), blend: &BLENDFUNCTION) -> bool {
    in_pixels(mem, || {
        UpdateLayeredWindow(
            h,
            null_mut(),
            null(),
            &SIZE {
                cx: px(a),
                cy: px(b),
            },
            mem,
            &POINT::default(),
            0,
            blend,
            ULW_ALPHA,
        ) != 0
    })
}

#[test]
fn units_and_pixels() {
    for dpi in [96, 120, 144, 168, 192, 288] {
        set(dpi);
        for v in [0, 1, 7, 640, 1181, 2195] {
            assert!((v..=v + 1).contains(&-unit(-px(v))) || v == -unit(-px(v)) + 1);
            assert!(px(v) <= px(v + 1));
        }
        assert_eq!(
            point(((px(74) as isize) << 16) | px(952) as isize).1 / 2,
            37
        );
    }
    set(96);
    assert_eq!((px(1180), unit(1180), unit(-3)), (1180, 1180, -3));
    assert_eq!(point((74 << 16) | 952), (952, 74));
}
