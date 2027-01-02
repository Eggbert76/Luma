//! Direct2D/DirectWrite implementation of the portable scene. Vectors, text and
//! artwork go straight to the render target. Screens that are still drawn by
//! the processor are shown through the same target with `display`.
use super::*;
use fynvi_core::scene::{Command, Rect, Scene};
use std::{cell::RefCell, collections::HashMap};
use windows::{
    core::{w as wide, Interface, Result},
    Win32::{
        Foundation::{E_FAIL, HWND as Handle},
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
    },
};

/// Textures kept after a frame, beyond the ones that frame drew.
const TEXTURE_BUDGET: u64 = 96 * 1024 * 1024;

struct Texture {
    bitmap: ID2D1Bitmap,
    brush: ID2D1BitmapBrush,
    size: (i32, i32),
    used: u64,
}
/// Artwork on the graphics device. Recording uploads what the device lacks, so
/// a scene only carries texture names.
#[derive(Default)]
struct Textures {
    target: Option<ID2D1RenderTarget>,
    held: HashMap<u64, Texture>,
    bytes: u64,
    frame: u64,
}
impl Textures {
    unsafe fn upload(&mut self, key: u64, size: (i32, i32), opaque: bool, pixels: &[u32]) {
        let Some(target) = self.target.as_ref() else {
            return;
        };
        if size.0 <= 0 || size.1 <= 0 || pixels.len() < size.0 as usize * size.1 as usize {
            return;
        }
        let bitmap = bitmap(target, size, opaque, Some(pixels));
        let brush = bitmap
            .as_ref()
            .ok()
            .and_then(|b| target.CreateBitmapBrush(b, None, None).ok());
        if let (Ok(bitmap), Some(brush)) = (bitmap, brush) {
            self.bytes += bytes(size);
            let used = self.frame;
            self.held.insert(
                key,
                Texture {
                    bitmap,
                    brush,
                    size,
                    used,
                },
            );
        }
    }
    fn trim(&mut self) {
        if self.bytes > TEXTURE_BUDGET {
            let mut cold: Vec<_> = self
                .held
                .iter()
                .filter(|(_, t)| t.used < self.frame)
                .map(|(k, t)| (t.used, *k))
                .collect();
            cold.sort_unstable();
            for (_, key) in cold {
                if self.bytes <= TEXTURE_BUDGET {
                    break;
                }
                let gone = self.held.remove(&key).unwrap();
                self.bytes -= bytes(gone.size);
            }
        }
        self.frame += 1;
    }
}
fn bytes((w, h): (i32, i32)) -> u64 {
    w as u64 * h as u64 * 4
}
unsafe fn bitmap(
    target: &ID2D1RenderTarget,
    (w, h): (i32, i32),
    opaque: bool,
    pixels: Option<&[u32]>,
) -> Result<ID2D1Bitmap> {
    target.CreateBitmap(
        D2D_SIZE_U {
            width: w as u32,
            height: h as u32,
        },
        pixels.map(|p| p.as_ptr().cast()),
        w as u32 * 4,
        &D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: if opaque {
                    D2D1_ALPHA_MODE_IGNORE
                } else {
                    D2D1_ALPHA_MODE_PREMULTIPLIED
                },
            },
            dpiX: 96.,
            dpiY: 96.,
        },
    )
}

thread_local! {
    static RECORDING: RefCell<Option<Scene>> = const { RefCell::new(None) };
    static TEXTURES: RefCell<Textures> = RefCell::default();
}
pub fn record(width: i32, height: i32, draw: impl FnOnce()) -> Scene {
    record_scene(Scene::new(width, height), draw)
}
/// Record a browsing page, which must keep the processor path's text and icons.
pub fn record_compatible(width: i32, height: i32, draw: impl FnOnce()) -> Scene {
    let mut scene = Scene::new(width, height);
    scene.compatible = true;
    record_scene(scene, draw)
}
fn record_scene(scene: Scene, draw: impl FnOnce()) -> Scene {
    RECORDING.with(|slot| {
        assert!(slot.borrow().is_none());
        *slot.borrow_mut() = Some(scene);
    });
    // Clear the recorder even if a layout panics while unwinding.
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            RECORDING.with(|s| {
                s.borrow_mut().take();
            });
        }
    }
    let reset = Reset;
    draw();
    let scene = RECORDING.with(|slot| slot.borrow_mut().take().unwrap());
    drop(reset);
    scene
}
fn recording<T>(f: impl FnOnce(&mut Scene) -> T) -> T {
    RECORDING.with(|s| {
        f(s.borrow_mut()
            .as_mut()
            .expect("native drawing outside a scene"))
    })
}
pub fn submit(cmd: Command) {
    recording(|s| s.push(cmd));
}
pub fn visible(rect: Rect) -> bool {
    recording(|s| s.visible(rect))
}
pub fn compatible() -> bool {
    recording(|s| s.compatible)
}
/// Draw `texture` into `rect`, asking for its pixels only if the device lacks
/// them. A failed upload makes `draw` fail, which selects the processor path.
pub unsafe fn image(
    rect: Rect,
    radius: f32,
    opacity: f32,
    (texture, size, opaque): (u64, (i32, i32), bool),
    pixels: impl FnOnce() -> Vec<u32>,
) {
    TEXTURES.with(|t| {
        let mut t = t.borrow_mut();
        if t.target.is_some() && !t.held.contains_key(&texture) {
            t.upload(texture, size, opaque, &pixels());
        }
    });
    submit(Command::Image {
        rect,
        radius,
        opacity,
        texture,
    });
}

/// Edges lie on whole pixels at any scaling, as they do on the processor path.
fn rect([x, y, w, h]: Rect) -> D2D_RECT_F {
    let snap = |v: i32| scale::px(v) as f32 / scale::factor();
    D2D_RECT_F {
        left: snap(x),
        top: snap(y),
        right: snap(x + w),
        bottom: snap(y + h),
    }
}
fn color(argb: u32) -> D2D1_COLOR_F {
    let channel = |shift| ((argb >> shift) & 255u32) as f32 / 255.;
    D2D1_COLOR_F {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: channel(24),
    }
}

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
struct FontKey {
    size: i32,
    bold: bool,
    center: bool,
    icon: bool,
    wrap: bool,
    compatible: bool,
}

fn properties(kind: D2D1_RENDER_TARGET_TYPE) -> D2D1_RENDER_TARGET_PROPERTIES {
    D2D1_RENDER_TARGET_PROPERTIES {
        r#type: kind,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        },
        // Scenes are in units; the target turns them into pixels.
        dpiX: 96. * scale::factor(),
        dpiY: 96. * scale::factor(),
        ..Default::default()
    }
}

pub struct NativeRenderer {
    target: ID2D1RenderTarget,
    window: Option<ID2D1HwndRenderTarget>,
    frame: Option<ID2D1Bitmap>,
    dwrite: IDWriteFactory,
    brush: ID2D1SolidColorBrush,
    fonts: HashMap<FontKey, IDWriteTextFormat>,
    lines: HashMap<(String, FontKey, i32), (IDWriteTextLayout, i32)>,
    size: (i32, i32),
}
impl Drop for NativeRenderer {
    fn drop(&mut self) {
        // A replacement renderer may already have installed its own.
        TEXTURES.with(|t| {
            let mut t = t.borrow_mut();
            if t.target.as_ref() == Some(&self.target) {
                *t = Textures::default();
            }
        });
    }
}
impl NativeRenderer {
    pub unsafe fn new(h: HWND, size: (i32, i32)) -> Result<Self> {
        let target = Self::create(h, size, D2D1_RENDER_TARGET_TYPE_HARDWARE);
        // Test machines may have no graphics card.
        #[cfg(test)]
        let target = target.or_else(|_| Self::create(h, size, D2D1_RENDER_TARGET_TYPE_SOFTWARE));
        target
    }
    /// Make the next draw fail as it does when the graphics device is lost.
    #[cfg(test)]
    pub fn lose_device(&mut self) {
        self.window = None;
        self.size = (0, 0);
    }
    unsafe fn create(h: HWND, size: (i32, i32), kind: D2D1_RENDER_TARGET_TYPE) -> Result<Self> {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let window = factory.CreateHwndRenderTarget(
            &properties(kind),
            &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: Handle(h),
                pixelSize: D2D_SIZE_U {
                    width: size.0 as u32,
                    height: size.1 as u32,
                },
                // The UI clock schedules submissions; don't block a second
                // time in EndDraw waiting for a refresh. DWM composites them.
                presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
            },
        )?;
        Self::with_target(window.cast()?, Some(window), size)
    }
    /// Draw into a memory bitmap, so tests can read the result.
    #[cfg(test)]
    pub unsafe fn to_memory(dc: HDC, size: (i32, i32)) -> Result<Self> {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let target = factory.CreateDCRenderTarget(&properties(D2D1_RENDER_TARGET_TYPE_DEFAULT))?;
        let bounds = windows::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: size.0,
            bottom: size.1,
        };
        target.BindDC(windows::Win32::Graphics::Gdi::HDC(dc), &bounds)?;
        Self::with_target(target.cast()?, None, size)
    }
    unsafe fn with_target(
        target: ID2D1RenderTarget,
        window: Option<ID2D1HwndRenderTarget>,
        size: (i32, i32),
    ) -> Result<Self> {
        let brush = target.CreateSolidColorBrush(&color(0xffffffff), None)?;
        let dwrite = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        TEXTURES.set(Textures {
            target: Some(target.clone()),
            ..Default::default()
        });
        Ok(Self {
            target,
            window,
            frame: None,
            dwrite,
            brush,
            fonts: HashMap::new(),
            lines: HashMap::new(),
            size,
        })
    }
    unsafe fn resize(&mut self, size: (i32, i32)) -> bool {
        if size != self.size {
            let pixels = D2D_SIZE_U {
                width: size.0 as u32,
                height: size.1 as u32,
            };
            if !self
                .window
                .as_ref()
                .is_some_and(|w| w.Resize(&pixels).is_ok())
            {
                return false;
            }
            self.size = size;
            self.frame = None;
        }
        true
    }
    /// Show a frame drawn by the processor. `rows` is how much of it changed.
    pub unsafe fn display(
        &mut self,
        size: (i32, i32),
        bits: *mut std::ffi::c_void,
        pitch: u32,
        mut rows: i32,
    ) -> bool {
        if !self.resize(size) {
            return false;
        }
        if self.frame.is_none() {
            self.frame = bitmap(&self.target, size, true, None).ok();
            rows = size.1;
        }
        let Some(frame) = &self.frame else {
            return false;
        };
        if rows > 0 {
            GdiFlush();
            let rect = D2D_RECT_U {
                left: 0,
                top: 0,
                right: size.0 as u32,
                bottom: rows.clamp(1, size.1) as u32,
            };
            if frame.CopyFromMemory(Some(&rect), bits, pitch).is_err() {
                return false;
            }
        }
        self.target.BeginDraw();
        // The frame is in pixels already, so it fills the target exactly.
        let s = scale::factor();
        let full = D2D_RECT_F {
            left: 0.,
            top: 0.,
            right: size.0 as f32 / s,
            bottom: size.1 as f32 / s,
        };
        self.target.DrawBitmap(
            frame,
            Some(&full),
            1.,
            D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            None,
        );
        self.target.EndDraw(None, None).is_ok()
    }
    unsafe fn font(&mut self, key: FontKey) -> Result<IDWriteTextFormat> {
        if let Some(font) = self.fonts.get(&key) {
            return Ok(font.clone());
        }
        if self.fonts.len() >= 96 {
            self.fonts.clear();
        }
        let family = if key.icon {
            wide!("Segoe MDL2 Assets")
        } else {
            wide!("Segoe UI")
        };
        let font = self.dwrite.CreateTextFormat(
            family,
            None,
            DWRITE_FONT_WEIGHT(match crate::paint::text_weight(key.size, key.bold) {
                600 if key.compatible && !crate::paint::real_semibold() => 400,
                weight => weight,
            }),
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            key.size.max(1) as f32,
            wide!("en-gb"),
        )?;
        font.SetTextAlignment(if key.center {
            DWRITE_TEXT_ALIGNMENT_CENTER
        } else {
            DWRITE_TEXT_ALIGNMENT_LEADING
        })?;
        font.SetParagraphAlignment(if key.wrap || key.compatible && !key.icon {
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR
        } else {
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER
        })?;
        font.SetWordWrapping(if key.wrap {
            DWRITE_WORD_WRAPPING_WRAP
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        })?;
        if !key.icon {
            let sign = self.dwrite.CreateEllipsisTrimmingSign(&font)?;
            font.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                },
                &sign,
            )?;
        }
        self.fonts.insert(key, font.clone());
        Ok(font)
    }
    /// GDI finds no semibold in the Segoe UI family, so it thickens the regular
    /// weight: each letter is a pixel wider and is smeared by that pixel.
    fn thickened(key: FontKey) -> bool {
        !crate::paint::real_semibold()
            && key.compatible
            && !key.icon
            && crate::paint::text_weight(key.size, key.bold) == 600
    }
    /// One line as GDI sets it, with whole-pixel advances, and its indent.
    unsafe fn line(
        &mut self,
        text: &str,
        key: FontKey,
        width: i32,
    ) -> Result<(IDWriteTextLayout, i32)> {
        let name = (text.to_owned(), key, width);
        if let Some(line) = self.lines.get(&name) {
            return Ok(line.clone());
        }
        let utf: Vec<u16> = text.encode_utf16().collect();
        let font = self.font(key)?;
        // Lines are as tall as their font, so the height only has to fit it.
        let line = self.dwrite.CreateGdiCompatibleTextLayout(
            &utf,
            &font,
            width as f32,
            key.size as f32 * 2.,
            scale::factor(),
            None,
            false,
        )?;
        if Self::thickened(key) {
            line.cast::<IDWriteTextLayout1>()?.SetCharacterSpacing(
                0.,
                1.,
                0.,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: utf.len() as u32,
                },
            )?;
        }
        // Centre on a whole pixel, rounding the way GDI does.
        let mut indent = 0;
        if key.center {
            let mut size = Default::default();
            line.GetMetrics(&mut size)?;
            line.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            indent = (width - size.widthIncludingTrailingWhitespace.round() as i32).max(0) / 2;
        }
        if self.lines.len() >= 512 {
            self.lines.clear();
        }
        self.lines.insert(name, (line.clone(), indent));
        Ok((line, indent))
    }
    pub unsafe fn draw(&mut self, scene: &Scene, pixels: (i32, i32)) -> bool {
        if !scene.balanced() || scene.size.0 <= 0 || scene.size.1 <= 0 {
            return false;
        }
        if !self.resize(pixels) {
            return false;
        }
        self.target.BeginDraw();
        self.target.Clear(Some(&color(0xff090c12)));
        let mut clips = 0;
        let ok = (|| -> Result<()> {
            for cmd in &scene.commands {
                match cmd {
                    Command::Fill {
                        rect: r,
                        argb,
                        radius,
                    } => {
                        self.brush.SetColor(&color(*argb));
                        let r = rect(*r);
                        if *radius > 0. {
                            self.target.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: r,
                                    radiusX: *radius,
                                    radiusY: *radius,
                                },
                                &self.brush,
                            );
                        } else {
                            self.target.FillRectangle(&r, &self.brush);
                        }
                    }
                    Command::Ring {
                        rect: r,
                        argb,
                        radius,
                        width,
                    } => {
                        self.brush.SetColor(&color(*argb));
                        let half = *width as f32 / 2.;
                        let mut r = rect(*r);
                        r.left += half;
                        r.top += half;
                        r.right -= half;
                        r.bottom -= half;
                        let radius = (*radius - half).max(0.);
                        self.target.DrawRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: r,
                                radiusX: radius,
                                radiusY: radius,
                            },
                            &self.brush,
                            *width as f32,
                            None,
                        );
                    }
                    Command::Text {
                        rect: r,
                        text,
                        size,
                        argb,
                        bold,
                        center,
                        icon,
                    } => {
                        let key = FontKey {
                            size: *size,
                            bold: *bold,
                            center: *center,
                            icon: *icon,
                            // Compatible text arrives already broken into lines.
                            wrap: !scene.compatible && !center && !icon && r[3] >= 60,
                            compatible: scene.compatible,
                        };
                        self.brush.SetColor(&color(*argb));
                        if scene.compatible && !icon {
                            let (line, indent) = self.line(text, key, r[2])?;
                            let mut origin = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES::default();
                            origin.startPoint.X = (r[0] + indent) as f32;
                            origin.startPoint.Y = r[1] as f32;
                            for _ in 0..1 + Self::thickened(key) as i32 {
                                self.target.DrawTextLayout(
                                    origin.startPoint,
                                    &line,
                                    &self.brush,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                                origin.startPoint.X += 1.;
                            }
                            continue;
                        }
                        let font = self.font(key)?;
                        let utf: Vec<u16> = text.encode_utf16().collect();
                        self.target.DrawText(
                            &utf,
                            &font,
                            &rect(*r),
                            &self.brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            if scene.compatible {
                                DWRITE_MEASURING_MODE_GDI_CLASSIC
                            } else {
                                DWRITE_MEASURING_MODE_NATURAL
                            },
                        );
                    }
                    Command::Glass {
                        rect: r, from, to, ..
                    }
                    | Command::Gradient {
                        rect: r, from, to, ..
                    } => {
                        let vertical = matches!(
                            cmd,
                            Command::Glass { .. } | Command::Gradient { vertical: true, .. }
                        );
                        let r = rect(*r);
                        let stops = self.target.CreateGradientStopCollection(
                            &[
                                D2D1_GRADIENT_STOP {
                                    position: 0.,
                                    color: color(*from),
                                },
                                D2D1_GRADIENT_STOP {
                                    position: 1.,
                                    color: color(*to),
                                },
                            ],
                            D2D1_GAMMA_2_2,
                            D2D1_EXTEND_MODE_CLAMP,
                        )?;
                        let mut props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES::default();
                        props.startPoint.X = r.left;
                        props.startPoint.Y = r.top;
                        props.endPoint.X = if vertical { r.left } else { r.right };
                        props.endPoint.Y = if vertical { r.bottom } else { r.top };
                        let gradient = self
                            .target
                            .CreateLinearGradientBrush(&props, None, &stops)?;
                        if let Command::Glass { radius, .. } = cmd {
                            self.target.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: r,
                                    radiusX: *radius,
                                    radiusY: *radius,
                                },
                                &gradient,
                            );
                        } else if let Command::Gradient {
                            round: Some((shape, radius)),
                            ..
                        } = cmd
                        {
                            self.target
                                .PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_ALIASED);
                            self.target.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: rect(*shape),
                                    radiusX: *radius,
                                    radiusY: *radius,
                                },
                                &gradient,
                            );
                            self.target.PopAxisAlignedClip();
                        } else {
                            self.target.FillRectangle(&r, &gradient);
                        }
                    }
                    Command::Image {
                        rect: r,
                        radius,
                        opacity,
                        texture,
                    } => TEXTURES.with(|t| -> Result<()> {
                        let mut t = t.borrow_mut();
                        let frame = t.frame;
                        let Some(image) = t.held.get_mut(texture) else {
                            return Err(E_FAIL.into());
                        };
                        image.used = frame;
                        let (w, h) = image.size;
                        // Neighbours of one size may differ by a pixel in `rect`.
                        let s = scale::factor();
                        let mut area = rect(*r);
                        area.right = area.left + scale::px(r[2]) as f32 / s;
                        area.bottom = area.top + scale::px(r[3]) as f32 / s;
                        let exact = (scale::px(r[2]), scale::px(r[3])) == (w, h);
                        if *radius <= 0. {
                            self.target.DrawBitmap(
                                &image.bitmap,
                                Some(&area),
                                *opacity,
                                if exact {
                                    D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR
                                } else {
                                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR
                                },
                                None,
                            );
                            return Ok(());
                        }
                        image.brush.SetOpacity(*opacity);
                        image.brush.SetInterpolationMode(if exact {
                            D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR
                        } else {
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR
                        });
                        let mut place = Default::default();
                        image.brush.GetTransform(&mut place);
                        place.M11 = (area.right - area.left) / w as f32;
                        place.M22 = (area.bottom - area.top) / h as f32;
                        place.M31 = area.left;
                        place.M32 = area.top;
                        image.brush.SetTransform(&place);
                        self.target.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: area,
                                radiusX: *radius,
                                radiusY: *radius,
                            },
                            &image.brush,
                        );
                        Ok(())
                    })?,
                    Command::PushRound(..) => unreachable!("a scene stores plain clips"),
                    Command::PushClip(r) => {
                        self.target
                            .PushAxisAlignedClip(&rect(*r), D2D1_ANTIALIAS_MODE_ALIASED);
                        clips += 1;
                    }
                    Command::PopClip => {
                        if clips > 0 {
                            self.target.PopAxisAlignedClip();
                            clips -= 1;
                        }
                    }
                }
            }
            Ok(())
        })()
        .is_ok();
        for _ in 0..clips {
            self.target.PopAxisAlignedClip();
        }
        let end = self.target.EndDraw(None, None).is_ok();
        TEXTURES.with(|t| t.borrow_mut().trim());
        ok && end
    }
}

#[test]
fn texture_cache_is_bounded_and_keeps_the_current_frame() {
    unsafe {
        let dc = GetDC(null_mut());
        let mut canvas = window::Surface::new(dc);
        assert!(canvas.reserve(dc, 64, 64));
        let mut target = NativeRenderer::to_memory(canvas.dc, (64, 64)).unwrap();
        let size = (1024, 1024);
        let held = || TEXTURES.with(|t| (t.borrow().bytes, t.borrow().held.len() as u64));
        let keep = TEXTURE_BUDGET / bytes(size);
        for id in 0..keep + 20 {
            let scene = record(64, 64, || {
                image([0, 0, 64, 64], 8., 1., (id, size, true), || {
                    vec![0xff336699; 1 << 20]
                });
            });
            assert!(target.draw(&scene, scene.size));
            // The newest picture is always among those kept.
            assert!(target.draw(&scene, scene.size));
            assert!(held().0 <= TEXTURE_BUDGET && held().0 == held().1 * bytes(size));
        }
        assert_eq!(held().1, keep);
        drop(target);
        assert_eq!(held(), (0, 0));
        drop(canvas);
        ReleaseDC(null_mut(), dc);
    }
}
