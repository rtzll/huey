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
            assert_eq!(rt.state.is_carried(), lifted, "drag threshold");
            if cancel {
                rt.cancel_pointer();
            } else {
                rt.pointer_up(x + dx, y + dy);
            }
            rt.frame(0.2);
            let s = &rt.state;
            assert!(
                !s.pet.activity.has_grab() && !s.is_carried(),
                "capture released"
            );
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
            assert!(rt.state.is_asleep(), "moon puts Huey to sleep");
            let body = (x + 106., y + 68.);
            rt.pointer_move(body.0, body.1);
            rt.frame(seconds as f64);
            rt.update(|s, tx| {
                s.poll(tx.clock(), tx);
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
                !s.is_asleep() && !s.is_picking() && !s.resting(),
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
            s.pet.activity = Activity::Picking { grab: None };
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
                rt.state.is_picking() && clipboard.text().is_none(),
                "tracking is silent"
            );
            rt.update(|s, tx| s.receive(sample(if cancel { -1 } else { ink as i32 }), SIZE.0, tx));
            rt.frame(0.1);
            let s = &rt.state;
            assert!(!s.is_picking(), "sampler closed");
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

#[derive(Clone, Debug)]
enum SimEvent {
    Move(f32, f32),
    PressBody,
    Drag(f32, f32),
    CancelPointer,
    PressDrop(usize),
    PressSwatch(usize),
    HoverSwatch(usize, bool),
    ToggleSleep,
    Escape,
    PickResult(f32, f32, i32),
    Resize(f32, f32),
    AdvanceTime(f64),
}

fn assert_invariants(s: &Huey, u: &motion::Uniforms, w: f32, h: f32) {
    // Lifecycle mutual exclusion.
    assert!(!(s.is_picking() && s.is_carried()), "picking && carried");
    assert!(!(s.is_asleep() && s.is_picking()), "asleep && picking");
    assert!(!(s.is_asleep() && s.is_carried()), "asleep && carried");
    assert!(!(s.is_asleep() && s.pet.near), "asleep && near");
    assert_eq!(
        s.is_asleep(),
        s.sleep_since().is_some(),
        "sleep timestamp matches asleep state"
    );
    if s.is_carried() {
        assert!(s.pet.activity.has_grab(), "carried requires grab origin");
    }

    // Palette invariants.
    assert!(s.history.len() <= PALETTE_SIZE, "palette bounded");
    for (i, &c) in s.history.iter().enumerate() {
        assert!(c <= 0xffffff, "24-bit RGB color");
        assert!(!s.history[..i].contains(&c), "palette unique");
    }
    if let Some(sel) = s.selected {
        assert!(s.history.contains(&sel), "selected in history");
    }

    // Shader uniforms finite & bounded.
    assert!(
        u.iter().flatten().all(|v| v.is_finite()),
        "uniforms must be finite"
    );
    assert!((0.0..=1.001).contains(&u[3][3]), "lid/blink bounded");
    assert!((0.0..=1.001).contains(&u[5][2]), "tongue reach bounded");
    assert!((0.0..=1.001).contains(&u[5][3]), "pigment progress bounded");
    assert!((0.0..=1.001).contains(&u[13][0]), "lift bounded");
    assert!((0.0..=1.001).contains(&u[13][3]), "sleep bounded");
    assert!((0.0..=w + 1.0).contains(&u[5][0]), "target x bounded");
    assert!((0.0..=h + 1.0).contains(&u[5][1]), "target y bounded");
}

// Multi-step virtual-clock DST across Desktop, Preview, and Glass:
// arbitrary interleaved events, invariant checks at every step, and bounded
// idle-settle convergence (regression test for Glasshouse 12.5 Hz rebuild spin).
#[tear_pbt::test]
fn virtual_clock_dst() {
    let tag_gen = gens::u8_range(0..=11);
    let a_gen = gens::i32_range(-100..=1400);
    let b_gen = gens::i32_range(-100..=900);
    let c_gen = gens::u32_range(0..=0xffffff);
    let event_gen = Gen::from_fn(move |src| {
        let tag = tag_gen.draw(src)?;
        let a = a_gen.draw(src)?;
        let b = b_gen.draw(src)?;
        let c = c_gen.draw(src)?;
        Ok(match tag {
            0 => SimEvent::Move(a.clamp(0, 1280) as f32, b.clamp(0, 800) as f32),
            1 => SimEvent::PressBody,
            2 => SimEvent::Drag((a % 300) as f32, (b % 200) as f32),
            3 => SimEvent::CancelPointer,
            4 => SimEvent::PressDrop((c as usize) % 5),
            5 => SimEvent::PressSwatch((c as usize) % 6),
            6 => SimEvent::HoverSwatch((c as usize) % 6, a % 2 == 0),
            7 => SimEvent::ToggleSleep,
            8 => SimEvent::Escape,
            9 => {
                let rgb = match a.rem_euclid(5) {
                    0 => -2,
                    1 => -1,
                    2 => 0x100_0000, // out-of-range FFI value
                    _ => c as i32,
                };
                SimEvent::PickResult(a.clamp(0, 1280) as f32, b.clamp(0, 800) as f32, rgb)
            }
            10 => {
                let sizes = [(640., 360.), SIZE, (1280., 800.), (420., 760.)];
                let (w, h) = sizes[(c as usize) % sizes.len()];
                SimEvent::Resize(w, h)
            }
            _ => {
                let dts = [0.008, 0.016, 0.033, 0.08, 0.25, 1.5];
                SimEvent::AdvanceTime(dts[(c as usize) % dts.len()])
            }
        })
    });

    property(
        (
            gens::constant_from([Mode::Desktop, Mode::Preview, Mode::Glass]),
            gens::bool(),
            gens::vec(event_gen, 6..=22),
        ),
        |cx, (mode, reduced, events)| {
            cx.collect(format!("{mode:?}"));
            let initial = match mode {
                Mode::Glass => glass::start(),
                _ => {
                    let mut s = Huey::new(mode);
                    s.remember(0xff384e);
                    s.remember(0x2753ff);
                    s.to = rgb(0x2753ff);
                    s.from = s.to;
                    s
                }
            };
            let (mut w, mut h) = SIZE;
            let mut rt = Runtime::new(initial, view, (w, h), Env::default());
            rt.set_system_reduced_motion(reduced);
            let clipboard = rune::clipboard::memory();
            rt.use_clipboard(&clipboard);
            rt.frame(0.);
            let mut pose = Pose::default();

            for ev in events {
                let mut step_dt = 0.016_f64;
                match ev {
                    SimEvent::Move(x, y) => {
                        rt.pointer_move(x.clamp(0., w), y.clamp(0., h));
                    }
                    SimEvent::PressBody => {
                        if let Some(rect) = rt.presented("huey-1") {
                            let [x, y, bw, bh] = rect.0;
                            rt.pointer_down(x + bw / 2., y + bh / 2.);
                            rt.pointer_up(x + bw / 2., y + bh / 2.);
                        }
                    }
                    SimEvent::Drag(dx, dy) => {
                        if let Some(rect) = rt.presented("huey-1") {
                            let [x, y, bw, bh] = rect.0;
                            let (sx, sy) = (x + bw / 2., y + bh / 2.);
                            rt.pointer_down(sx, sy);
                            rt.pointer_move(sx + dx, sy + dy);
                            rt.frame(0.05);
                            rt.pointer_up(sx + dx, sy + dy);
                        }
                    }
                    SimEvent::CancelPointer => {
                        rt.cancel_pointer();
                    }
                    SimEvent::PressDrop(i) => {
                        if let Some(rect) = rt.presented(DROP_KEYS[i]) {
                            let [x, y, bw, bh] = rect.0;
                            rt.pointer_down(x + bw / 2., y + bh / 2.);
                            rt.pointer_up(x + bw / 2., y + bh / 2.);
                        }
                    }
                    SimEvent::PressSwatch(i) => {
                        if let Some(&ink) = rt.state.history.get(i)
                            && let Some(rect) = rt.presented(&format!("ink-{ink}"))
                        {
                            let [x, y, bw, bh] = rect.0;
                            rt.pointer_down(x + bw / 2., y + bh / 2.);
                            rt.pointer_up(x + bw / 2., y + bh / 2.);
                        }
                    }
                    SimEvent::HoverSwatch(i, entered) => {
                        if let Some(&ink) = rt.state.history.get(i) {
                            rt.update(|s, tx| s.hover_ink(ink, [w * 0.5, h * 0.8], entered, tx));
                        }
                    }
                    SimEvent::ToggleSleep => {
                        rt.update(Companion::toggle);
                    }
                    SimEvent::Escape => {
                        rt.update(|s, tx| {
                            handle_key_capture(
                                s,
                                &KeyEvent {
                                    key: Key::Escape,
                                    mods: Mods::default(),
                                },
                                tx,
                            );
                        });
                    }
                    SimEvent::PickResult(x, y, rgb) => {
                        if mode == Mode::Desktop && rt.state.is_picking() {
                            rt.update(|s, tx| s.receive(Pick { x, y, rgb }, w, tx));
                        }
                    }
                    SimEvent::Resize(nw, nh) => {
                        w = nw;
                        h = nh;
                        rt.set_viewport((w, h), 1.0);
                    }
                    SimEvent::AdvanceTime(dt) => {
                        step_dt = dt;
                    }
                }
                rt.frame(step_dt);
                let clock = rt.clock();
                rt.update(|s, tx| {
                    // Keep Desktop deterministic without calling AppKit FFI.
                    if s.mode == Mode::Desktop {
                        s.pet.advance_turn(s.time, clock);
                        s.time = clock;
                        if s.age() >= 1.35 {
                            s.feeding = None;
                        }
                        if s.needs_pointer_poll()
                            && let Some((pt, pw, ph)) = s.preview_pointer
                        {
                            s.watch(pt, pw, ph);
                        }
                        if !s.active() {
                            s.schedule_wake(clock, tx);
                        }
                    } else {
                        s.poll(clock, tx);
                    }
                });
                let u = pose.frame(&rt.state, w, h, step_dt as f32, false, reduced);
                assert_invariants(&rt.state, &u, w, h);
            }

            // Finish any open pick/pointer grab, then verify bounded idle-settle convergence.
            rt.cancel_pointer();
            rt.update(|s, tx| {
                if s.is_picking() {
                    s.cancel_aim(tx);
                }
            });
            let mut settled_at = None;
            let mut quiet_polls = 0_usize;
            for _ in 0..100 {
                let dt = 0.25;
                rt.frame(dt);
                let clock = rt.clock();
                let mut rebuilt = false;
                rt.update(|s, tx| {
                    rebuilt = if s.mode == Mode::Desktop {
                        s.pet.advance_turn(s.time, clock);
                        s.time = clock;
                        if s.age() >= 1.35 {
                            s.feeding = None;
                        }
                        if s.pet.near {
                            s.watch([w * 2., h * 2.], w, h);
                        }
                        false
                    } else {
                        s.poll(clock, tx)
                    };
                });
                let mut u = motion::Uniforms::default();
                for _ in 0..3 {
                    u = pose.frame(&rt.state, w, h, (dt / 3.) as f32, false, reduced);
                }
                assert_invariants(&rt.state, &u, w, h);
                if rt.state.resting() && !rt.state.active() && !pose.animating(&rt.state) {
                    settled_at.get_or_insert(clock);
                    if !rebuilt {
                        quiet_polls += 1;
                        if quiet_polls >= 4 {
                            break;
                        }
                    }
                } else {
                    quiet_polls = 0;
                }
            }
            assert!(
                settled_at.is_some(),
                "{mode:?} must converge to resting & idle within bounded virtual time"
            );
            assert!(
                quiet_polls >= 4,
                "{mode:?} must not spin UI rebuilds once settled"
            );
        },
    )
    .check();
}

#[tear_pbt::test]
fn shader_uniforms_frame_rate_invariant() {
    property(
        (
            gens::constant_from([Mode::Desktop, Mode::Glass, Mode::Studio]),
            gens::bool(),
            gens::usize_range(0..=4),
        ),
        |_cx, (mode, reduced, drop_idx)| {
            let make = || {
                let mut s = if mode == Mode::Glass {
                    glass::start()
                } else {
                    Huey::new(mode)
                };
                s.shot = 0.0;
                s.to = rgb(DROPS[drop_idx].2);
                s.target = DROPS[drop_idx].0;
                s
            };
            let mut s60 = make();
            let mut s120 = make();
            let mut p60 = Pose::default();
            let mut p120 = Pose::default();
            let mut u60 = motion::Uniforms::default();
            let mut u120 = motion::Uniforms::default();

            for step in 1..=90 {
                let t = step as f64 / 60.;
                s60.time = t;
                u60 = p60.frame(&s60, SIZE.0, SIZE.1, 1. / 60., true, reduced);

                s120.time = t - 0.5 / 60.;
                p120.frame(&s120, SIZE.0, SIZE.1, 1. / 120., true, reduced);
                s120.time = t;
                u120 = p120.frame(&s120, SIZE.0, SIZE.1, 1. / 120., true, reduced);

                assert!(u60.iter().flatten().all(|v| v.is_finite()));
                assert!(u120.iter().flatten().all(|v| v.is_finite()));
            }
            // Exponential smoothing and exact time curves must agree closely at 60 Hz vs 120 Hz.
            for row in [3, 4, 5, 13, 14] {
                for col in 0..4 {
                    assert!(
                        (u60[row][col] - u120[row][col]).abs() < 0.03,
                        "row {row} col {col} diverged: 60Hz={} 120Hz={}",
                        u60[row][col],
                        u120[row][col]
                    );
                }
            }
        },
    )
    .check();
}

#[tear_pbt::test]
fn instinct_noisy_variable_dt_dst() {
    let dt_gen = gens::constant_from([0.0, 0.001, 0.004, 0.008, 0.016, 0.033, 0.09, 0.25]);
    let x_gen = gens::i32_range(-40..=360);
    let y_gen = gens::i32_range(-40..=180);
    let near_gen = gens::bool();
    let sample_gen = Gen::from_fn(move |src| {
        Ok((
            x_gen.draw(src)?,
            y_gen.draw(src)?,
            dt_gen.draw(src)?,
            near_gen.draw(src)?,
        ))
    });
    property(
        (gens::vec(sample_gen, 10..=80), gens::i32_range(-100..=100)),
        |_cx, (samples, jitter_seed)| {
            // 1. Variable dt including dt == 0 never produces NaN/Inf.
            let mut r = instinct::Instinct::default();
            let mut now = 0.0_f64;
            for (x, y, dt, near) in samples {
                now += dt;
                r.sample([x as f32, y as f32], now, near);
                assert!(r.weight().is_finite());
                for kind in [
                    instinct::Reaction::Stroke,
                    instinct::Reaction::Flinch,
                    instinct::Reaction::Inspect,
                    instinct::Reaction::Tickle,
                    instinct::Reaction::Hunt,
                    instinct::Reaction::Miss,
                    instinct::Reaction::Rise,
                ] {
                    assert!(r.age(now, kind).is_finite());
                }
            }
            // Non-finite inputs must be ignored cleanly.
            r.sample([f32::NAN, f32::INFINITY], now + 0.05, true);
            r.sample([120., 16.], f64::NAN, true);
            assert!(r.weight().is_finite());

            // 2. Micro-jitter (< 0.15 px) on the dorsal ridge must never trigger Stroke.
            let mut calm = instinct::Instinct::default();
            let mut t = 0.0_f64;
            for i in 0..60 {
                t += 0.016;
                let j = (((i + jitter_seed) & 1) as f32 - 0.5) * 0.1;
                calm.sample([120. + j, 16. + j], t, true);
                assert_ne!(
                    calm.current(),
                    Some(instinct::Reaction::Stroke),
                    "micro-jitter must not pet Huey"
                );
            }

            // 3. Flinch cooldown (> 2.0s) prevents immediate re-trigger.
            let mut flinch = instinct::Instinct::default();
            flinch.sample([405., 56.], 0.0, true);
            flinch.sample([275., 56.], 0.02, true);
            assert_eq!(flinch.current(), Some(instinct::Reaction::Flinch));
            let first_age = flinch.age(0.5, instinct::Reaction::Flinch);
            flinch.sample([405., 56.], 0.5, true);
            flinch.sample([275., 56.], 0.52, true);
            assert!(
                flinch.age(0.52, instinct::Reaction::Flinch) >= first_age,
                "flinch cooldown must hold within 2s"
            );
        },
    )
    .check();
}

#[tear_pbt::test]
fn glass_palette_parser_rejects_malformed_and_roundtrips_valid() {
    property(
        (
            gens::vec(gens::usize_range(0..=4), 1..=5),
            gens::usize_range(0..=4),
            gens::u32_range(0..=u32::MAX),
        ),
        |cx, (indices, sel_idx, bogus)| {
            // Build a valid distinct subset of glass::INKS.
            let mut history = Vec::new();
            for i in indices {
                let ink = glass::INKS[i];
                if !history.contains(&ink) {
                    history.push(ink);
                }
            }
            let selected = history[sel_idx % history.len()];
            let encoded = serde_json::to_string(&(&history, selected)).unwrap();
            assert_eq!(
                glass::parse_glass_palette(&encoded),
                Some((history.clone(), selected)),
                "valid palette round-trips"
            );

            // Duplicate entry must be rejected.
            let mut dup = history.clone();
            dup.push(history[0]);
            let dup_json = serde_json::to_string(&(&dup, selected)).unwrap();
            assert_eq!(glass::parse_glass_palette(&dup_json), None);

            // Selection not in history must be rejected.
            if let Some(&missing) = glass::INKS.iter().find(|c| !history.contains(c)) {
                let missing_json = serde_json::to_string(&(&history, missing)).unwrap();
                assert_eq!(glass::parse_glass_palette(&missing_json), None);
            }

            // Non-glasshouse / out-of-range RGB values must be rejected.
            if !glass::INKS.contains(&bogus) {
                cx.collect("bogus ink");
                let bad_json = serde_json::to_string(&(vec![bogus], bogus)).unwrap();
                assert_eq!(glass::parse_glass_palette(&bad_json), None);
            }

            // Malformed JSON and empty history must be rejected.
            for bad in [
                "",
                "{",
                "[]",
                "[[], 0]",
                r#"{"history":[1]}"#,
                "[[9491763,9491763],9491763]",
                "[[1,2,3,4,5,6],1]",
            ] {
                assert_eq!(glass::parse_glass_palette(bad), None);
            }
        },
    )
    .check();
}
