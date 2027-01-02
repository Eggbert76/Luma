//! Direct2D/DirectWrite implementation of the portable scene. Unlike the
//! legacy presenter, this submits vectors and text directly to the render target.
use super::*;
use fynvi_core::scene::{Command, Rect, Scene};
use std::{cell::RefCell, collections::HashMap};
use windows::{
    core::{w as wide, Result},
    Win32::{
        Foundation::HWND as Handle,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
    },
};

thread_local! { static RECORDING: RefCell<Option<Scene>> = const { RefCell::new(None) }; }
pub fn record(width: i32, height: i32, draw: impl FnOnce()) -> Scene {
    RECORDING.with(|slot| {
        assert!(slot.borrow().is_none());
        *slot.borrow_mut() = Some(Scene::new(width, height));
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
pub fn submit(cmd: Command) {
    RECORDING.with(|s| {
        s.borrow_mut()
            .as_mut()
            .expect("native drawing outside a scene")
            .push(cmd)
    });
}

fn rect([x, y, w, h]: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x as f32,
        top: y as f32,
        right: (x + w) as f32,
        bottom: (y + h) as f32,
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
}

pub struct NativeRenderer {
    target: ID2D1HwndRenderTarget,
    dwrite: IDWriteFactory,
    brush: ID2D1SolidColorBrush,
    fonts: HashMap<FontKey, IDWriteTextFormat>,
    size: (i32, i32),
}
impl NativeRenderer {
    pub unsafe fn new(h: HWND, size: (i32, i32)) -> Result<Self> {
        Self::create(h, size, D2D1_RENDER_TARGET_TYPE_HARDWARE)
    }
    #[cfg(test)]
    pub unsafe fn test_target(h: HWND, size: (i32, i32)) -> Result<Self> {
        Self::new(h, size).or_else(|_| Self::create(h, size, D2D1_RENDER_TARGET_TYPE_SOFTWARE))
    }
    unsafe fn create(h: HWND, size: (i32, i32), kind: D2D1_RENDER_TARGET_TYPE) -> Result<Self> {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let target = factory.CreateHwndRenderTarget(
            &D2D1_RENDER_TARGET_PROPERTIES {
                r#type: kind,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: 96.,
                dpiY: 96.,
                ..Default::default()
            },
            &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: Handle(h),
                pixelSize: D2D_SIZE_U {
                    width: size.0 as u32,
                    height: size.1 as u32,
                },
                presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
            },
        )?;
        let brush = target.CreateSolidColorBrush(&color(0xffffffff), None)?;
        let dwrite = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        Ok(Self {
            target,
            dwrite,
            brush,
            fonts: HashMap::new(),
            size,
        })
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
            DWRITE_FONT_WEIGHT(crate::paint::text_weight(key.size, key.bold)),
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
        font.SetParagraphAlignment(if key.wrap {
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
    pub unsafe fn draw(&mut self, scene: &Scene) -> bool {
        if !scene.balanced() || scene.size.0 <= 0 || scene.size.1 <= 0 {
            return false;
        }
        if scene.size != self.size {
            if self
                .target
                .Resize(&D2D_SIZE_U {
                    width: scene.size.0 as u32,
                    height: scene.size.1 as u32,
                })
                .is_err()
            {
                return false;
            }
            self.size = scene.size;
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
                            wrap: !center && !icon && r[3] >= 60,
                        };
                        let font = self.font(key)?;
                        self.brush.SetColor(&color(*argb));
                        let utf: Vec<u16> = text.encode_utf16().collect();
                        self.target.DrawText(
                            &utf,
                            &font,
                            &rect(*r),
                            &self.brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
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
                        } else {
                            self.target.FillRectangle(&r, &gradient);
                        }
                    }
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
        ok && end
    }
}
