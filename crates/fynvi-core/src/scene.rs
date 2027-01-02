//! A portable display list. Layout produces logical pixel rectangles; platform
//! renderers implement the drawing and text engine without owning navigation.
pub type Rect = [i32; 4];

pub fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x = a[0].max(b[0]);
    let y = a[1].max(b[1]);
    let right = a[0].saturating_add(a[2]).min(b[0].saturating_add(b[2]));
    let bottom = a[1].saturating_add(a[3]).min(b[1].saturating_add(b[3]));
    (right > x && bottom > y).then(|| [x, y, right - x, bottom - y])
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Glass {
        rect: Rect,
        radius: f32,
        from: u32,
        to: u32,
    },
    Fill {
        rect: Rect,
        argb: u32,
        radius: f32,
    },
    /// An outline of `width` pixels drawn inside `rect`.
    Ring {
        rect: Rect,
        argb: u32,
        radius: f32,
        width: i32,
    },
    Text {
        rect: Rect,
        text: String,
        size: i32,
        argb: u32,
        bold: bool,
        center: bool,
        icon: bool,
    },
    Gradient {
        rect: Rect,
        from: u32,
        to: u32,
        vertical: bool,
        /// Set by the scene inside a rounded clip: the shape actually filled.
        round: Option<(Rect, f32)>,
    },
    /// Pixels the renderer already holds under `texture`.
    Image {
        rect: Rect,
        radius: f32,
        opacity: f32,
        texture: u64,
    },
    PushClip(Rect),
    PushRound(Rect, f32),
    PopClip,
}

#[derive(Debug)]
pub struct Scene {
    pub size: (i32, i32),
    pub commands: Vec<Command>,
    /// Lay out text and icons exactly as the processor path does.
    pub compatible: bool,
    /// Each clip, and the rounded outline it lies in.
    clips: Vec<(Rect, Option<(Rect, f32)>)>,
}
impl Scene {
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            size: (width, height),
            commands: Vec::with_capacity(256),
            compatible: false,
            clips: vec![([0, 0, width, height], None)],
        }
    }
    pub fn visible(&self, rect: Rect) -> bool {
        intersect(self.clips.last().unwrap().0, rect).is_some()
    }
    pub fn push(&mut self, mut cmd: Command) {
        let (clip, round) = *self.clips.last().unwrap();
        match &mut cmd {
            Command::PushClip(rect) => {
                let inner = intersect(clip, *rect).unwrap_or([0, 0, 0, 0]);
                self.clips.push((inner, round));
                self.commands.push(Command::PushClip(inner));
            }
            // shortcut: rounds fills and images that cover the outline, and every
            // gradient; use a real mask if smaller shapes must be cut too.
            Command::PushRound(rect, radius) => {
                self.clips.push((*rect, Some((*rect, *radius))));
                self.commands.push(Command::PushClip(*rect));
            }
            Command::PopClip => {
                if self.clips.len() > 1 {
                    self.clips.pop();
                    self.commands.push(cmd);
                }
            }
            Command::Glass { rect, .. }
            | Command::Fill { rect, .. }
            | Command::Ring { rect, .. }
            | Command::Text { rect, .. }
            | Command::Gradient { rect, .. }
            | Command::Image { rect, .. } => {
                let rect = *rect;
                if !self.visible(rect) {
                    return;
                }
                if let Some((outline, r)) = round {
                    match &mut cmd {
                        Command::Fill { radius, .. } | Command::Image { radius, .. }
                            if rect == outline =>
                        {
                            *radius = r
                        }
                        Command::Gradient { round, .. } => *round = Some((outline, r)),
                        _ => {}
                    }
                }
                self.commands.push(cmd);
            }
        }
    }
    pub fn balanced(&self) -> bool {
        self.clips.len() == 1
    }
}

#[test]
fn clipping_is_nested_and_culls_offscreen_work() {
    let mut scene = Scene::new(800, 600);
    let fill = |rect| Command::Fill {
        rect,
        argb: 0xff000000,
        radius: 0.,
    };
    scene.push(Command::PushClip([20, 100, 500, 300]));
    scene.push(fill([0, 0, 10, 10]));
    scene.push(fill([20, 95, 20, 10]));
    scene.push(Command::PushClip([300, 0, 500, 10]));
    scene.push(fill([300, 0, 10, 10]));
    scene.push(Command::PopClip);
    scene.push(Command::PopClip);
    scene.push(fill([0, 0, 10, 10]));
    assert_eq!(scene.commands.len(), 6);
    assert!(scene.balanced());
}

#[test]
fn round_clip_shapes_covering_fills_images_and_gradients() {
    let card = [10, 10, 80, 80];
    let mut scene = Scene::new(200, 200);
    let image = |rect| Command::Image {
        rect,
        radius: 12.,
        opacity: 1.,
        texture: 1,
    };
    scene.push(Command::PushRound(card, 40.));
    scene.push(image(card));
    scene.push(image([20, 20, 10, 10]));
    scene.push(Command::PushClip([14, 14, 72, 72]));
    scene.push(Command::Gradient {
        rect: [10, 50, 80, 40],
        from: 0,
        to: 1,
        vertical: true,
        round: None,
    });
    scene.push(Command::PopClip);
    scene.push(Command::PopClip);
    scene.push(image(card));
    assert!(scene.balanced());
    let radius = |i: usize| match scene.commands[i] {
        Command::Image { radius, .. } => radius,
        _ => panic!("expected an image"),
    };
    assert_eq!((radius(1), radius(2), radius(7)), (40., 12., 12.));
    assert!(matches!(
        scene.commands[4],
        Command::Gradient { round: Some((rect, r)), .. } if rect == card && r == 40.
    ));
}
