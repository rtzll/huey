//! Scripted Rune recordings of the glasshouse and the desktop gesture guide.
use crate::{Huey, Pick, Point};
#[cfg(not(target_arch = "wasm32"))]
use crate::{Mode, rgb};
use rune::{Color, El, Icon, Tx, el, icon};

pub const DROPS: [(Point, f32, u32); 5] = [
    ([376., 71.], 25., 0xff384e),
    ([422., 120.], 31., 0x2753ff),
    ([359., 177.], 18., 0xffad00),
    ([408., 205.], 22., 0xa63dff),
    ([347., 119.], 12., 0x90d533),
];

const ARROW: &str = r#"<path d="M3 2L19 15H12L16 22L12 23L8 16L3 21Z" fill="currentColor"/>"#;
const POINTER: Icon = Icon {
    name: "demo-arrow",
    view: 24.,
    body: ARROW,
};
const OUTLINE: Icon = Icon {
    name: "demo-outline",
    view: 24.,
    body: r#"<path d="M3 2L19 15H12L16 22L12 23L8 16L3 21Z" stroke="currentColor" stroke-width="2.6" fill="currentColor" stroke-linejoin="round"/>"#,
};
#[cfg(not(target_arch = "wasm32"))]
pub fn start() -> Huey {
    let mut s = Huey::new(Mode::Demo);
    s.pet.location = Some([44., 51.]);
    for i in [4, 2, 1, 0] {
        s.remember(DROPS[i].2);
    }
    s.remember(DROPS[4].2);
    s.to = rgb(DROPS[4].2);
    s.from = s.to;
    s
}

pub fn stage(s: &Huey, scene: El, w: f32, h: f32) -> El {
    let mut root =
        el().size(w, h)
            .child(scene)
            .on_pointer_move_local(move |s: &mut Huey, p, tx| {
                let now = tx.clock();
                s.time = now;
                let point = [p.x, p.y];
                s.preview_pointer = Some((point, w, h));
                if s.is_picking() {
                    s.target = point;
                } else {
                    s.watch(point, w, h);
                    s.schedule_wake(now, tx);
                }
            });
    if s.is_picking() {
        for (i, ([x, y], r, ink)) in DROPS.into_iter().enumerate() {
            root = root.child(
                el().key(crate::DROP_KEYS[i])
                    .role("button")
                    .focusable(true)
                    .label(format!("Sample #{ink:06X}"))
                    .absolute(x - r, y - r)
                    .size(2. * r, 2. * r)
                    .radius(r)
                    .hit()
                    .on_press(move |s: &mut Huey, tx: &mut Tx| {
                        s.receive(
                            Pick {
                                x,
                                y,
                                rgb: ink as i32,
                            },
                            w,
                            tx,
                        )
                    }),
            );
        }
    }
    if let Some(([x, y], _, _)) = s.preview_pointer {
        if s.is_picking() {
            let ink = DROPS
                .iter()
                .find(|([a, b], r, _)| (a - x).hypot(b - y) <= *r)
                .map_or(0xebe7da, |(_, _, ink)| *ink);
            root = root.child(
                el().absolute(x - 11., y - 11.)
                    .size(22., 22.)
                    .radius(11.)
                    .border(1., Color::WHITE)
                    .fill(crate::color(ink))
                    .center()
                    .shadow(2., 4., Color::BLACK.alpha(0.35))
                    .child(
                        el().size(8., 8.)
                            .radius(4.)
                            .border(1.7, Color::BLACK)
                            .center()
                            .child(el().size(5., 5.).radius(2.5).border(1., Color::WHITE)),
                    ),
            );
        } else {
            root = arrow(root, [x, y], 19.);
        }
    }
    root
}

fn arrow(mut root: El, [x, y]: Point, size: f32) -> El {
    for (layer, color) in [(&OUTLINE, Color::WHITE), (&POINTER, Color::BLACK)] {
        root = root.child(
            el().absolute(x - size / 8., y - size / 8.)
                .size(size, size)
                .child(icon(layer, size).color(color)),
        );
    }
    root
}

// The browser adds its wordmark outside the canvas. Include it and the
// virtual pointer in recordings without drawing over a real system cursor.
#[cfg(not(target_arch = "wasm32"))]
pub fn glasshouse(s: &Huey, scene: El, w: f32, h: f32) -> El {
    use rune::{TextStyle, row, text};
    const MARK: Icon = Icon::svg("huey", include_str!("../assets/menu/perch.svg"));
    let size = (w * 0.041).min(h * 0.0655);
    let ink = crate::color(0x302319);
    let title = row()
        .absolute(w * 0.0525, h * 0.048)
        .items_center()
        .gap(size * 0.18)
        .child(icon(&MARK, size * 1.18).color(ink))
        .child(
            text("Huey")
                .font(TextStyle::new(size, 800.).tracking(-size * 0.067))
                .color(ink),
        );
    let scene = scene.child(title);
    if let Some((point, _, _)) = s.preview_pointer {
        arrow(scene, point, 25.)
    } else {
        scene
    }
}
