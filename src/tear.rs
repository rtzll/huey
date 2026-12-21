//! Generated checks use private state files and Rune's in-memory clipboard.
use super::*;
use rune::{Env, Runtime};
use tear_pbt::prelude::*;

#[tear_pbt::test]
fn palette_round_trip() {
    let ink = gens::one_of([
        gens::u32_range(0..=0xffffff),
        gens::constant_from([0, 1, 0x00ff00, 0xffffff]),
    ]);
    property(
        (gens::vec(ink, 1..=16), gens::usize_range(0..=5)),
        |cx, (colors, index)| {
            let mut s = Huey::new(Mode::Desktop);
            for color in colors {
                let before = s.history.clone();
                s.remember(color);
                assert!(s.history.len() <= 6, "palette capacity");
                if before.contains(&color) {
                    assert_eq!(s.history, before, "duplicate stays in its slot");
                } else {
                    assert_eq!(s.history[0], color, "new color goes first");
                    assert_eq!(
                        &s.history[1..],
                        &before[..before.len().min(5)],
                        "only the oldest color can leave"
                    );
                }
            }
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("desktop.json");
            s.restore(path.clone());
            let order = s.history.clone();
            let selected = order[index % order.len()];
            cx.collect(format!("{} swatches", order.len()));
            let clipboard = rune::clipboard::memory();
            let mut rt = Runtime::new(s, view, SIZE, Env::default());
            rt.use_clipboard(&clipboard);
            rt.frame(0.);
            let [x, y, w, h] = rt
                .presented(&format!("ink-{selected}"))
                .expect("swatch exists")
                .0;
            rt.pointer_down(x + w / 2., y + h / 2.);
            rt.pointer_up(x + w / 2., y + h / 2.);
            rt.frame(0.1);
            let hex = format!("#{selected:06X}");
            assert_eq!(
                clipboard.text().as_deref(),
                Some(&hex),
                "swatch copies exact hex"
            );
            drop(rt);
            let mut restored = Huey::new(Mode::Desktop);
            restored.restore(path);
            assert_eq!(restored.history, order, "reopen preserves order");
            assert_eq!(
                restored.selected,
                Some(selected),
                "reopen preserves selection"
            );
            assert_eq!(restored.to, rgb(selected), "reopen restores pigment");
        },
    )
    .check();
}

// Start from a known grab point. Exercise real Rune pointer capture, including
// release outside the original hit region and cancellation after a move.
#[tear_pbt::test]
fn drag_outcome() {
    property(
        (
            gens::constant_from([(640., 360.), SIZE, (1440., 900.)]),
            gens::one_of([
                gens::i32_range(-2000..=2000),
                gens::i32_range(-5..=5),
                gens::i32_range(0..=300),
            ]),
            gens::one_of([
                gens::i32_range(-1200..=1200),
                gens::i32_range(-5..=5),
                gens::i32_range(-80..=40),
            ]),
            gens::bool(),
        ),
        |cx, ((w, h), dx, dy, cancel)| {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("desktop.json");
            let mut s = Huey::new(Mode::Preview);
            s.restore(file.clone());
            for ink in 0..6 {
                s.remember(ink);
            }
            let start = s.pet.position(w, h);
            let mut rt = Runtime::new(s, view, (w, h), Env::default());
            rt.frame(0.);
            let [x, y] = [start[0] + 106., start[1] + 46.];
            let (dx, dy) = (dx as f32, dy as f32);
            let lifted = dx.hypot(dy) >= 4.;
            rt.pointer_down(x, y);
            rt.pointer_move(x + dx, y + dy);
            rt.frame(0.1);
            assert_eq!(rt.state.pet.carried, lifted, "drag threshold");
            if cancel {
                rt.cancel_pointer();
            } else {
                rt.pointer_up(x + dx, y + dy);
            }
            rt.frame(0.2);
            let s = &rt.state;
            assert!(s.pet.grab.is_none() && !s.pet.carried, "capture released");
            let pos = s.pet.position(w, h);
            if cancel || !lifted {
                cx.collect("cancel or tap");
                assert_eq!(pos, start, "cancel or tap leaves position unchanged");
            } else {
                let goal = [start[0] + dx, start[1] + dy];
                if (6.0..=w - 274.).contains(&goal[0]) && (32.0..=h - 182.).contains(&goal[1]) {
                    cx.collect("inside");
                    assert_eq!(pos, goal, "preserve the grab offset");
                } else {
                    cx.collect("edge");
                    assert_ne!(pos, start, "move up to the edge");
                }
            }
            for key in ["huey-1", "copy-hex", "ink-0", "ink-5"] {
                let [left, top, width, height] = rt.presented(key).expect("reachable after drop").0;
                assert!(
                    left >= 0. && top >= 0. && left + width <= w && top + height <= h,
                    "{key} on screen"
                );
            }
            drop(rt);
            let mut reopened = Huey::new(Mode::Desktop);
            reopened.restore(file);
            assert_eq!(reopened.pet.position(w, h), pos, "relaunch after a gesture");
            assert_eq!(reopened.selected, Some(5), "drag preserves color");
        },
    )
    .check();
}

#[tear_pbt::test]
fn sleep_and_wake() {
    property(
        (
            gens::u32_range(0..=0xffffff),
            gens::u32_range(2..=3600),
            gens::bool(),
            gens::bool(),
        ),
        |cx, (ink, seconds, wake_by_click, reduced)| {
            let mut s = Huey::new(Mode::Preview);
            s.remember(ink);
            s.to = rgb(ink);
            let mut rt = Runtime::new(s, view, SIZE, Env::default());
            rt.frame(0.);
            let [x, y] = rt.state.pet.position(SIZE.0, SIZE.1);
            let button = (x + 21., y + 18.);
            rt.pointer_down(button.0, button.1);
            rt.pointer_up(button.0, button.1);
            rt.frame(0.1);
            assert!(rt.state.pet.asleep, "moon puts Huey to sleep");
            let body = (x + 106., y + 68.);
            rt.pointer_move(body.0, body.1);
            rt.update(|s, tx| {
                s.poll(seconds as f64, tx);
            });
            rt.frame(0.2);
            let s = &rt.state;
            assert!(
                s.resting() && !s.pet.near && s.active() == s.dream().is_some(),
                "manual sleep stays quiet between dreams"
            );
            assert!(
                rt.presented("copy-hex").is_none(),
                "hide palette while sleeping"
            );
            let mut pose = Pose::default();
            for _ in 0..10 {
                pose.frame(s, SIZE.0, SIZE.1, 0.08, true, reduced);
            }
            assert_eq!(
                pose.frame(s, SIZE.0, SIZE.1, 0.08, true, reduced)[3][3],
                1.,
                "eye closes"
            );
            let (px, py) = if wake_by_click {
                cx.collect("body");
                body
            } else {
                cx.collect("sun");
                button
            };
            rt.pointer_down(px, py);
            rt.pointer_up(px, py);
            rt.frame(0.3);
            let s = &rt.state;
            assert!(
                !s.pet.asleep && !s.picking && !s.resting(),
                "wake without sampling"
            );
            assert!(
                rt.presented("copy-hex").is_some(),
                "palette returns on wake"
            );
            assert_eq!(s.to, rgb(ink), "sleep preserves pigment");
        },
    )
    .check();
}

// Inject only the result from AppKit. Exercise the normal receive, strike,
// animation and copy paths without opening the system loupe.
#[tear_pbt::test]
fn sampler_result() {
    property(
        (
            gens::u32_range(0..=0xffffff),
            gens::i32_range(-1920..=2880),
            gens::i32_range(-1080..=1620),
            gens::bool(),
            gens::bool(),
        ),
        |cx, (ink, x, y, cancel, reduced)| {
            let mut s = Huey::new(Mode::Desktop);
            let previous = 0xffaa01;
            s.remember(previous);
            s.to = rgb(previous);
            s.picking = true;
            let mut rt = Runtime::new(s, view, SIZE, Env::default());
            let clipboard = rune::clipboard::memory();
            rt.use_clipboard(&clipboard);
            rt.frame(0.);
            let sample = |rgb| Pick {
                x: x as f32,
                y: y as f32,
                rgb,
            };
            rt.update(|s, tx| s.receive(sample(-2), SIZE.0, tx));
            assert!(
                rt.state.picking && clipboard.text().is_none(),
                "tracking is silent"
            );
            rt.update(|s, tx| s.receive(sample(if cancel { -1 } else { ink as i32 }), SIZE.0, tx));
            rt.frame(0.1);
            let s = &rt.state;
            assert!(!s.picking, "sampler closed");
            if cancel {
                cx.collect("cancel");
                assert!(clipboard.text().is_none(), "cancel preserves clipboard");
                assert_eq!(s.history, [previous], "cancel preserves palette");
                assert_eq!(s.to, rgb(previous), "cancel preserves skin");
                assert!(
                    s.age() > 1.55 && s.active(),
                    "cancel reacts without a strike"
                );
                return;
            }
            cx.collect(if reduced { "reduced" } else { "strike" });
            let hex = format!("#{ink:06X}");
            assert_eq!(
                clipboard.text().as_deref(),
                Some(&hex),
                "pick copies exact hex"
            );
            assert_eq!(s.selected, Some(ink), "sample selected");
            assert_eq!(s.to, rgb(ink), "sample worn");
            let mut pose = Pose::default();
            let start = s.shot;
            let (origin, width) = s.body(SIZE.0, SIZE.1);
            let behind = (x as f32) < origin[0] + width / 2.;
            for frame in 0..=90 {
                let t = start + frame as f64 / 60.;
                rt.state.pet.advance_turn(rt.state.time, t);
                rt.state.time = t;
                assert_eq!(rt.state.pet.left, behind, "face the sample before striking");
                let u = pose.frame(&rt.state, SIZE.0, SIZE.1, 1. / 60., true, reduced);
                assert!(
                    u.into_iter().flatten().all(f32::is_finite),
                    "finite shader inputs"
                );
                let [tx, ty, reach, pigment] = u[5];
                assert!(
                    (0.0..=SIZE.0).contains(&tx) && (0.0..=SIZE.1).contains(&ty),
                    "target within display"
                );
                if reduced {
                    assert_eq!([reach, pigment], [0., 1.], "instant pigment without strike");
                } else if frame == 19 {
                    assert_eq!(reach, 1., "tongue reaches target");
                }
                if frame == 90 {
                    assert_eq!([reach, pigment], [0., 1.], "strike completes");
                }
            }
        },
    )
    .check();
}

// The actual hit region, pigment and mesh must agree across the landscape /
// portrait breakpoint, including when a tap requires a turn before the shot.
#[tear_pbt::test]
fn glasshouse_feed() {
    property(
        (
            gens::i32_range(320..=2200),
            gens::i32_range(320..=1400),
            gens::usize_range(0..=4),
        ),
        |cx, (width, height, index)| {
            let (w, h) = (width as f32, height as f32);
            cx.collect(if w <= 1.1 * h {
                "portrait"
            } else {
                "landscape"
            });
            let layout = glass::Layout::new(w, h);
            let ([x, y], r, ink) = layout.drops[index];
            assert!(x >= r && x + r < w && y >= r && y + r < h * 0.69);
            let mut rt = Runtime::new(glass::start(), view, (w, h), Env::default());
            let clipboard = rune::clipboard::memory();
            rt.use_clipboard(&clipboard);
            rt.frame(0.);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.01);
            assert_eq!(rt.state.selected, Some(ink));
            assert_eq!(rt.state.to, rgb(ink));
            assert_eq!(rt.state.target, [x, y]);
            assert_eq!(clipboard.text().as_deref(), Some(&format!("#{ink:06X}")));
            let [left, top, bw, bh] = rt.presented("copy-hex").unwrap().0;
            assert!(left >= 0. && top > h * 0.71 && left + bw <= w && top + bh <= h);
            rt.state.time = rt.state.shot + 0.32;
            let u = Pose::default().frame(&rt.state, w, h, 0.016, true, false);
            assert_eq!(u[5][2], 1.);
            assert_eq!(&u[5][..2], &u[8 + index][..2]);
            assert_eq!(u[8 + index][3] as u32, ink);
            assert!(u[8 + index][2] < r);
            let rotated = Pose::default().frame(&rt.state, h, w, 0.016, true, false);
            assert_eq!(&rotated[5][..2], &rotated[8 + index][..2]);
        },
    )
    .check();
}
