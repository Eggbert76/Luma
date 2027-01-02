use super::*;
use std::cell::RefCell;
use style::{mix, opaque, palette};

#[derive(Default)]
struct Cache {
    small: Option<window::Surface>,
    source: Vec<u32>,
}
thread_local! {static CACHE: RefCell<Cache> = RefCell::new(Cache::default());}

// Separable five-tap binomial filter on the reduced backdrop. Clamp the
// samples at the control boundary to avoid bleeding neighbouring labels.
fn filter(src: &[u32], stride: usize, center: usize, len: usize) -> u32 {
    let mut rb = 0;
    let mut g = 0;
    for (i, weight) in [1, 4, 6, 4, 1].into_iter().enumerate() {
        let c = src[(center + i).saturating_sub(2).min(len - 1) * stride];
        rb += (c & 0xff00ff) * weight;
        g += (c & 0xff00) * weight;
    }
    ((rb >> 4) & 0xff00ff) | ((g >> 4) & 0xff00)
}

unsafe fn blur(d: &Brush, [x, y, w, h]: Box4, corner: i32) -> bool {
    if d.0.is_null()
        || opaque()
        || RESIZING.get()
        || w < 16
        || h < 16
        || w > 1000
        || h > 860
        || x < 0
        || y < 0
    {
        return false;
    }
    CACHE.with(|slot| {
        let Ok(mut cache) = slot.try_borrow_mut() else {
            return false;
        };
        let Cache { small, source, .. } = &mut *cache;
        let surface = small.get_or_insert_with(|| window::Surface::new(d.0));
        let (sw, sh) = ((w / 6).max(4), (h / 6).max(4));
        if !surface.reserve(d.0, sw, sh) {
            return false;
        }
        SetStretchBltMode(surface.dc, HALFTONE);
        SetBrushOrgEx(surface.dc, 0, 0, null_mut());
        if StretchBlt(surface.dc, 0, 0, sw, sh, d.0, x, y, w, h, SRCCOPY) == 0 {
            return false;
        }
        GdiFlush();
        let (a, b) = (sw as usize, sh as usize);
        source.resize(a * b, 0);
        for j in 0..b {
            let row = surface.row(j as i32, sw);
            for i in 0..a {
                source[j * a + i] = filter(row, 1, i, a);
            }
        }
        for j in 0..b {
            for (i, p) in surface.row(j as i32, sw).iter_mut().enumerate() {
                *p = filter(&source[i..], a, j, b);
            }
        }
        let saved = SaveDC(d.0);
        if saved == 0 {
            return false;
        }
        let clip = CreateRoundRectRgn(x, y, x + w + 1, y + h + 1, corner, corner);
        let mut ok = false;
        if !clip.is_null() {
            if ExtSelectClipRgn(d.0, clip, RGN_AND) != 0 {
                SetStretchBltMode(d.0, HALFTONE);
                SetBrushOrgEx(d.0, 0, 0, null_mut());
                ok = StretchBlt(d.0, x, y, w, h, surface.dc, 0, 0, sw, sh, SRCCOPY) != 0;
            }
            DeleteObject(clip);
        }
        RestoreDC(d.0, saved);
        ok
    })
}

pub(crate) unsafe fn gradient(d: &Brush, r: Box4, c: i32, from: u32, to: u32) {
    if d.0.is_null() {
        native::submit(fynvi_core::scene::Command::Glass {
            rect: r,
            radius: c as f32 / 2.,
            from,
            to,
        });
        return;
    }
    let [x, y, w, h] = r;
    let mut g = null_mut();
    let mut brush = null_mut();
    let mut path = null_mut();
    if gp::GdipCreateFromHDC(d.0, &mut g) != 0 {
        d.soft_panel(r, from, c);
        return;
    }
    gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias8x8);
    gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHalf);
    let start = gp::Point { X: x, Y: y };
    let end = gp::Point { X: x, Y: y + h };
    if gp::GdipCreateLineBrushI(&start, &end, from, to, gp::WrapModeTileFlipXY, &mut brush) == 0 {
        if w == h && c >= w {
            gp::GdipFillEllipseI(g, brush as _, x, y, w, h);
        } else if gp::GdipCreatePath(gp::FillModeWinding, &mut path) == 0 {
            let c = c.clamp(1, w.min(h));
            for (px, py, angle) in [
                (x, y, 180.),
                (x + w - c, y, 270.),
                (x + w - c, y + h - c, 0.),
                (x, y + h - c, 90.),
            ] {
                gp::GdipAddPathArc(path, px as f32, py as f32, c as f32, c as f32, angle, 90.);
            }
            gp::GdipClosePathFigure(path);
            gp::GdipFillPath(g, brush as _, path);
            gp::GdipDeletePath(path);
        }
        gp::GdipDeleteBrush(brush as _);
    }
    gp::GdipDeleteGraphics(g);
}
/// Shared material roles. Optical refracts; frost blurs the application backdrop.
/// Native Direct2D and detached video sheets use the same palette with a
/// denser fallback; they never attempt to read a black/offscreen video buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Optical,
    Frosted,
    Matte,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Recipe {
    base: u32,
    edge_top: u32,
    edge_bottom: u32,
    fill_top: u32,
    fill_bottom: u32,
    solid: bool,
}

pub fn matte_colour(raised: bool, hot: bool) -> u32 {
    let (_, bg, surface, _, _) = palette();
    let base = mix(bg, surface, if raised { 72 } else { 12 });
    if hot {
        mix(base, accent(), 9)
    } else {
        base
    }
}

fn recipe(kind: Material, hot: bool, sampled: bool, reduced: bool) -> Recipe {
    let (_, bg, surface, _, _) = palette();
    if reduced || kind == Material::Matte {
        let base = matte_colour(true, hot);
        let edge = 0xff000000 | mix(base, FG, if hot { 15 } else { 8 });
        let fill = 0xff000000 | base;
        return Recipe {
            base,
            edge_top: edge,
            edge_bottom: edge,
            fill_top: fill,
            fill_bottom: fill,
            solid: true,
        };
    }
    let optical = kind == Material::Optical;
    let base = mix(
        mix(bg, surface, if optical { 69 } else { 86 }),
        accent(),
        if hot { 8 } else { 1 },
    );
    let (rim_top, rim_bottom, top_alpha, bottom_alpha, sheen) = if optical {
        (
            if hot { 112 } else { 69 },
            21,
            177,
            197,
            if hot { 13 } else { 5 },
        )
    } else if sampled {
        (if hot { 64 } else { 43 }, 18, 229, 244, 3)
    } else {
        // Readable over arbitrary art even without backdrop sampling.
        (if hot { 64 } else { 43 }, 18, 244, 252, 3)
    };
    Recipe {
        base,
        edge_top: rim_top << 24 | 0xffffff,
        edge_bottom: rim_bottom << 24 | 0xffffff,
        fill_top: top_alpha << 24 | mix(base, FG, sheen),
        fill_bottom: bottom_alpha << 24 | base,
        solid: false,
    }
}

unsafe fn draw_material(d: &Brush, r: Box4, corner: i32, hot: bool, kind: Material, sample: bool) {
    let [x, y, w, h] = r;
    if w < 5 || h < 5 {
        return;
    }
    let c = corner.clamp(4, w.min(h));
    let sampled = kind == Material::Frosted && sample && !opaque() && blur(d, r, c);
    let p = recipe(kind, hot, sampled, opaque());
    let inner = [x + 1, y + 1, w - 2, h - 2];
    if p.solid {
        d.soft_panel(r, p.edge_top, c);
        d.soft_panel(inner, p.fill_top, c - 2);
    } else {
        gradient(d, r, c, p.edge_top, p.edge_bottom);
        gradient(d, inner, c - 2, p.fill_top, p.fill_bottom);
    }
}

/// Restrained, anti-aliased glass for small controls, without CPU refraction.
pub unsafe fn optical(d: &Brush, r: Box4, c: i32, hot: bool) {
    draw_material(d, r, c, hot, Material::Optical, false)
}
/// Detached video windows have no usable app backdrop in their layer.
pub unsafe fn optical_sheet(d: &Brush, r: Box4, c: i32, hot: bool) {
    draw_material(d, r, c, hot, Material::Optical, false)
}
/// Dense glass with real, bounded blur over an already-painted application image.
pub unsafe fn frosted(d: &Brush, r: Box4, c: i32) {
    draw_material(d, r, c, false, Material::Frosted, true)
}
/// Video uses a separate HWND: a dense material rather than a bogus blur of black.
pub unsafe fn frosted_sheet(d: &Brush, r: Box4, c: i32) {
    draw_material(d, r, c, false, Material::Frosted, false)
}
/// Solid, low-sheen content surfaces; never samples or depends on artwork.
pub unsafe fn matte(d: &Brush, r: Box4, c: i32, hot: bool) {
    draw_material(d, r, c, hot, Material::Matte, false)
}
pub unsafe fn matte_canvas(d: &Brush, r: Box4, raised: bool) {
    d.panel(r, matte_colour(raised, false), 0);
}
/// Shared optical material opacity for the composited video control layer.
/// Keep small type readable; ink receives additional coverage in the compositor.
pub fn optical_video_alpha(y: i32, height: i32) -> u32 {
    if opaque() {
        255
    } else {
        164 + 46 * y.clamp(0, height.max(1)) as u32 / height.max(1) as u32
    }
}

#[test]
fn native_glass_respects_transparency_preference() {
    for opaque in [true, false] {
        style::apply(&json!({"opaque":opaque}));
        let scene = native::record(180, 80, || unsafe {
            frosted(&Brush::native(), [5, 5, 140, 42], 42);
        });
        assert_eq!(scene.commands.len(), 2);
        for command in scene.commands {
            match command {
                fynvi_core::scene::Command::Fill { argb, .. } => {
                    assert!(opaque && argb >> 24 == 255)
                }
                fynvi_core::scene::Command::Glass { from, to, .. } => {
                    assert!(!opaque && from != to)
                }
                _ => panic!("Unexpected material command"),
            }
        }
    }
}
#[test]
fn blur_keeps_flat_colour_and_softens_edges() {
    let a = [0xff9933; 5];
    for i in 0..5 {
        assert_eq!(filter(&a, 1, i, 5), a[i]);
    }
    let a = [0, 0, 0xffffff, 0, 0];
    assert_eq!(filter(&a, 1, 2, 5), 0x5f5f5f);
    assert_eq!(filter(&a, 1, 1, 5), filter(&a, 1, 3, 5));
    assert!(filter(&a, 1, 1, 5) > filter(&a, 1, 0, 5));
}

// Verify distinction and safe fallback at the render-command level across every theme.
#[test]
fn refinement_restores_quiet_glass_edges() {
    style::apply(&json!({}));
    let normal = recipe(Material::Optical, false, false, false);
    assert!(
        normal.edge_top >> 24 <= 80,
        "resting controls must not have a bright optical outline"
    );
}

#[test]
fn material_roles_are_distinct_and_opaque_is_solid() {
    use fynvi_core::scene::Command;
    for theme in 0..style::LOOKS.len() {
        for reduced in [false, true] {
            style::apply(&json!({"theme":theme,"opaque":reduced}));
            let optical = recipe(Material::Optical, false, false, reduced);
            let frost = recipe(Material::Frosted, false, true, reduced);
            let fallback = recipe(Material::Frosted, false, false, reduced);
            let matte = recipe(Material::Matte, false, false, reduced);
            if !reduced {
                assert!(optical.fill_top >> 24 < frost.fill_top >> 24);
                assert!(fallback.fill_top >> 24 >= frost.fill_top >> 24);
                assert!(optical.edge_top >> 24 > frost.edge_top >> 24);
                assert_ne!(optical, frost);
                assert!(matte.solid);
                assert!(optical_video_alpha(0, 98) < optical_video_alpha(97, 98));
            } else {
                assert_eq!(optical, matte);
                assert_eq!(frost, matte);
                assert_eq!(optical_video_alpha(0, 98), 255);
            }
            let scene = native::record(360, 200, || unsafe {
                let d = &Brush::native();
                optical_surface_for_test(d);
            });
            assert_eq!(scene.commands.len(), 7);
            assert!(scene.balanced());
            for (i, cmd) in scene.commands.iter().enumerate() {
                match cmd {
                    Command::Fill { argb, .. } => assert_eq!(argb >> 24, 255),
                    Command::Glass { from, to, .. } => {
                        assert!(!reduced && i < 4);
                        assert_ne!(from, to);
                    }
                    _ => panic!("Unexpected material command"),
                }
            }
        }
    }
    style::apply(&json!({}));
}

#[cfg(test)]
unsafe fn optical_surface_for_test(d: &Brush) {
    optical(d, [10, 10, 100, 40], 40, false);
    frosted(d, [120, 10, 100, 120], 28);
    matte(d, [230, 10, 100, 120], 24, false);
    matte_canvas(d, [10, 160, 320, 36], false);
}

#[test]
fn material_pixel_fixture() {
    unsafe {
        let mut token = 0;
        let input = gp::GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        gp::GdiplusStartup(&mut token, &input, null_mut());
        let dc = GetDC(null_mut());
        let mut canvas = window::Surface::new(dc);
        assert!(canvas.reserve(dc, 720, 320));
        for theme in 0..style::LOOKS.len() {
            for reduced in [false, true] {
                style::apply(&json!({"theme":theme,"opaque":reduced}));
                let d = Brush(canvas.dc);
                d.panel([0, 0, 720, 320], 0x111827, 0);
                // Same high-contrast original pattern under each of the three roles.
                for x in (0..720).step_by(24) {
                    d.panel([x, 0, 12, 320], 0xeeeeee, 0);
                }
                for (i, kind) in [Material::Optical, Material::Frosted, Material::Matte]
                    .into_iter()
                    .enumerate()
                {
                    let x = 20 + i as i32 * 236;
                    draw_material(&d, [x, 60, 208, 156], 28, false, kind, true);
                    d.label(
                        [x + 8, 90, 192, 36],
                        ["Optical glass", "Frosted surface", "Matte surface"][i],
                        19,
                        FG,
                        true,
                        true,
                    );
                    d.label(
                        [x + 12, 132, 184, 24],
                        "Readable secondary text",
                        14,
                        DIM,
                        false,
                        true,
                    );
                }
                GdiFlush();
                // Matte never depends on the black/white pixel pattern.
                let row = canvas.row(185, 720);
                assert_eq!(row[525] & 0xffffff, row[540] & 0xffffff);
                if std::env::var_os("LUMA_PREVIEW").is_some() {
                    crate::check::dump(
                        canvas.dc,
                        720,
                        320,
                        &format!("materials-{theme}-{reduced}-"),
                    );
                }
            }
        }
        style::apply(&json!({}));
        drop(canvas);
        ReleaseDC(null_mut(), dc);
        gp::GdiplusShutdown(token);
    }
}
