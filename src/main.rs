//! Huey — desktop and studio share the same strike and material renderer.
mod companion;
mod demo;
#[cfg(not(target_arch = "wasm32"))]
mod desktop;
mod glass;
mod instinct;
mod motion;
use companion::Companion;
mod render;
#[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
mod smoke;
#[cfg(test)]
mod tear;
use motion::{Point, Pose};
#[cfg(not(target_arch = "wasm32"))]
use rune::{Align, OverlayInput, OverlayOptions, OverlayPlacement, OverlaySpec, ScreenEdge};
use rune::{App, AppSpec, Color, Cx, El, TextStyle, Tx, el, text};
use std::time::Duration;

#[repr(C)]
struct Pick {
    x: f32,
    y: f32,
    rgb: i32,
}
#[cfg(not(target_arch = "wasm32"))]
unsafe extern "C" {
    fn huey_begin();
    fn huey_pointer(w: *mut f32, h: *mut f32) -> Pick;
    fn huey_cursor(width: *mut f32) -> Pick;
    fn huey_menu(shortcut: bool, icon: *const u8, len: usize);
}

const SIZE: (f32, f32) = (960., 540.);
const PALETTE_SIZE: usize = 6;
const DROPS: [(Point, f32, u32); 5] = [
    ([715., 143.], 44., 0xff384e),
    ([833., 221.], 36., 0x2753ff),
    ([658., 331.], 39., 0xffad00),
    ([818., 342.], 28., 0xa63dff),
    ([598., 81.], 21., 0x90d533),
];
fn color(c: u32) -> Color {
    rune::color::hex(&format!("#{c:06X}")).unwrap()
}
fn rgb(c: u32) -> [f32; 4] {
    [
        (c >> 16) as f32 / 255.,
        ((c >> 8) & 255) as f32 / 255.,
        (c & 255) as f32 / 255.,
        1.,
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // Native recording modes share the same rig.
enum Mode {
    Desktop,
    Preview,
    Demo,
    Studio,
    Film,
    Glass,
}

struct Huey {
    pet: Companion,
    #[cfg(not(target_arch = "wasm32"))]
    saver: Option<std::sync::Arc<desktop::Saver>>,
    mode: Mode,
    time: f64,
    shot: f64,
    from: [f32; 4],
    to: [f32; 4],
    target: Point,
    feeding: Option<usize>,
    preview_pointer: Option<(Point, f32, f32)>,
    history: Vec<u32>,
    selected: Option<u32>,
    hovered: Option<(u32, Point)>,
    glance_until: f64,
    recolor: Option<f64>,
    picking: bool,
    film_index: usize,
    copied: f64,
    idle_frame: f64,
}

impl Huey {
    fn new(mode: Mode) -> Self {
        Self {
            pet: Companion::default(),
            #[cfg(not(target_arch = "wasm32"))]
            saver: None,
            mode,
            time: 0.,
            shot: -2.,
            from: [0.; 4],
            to: [0.; 4],
            target: DROPS[0].0,
            feeding: None,
            preview_pointer: None,
            history: vec![],
            selected: None,
            hovered: None,
            glance_until: 0.,
            recolor: None,
            picking: false,
            film_index: 0,
            copied: -10.,
            idle_frame: -1.,
        }
    }
    fn studio(&self) -> bool {
        matches!(self.mode, Mode::Studio | Mode::Film)
    }
    fn age(&self) -> f32 {
        (self.time - self.shot) as f32
    }
    fn resting(&self) -> bool {
        !self.studio()
            && !self.picking
            && !self.pet.carried
            && (self.pet.asleep
                || (!self.pet.near && self.time - self.pet.awake_at >= 12. && self.age() >= 12.))
    }
    fn active(&self) -> bool {
        self.picking
            || self.time < self.glance_until
            || self.pet.animating(self.time)
            || self.dream().is_some()
            || self.recolor.is_some_and(|t| self.time - t < 0.56)
            || self.age() < 1.55
            || self.mode == Mode::Film
    }
    fn begin(&mut self) {
        if matches!(self.mode, Mode::Desktop | Mode::Demo | Mode::Glass)
            && !self.picking
            && self.pet.grab.is_none()
            && self.age() >= 1.35
        {
            self.pet.wake(self.time);
            self.pet.cancel_turn();
            self.pet.instinct.reset();
            self.hovered = None;
            self.picking = true;
            // All native calls run on Rune's main event thread.
            #[cfg(not(target_arch = "wasm32"))]
            if self.mode == Mode::Desktop {
                unsafe { huey_begin() }
            }
        }
    }
    fn remember(&mut self, ink: u32) {
        if !self.history.contains(&ink) {
            self.history.insert(0, ink);
            self.history.truncate(PALETTE_SIZE);
        }
        self.selected = Some(ink);
        #[cfg(not(target_arch = "wasm32"))]
        self.save_desktop();
        #[cfg(target_arch = "wasm32")]
        glass::save(self);
    }
    fn copy_hex(&mut self, tx: &mut Tx) {
        if let Some(ink) = self.selected {
            if self.mode == Mode::Glass {
                tx.copy_then(format!("#{ink:06X}"), move |s: &mut Huey, result, _| {
                    if result.is_ok() && s.selected == Some(ink) {
                        s.copied = s.time;
                    }
                });
                return;
            }
            self.copied = self.time;
            if self.mode != Mode::Demo {
                tx.copy(format!("#{ink:06X}"));
            }
        }
    }
    fn recall(&mut self, ink: u32, tx: &mut Tx) {
        if self.selected != Some(ink) {
            self.from = self.to;
            self.to = rgb(ink);
            self.recolor = Some(self.time);
        }
        self.remember(ink);
        self.copy_hex(tx);
    }
    fn hover_ink(&mut self, ink: u32, center: Point, entered: bool) {
        if entered && !self.pet.asleep && !self.pet.carried && !self.picking {
            self.hovered = Some((ink, center));
        } else if self.hovered.is_some_and(|(c, _)| c == ink) {
            self.hovered = None;
        } else {
            return;
        }
        self.glance_until = self.time + 0.52;
    }
    fn strike(&mut self, p: Point, ink: u32, display_width: Option<f32>, tx: &mut Tx) {
        if self.age() < 1.35 {
            return;
        }
        self.pet.instinct.reset();
        // Copy and save immediately, even when the tongue waits for a pivot.
        self.shot = display_width.map_or(self.time, |w| self.pet.face_sample(p[0], w, self.time));
        self.recolor = None;
        self.target = p;
        self.from = self.to;
        self.to = rgb(ink);
        if self.mode != Mode::Film {
            self.remember(ink);
            self.copy_hex(tx);
        }
    }
    fn receive(&mut self, p: Pick, width: f32, tx: &mut Tx) {
        self.target = [p.x, p.y];
        match p.rgb {
            -2 => (), // the system loupe is still tracking
            -1 => {
                self.picking = false;
                self.pet.instinct.react(instinct::Reaction::Miss, self.time);
            }
            rgb => {
                self.picking = false;
                self.strike(self.target, rgb as u32, Some(width), tx);
            }
        }
    }
    fn poll(&mut self, t: f64, tx: &mut Tx) -> bool {
        let was_prompt = self.time < 4.;
        let was_copy = self.time - self.copied < 1.65;
        let sampling = self.picking;
        let was_near = self.pet.near;
        let moving = self.active();
        let returning = self.mode == Mode::Glass
            && self
                .pet
                .landed
                .is_some_and(|start| self.time - start < f64::from(glass::RETURN_TIME));
        let turned = self.pet.advance_turn(self.time, t);
        self.time = t;
        if self.age() >= 1.35 {
            self.feeding = None;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.mode == Mode::Desktop && !self.picking && !self.pet.asleep {
            let (mut w, mut h) = (0., 0.);
            let mouse = unsafe { huey_pointer(&mut w, &mut h) };
            self.watch([mouse.x, mouse.y], w, h);
        }
        if let Some((point, w, h)) = self.preview_pointer {
            self.watch(point, w, h);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.picking && self.mode == Mode::Desktop {
            let mut width = 0.;
            let pick = unsafe { huey_cursor(&mut width) };
            self.receive(pick, width, tx);
        }
        if self.mode == Mode::Film {
            // A reproducible close-up for Rune's virtual-clock recorder.
            let i = self.film_index;
            if let Some(&j) = [0, 1, 3, 2, 4].get(i) {
                let (p, _, ink) = DROPS[j];
                let until = 0.76 + i as f64 * 1.95 - t;
                if until < 0.58 {
                    self.target = p;
                }
                if until <= 0. {
                    self.strike(p, ink, None, tx);
                    self.film_index += 1;
                    if j == 4 {
                        self.to = [0.; 4];
                    } // return to the original lime skin
                }
            }
        }
        if !self.active() {
            // Sleep after the occasional idle saccade. No idle full-speed loop.
            if self.resting() && self.time - self.copied > 2. {
                tx.wake_after(self.next_sleep_check());
                return moving
                    || was_near != self.pet.near
                    || sampling != self.picking
                    || was_copy != (t - self.copied < 1.65);
            }
            // Redraw the custom compositor on an idle timer even when none
            // of the toolkit's own elements have changed.
            tx.wake_after(Duration::from_millis(80));
            if t - self.idle_frame >= 0.075 {
                self.idle_frame = t;
                return true;
            }
        }
        // While shooting only the GPU needs to advance. During a return,
        // keep the grab regions on the moving body through the final frame.
        turned
            || returning
            || !moving && self.active()
            || was_near != self.pet.near
            || sampling != self.picking
            || was_prompt != (t < 4.)
            || was_copy != (t - self.copied < 1.65)
    }
}

fn placement(studio: bool, w: f32, h: f32) -> (Point, f32) {
    if studio {
        let scale = (w / SIZE.0).min(h / SIZE.1);
        ([(w - 960. * scale) / 2., (h - 540. * scale) / 2.], scale)
    } else {
        ([0., 0.], 1.)
    }
}
fn view(s: &Huey, cx: &mut Cx<Huey>) -> El {
    let (w, h) = cx.window_size();
    let scene = controls(s, w, h, cx.system_reduced_motion());
    #[cfg(not(target_arch = "wasm32"))]
    if s.mode == Mode::Glass && rune::is_headless() {
        return demo::glasshouse(s, scene, w, h);
    }
    if s.mode == Mode::Demo {
        demo::stage(s, scene, w, h)
    } else {
        scene
    }
}

fn controls(s: &Huey, w: f32, h: f32, reduced: bool) -> El {
    let (o, k) = placement(s.studio(), w, h);
    let mut root = el().size(w, h);
    if matches!(s.mode, Mode::Preview | Mode::Glass) {
        root = root.on_pointer_move_local(move |s: &mut Huey, p, _| {
            s.preview_pointer = Some(([p.x, p.y], w, h));
            if s.picking {
                s.target = [p.x, p.y];
            }
        });
    }
    if s.mode == Mode::Film {
        return root;
    }
    let ([x, y], width) = s.body(w, h);
    if s.studio() {
        root = root.on_pointer_move_local(move |s: &mut Huey, p, _| {
            if s.age() > 0.68 {
                s.target = [(p.x - o[0]) / k, (p.y - o[1]) / k]
            }
        });
        for (i, (p, r, c)) in DROPS.iter().copied().enumerate() {
            let d = 2. * (r + 4.) * k;
            root = root.child(
                el().key(format!("drop-{i}"))
                    .label(format!("Pick #{c:06X}"))
                    .absolute(o[0] + p[0] * k - d / 2., o[1] + p[1] * k - d / 2.)
                    .size(d, d)
                    .radius(d / 2.)
                    .cursor(rune::Cursor::Pointer)
                    .on_press(move |s: &mut Huey, tx: &mut Tx| s.strike(p, c, None, tx)),
            );
        }
    } else {
        let down = if s.pet.asleep || s.resting() {
            0.088
        } else {
            0.
        };
        // Only Huey and his palette receive clicks. Everything else passes through.
        for (i, [u, v, a, b]) in [
            [0., 0.20, 0.2, 0.26],
            [0.2, 0.13, 0.44, 0.18],
            [0.63, 0.05, 0.34, 0.19],
            [0.39, 0.05, 0.25, 0.09],
        ]
        .iter()
        .copied()
        .enumerate()
        {
            let left = if s.pet.left { 1. - u - a } else { u };
            root = root.child(
                el().absolute(
                    x + left * width,
                    y + (v + down * (i != 0) as u8 as f32) * width,
                )
                .size(a * width, b * width)
                .key(format!("huey-{i}"))
                .hit()
                .label("Drag to move Huey, click to wake or pick a color")
                .cursor(if s.mode == Mode::Glass {
                    rune::Cursor::Grab
                } else {
                    rune::Cursor::Default
                })
                .on_drag(move |s: &mut Huey, d, tx| {
                    tx.instant();
                    s.drag(d, w, h);
                    if reduced && s.mode == Mode::Glass && !s.pet.carried {
                        s.pet.location = None;
                    }
                }),
            );
        }
    }
    if s.mode == Mode::Glass {
        return glass::controls(s, root, w, h);
    }
    if s.pet.carried {
        return root;
    }
    if !s.studio() && !s.picking && (s.pet.near || s.pet.asleep || s.time < 4.) {
        root = root.child(s.pet.button(x, y));
    }
    if s.pet.asleep {
        return root;
    }
    let (bx, by) = if s.studio() {
        (o[0] + x * k, o[1] + 458. * k)
    } else {
        (x + 6., y + width * 0.50 + 5.)
    };
    if s.studio() && s.history.is_empty() {
        return root.child(
            text("Click a droplet to sample its color")
                .absolute(bx, by + 10.)
                .font(TextStyle::new(14., 490.))
                .color(color(0x5e5c54)),
        );
    }
    let ink = Color::WHITE;
    let mut bar = rune::row()
        .items_center()
        .gap(6.)
        .h(38.)
        .px(10.)
        .radius(19.)
        .fill(color(0x191c1b).alpha(0.94))
        .shadow(3., 10., Color::BLACK.alpha(0.15));
    if !s.picking {
        for (i, &c) in s.history.iter().enumerate() {
            let center = [
                (bx + 22. + i as f32 * 30. - o[0]) / k,
                (by + 19. - o[1]) / k,
            ];
            let selected = s.selected == Some(c);
            let hovered = s.hovered.is_some_and(|(ink, _)| ink == c);
            let d = if selected {
                17.
            } else if hovered {
                24.
            } else {
                21.
            };
            bar = bar.child(
                el().size(24., 24.)
                    .radius(12.)
                    .center()
                    .hit()
                    .key(format!("ink-{c}"))
                    .border(1.7, Color::WHITE.alpha(if selected { 1. } else { 0. }))
                    .label(format!(
                        "{} #{c:06X}",
                        if selected {
                            "Selected"
                        } else {
                            "Wear and copy"
                        }
                    ))
                    .cursor(rune::Cursor::Pointer)
                    .on_hover_change(move |s: &mut Huey, entered, _| {
                        s.hover_ink(c, center, entered)
                    })
                    .on_press(move |s: &mut Huey, tx: &mut Tx| s.recall(c, tx))
                    .child(
                        el().size(d, d)
                            .radius(d / 2.)
                            .fill(color(c))
                            .border(0.7, Color::WHITE.alpha(0.35)),
                    ),
            );
        }
    }
    let caption = |msg: String| text(msg).font(TextStyle::new(13., 560.)).color(ink);
    bar = bar.child(if s.picking {
        caption("Pick a pixel · Esc cancels".into())
    } else if let Some(c) = s.selected {
        let msg = if s.time - s.copied < 1.65 {
            "Copied".into()
        } else {
            format!("#{c:06X}")
        };
        el().key("copy-hex")
            .label(format!("Copy #{c:06X}"))
            .hit()
            .min_w(66.)
            .h(30.)
            .center()
            .radius(15.)
            .cursor(rune::Cursor::Pointer)
            .hover_fill(ink.alpha(0.10))
            .press_fill(ink.alpha(0.18))
            .on_press(Huey::copy_hex)
            .child(caption(msg).nowrap())
    } else {
        caption("Click Huey to pick".into())
    });
    if !s.history.is_empty() || s.picking || s.time < 4. {
        root = root.child(bar.absolute(bx, by));
    }
    root
}

#[cfg(not(target_arch = "wasm32"))]
static MENU_PANEL: std::sync::OnceLock<rune::OverlayHandle<Huey>> = std::sync::OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
extern "C" fn huey_pick() {
    if let Some(panel) = MENU_PANEL.get() {
        panel.update(|s, _| s.begin());
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    if has("--glasshouse") || has("--studio") || has("--film") || rune::is_headless() {
        let spec = AppSpec {
            poll: Some(Huey::poll),
            min_size: Some((640., 360.)),
            ..AppSpec::new(
                "Huey",
                SIZE,
                || {
                    if std::env::args().any(|a| a == "--glasshouse") {
                        return glass::start();
                    }
                    if std::env::args().any(|a| a == "--showcase") {
                        return demo::start();
                    }
                    Huey::new(if std::env::args().any(|a| a == "--desk") {
                        Mode::Preview
                    } else if std::env::args().any(|a| a == "--film") {
                        Mode::Film
                    } else {
                        Mode::Studio
                    })
                },
                view,
            )
        };
        App::new(spec)
            .srgb_blend(false)
            .compositor(render::Scene::default())
            .run();
        return;
    }
    let mut app = App::new(AppSpec::new("Huey", (300., 220.), || (), |_, _| el()))
        .windowless()
        .accessory();
    let overlay = OverlaySpec::new("Huey", SIZE, view)
        .edge(ScreenEdge::Top)
        .align(Align::Start)
        .interactive(true)
        .options(OverlayOptions {
            placement: Some(OverlayPlacement::FullScreen),
            input: OverlayInput::Regions,
            ..Default::default()
        })
        .compositor(render::Scene::default())
        .poll(Huey::poll);
    let mut desktop = Huey::new(Mode::Desktop);
    let smoke_dir = (cfg!(debug_assertions) && has("--smoke"))
        .then(|| tempfile::tempdir().expect("private smoke test directory"));
    if let Some(dir) = &smoke_dir {
        desktop.restore(dir.path().join("desktop.json"));
    } else if let Some(home) = std::env::home_dir() {
        desktop.restore(home.join("Library/Application Support/Huey/desktop.json"));
    }
    // AppKit can terminate without unwinding the main event loop.
    if let Some(saver) = desktop.saver.clone() {
        app = app.on_display_close(move || {
            saver.finish();
            #[cfg(debug_assertions)]
            if let Some(dir) = smoke_dir {
                smoke::verify_saved(dir);
            }
        });
    }
    let panel = app.overlay(overlay, desktop);
    let handle = app.handle();
    assert!(MENU_PANEL.set(panel.clone()).is_ok());
    app.handle().update(move |_, _| {
        let shortcut =
            handle.register_shortcut("ctrl+shift+h".parse().unwrap(), |_, _| huey_pick());
        if let Err(e) = &shortcut {
            eprintln!("Huey shortcut unavailable: {e:?}");
        }
        let icon = include_bytes!("../assets/menu/perch.svg");
        unsafe { huey_menu(shortcut.is_ok(), icon.as_ptr(), icon.len()) };
    });
    #[cfg(debug_assertions)]
    if has("--smoke") {
        smoke::verify(panel.clone(), app.handle());
    }
    panel.show();
    app.run();
}

#[cfg(target_arch = "wasm32")]
fn main() {
    let spec = AppSpec {
        poll: Some(Huey::poll),
        ..AppSpec::new("Huey", SIZE, glass::start, view)
    };
    App::new(spec)
        .srgb_blend(false)
        .compositor(render::Scene::default())
        .on_key_capture(|s, e, _| {
            if s.picking && e.key == rune::Key::Escape {
                s.cancel_aim();
                return true;
            }
            false
        })
        .canvas_id("display")
        .run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[cfg(target_os = "macos")]
    #[test]
    fn metal_renders_the_chameleon_and_glasshouse_behind_the_controls() {
        let mut scene = App::new(AppSpec::new("Huey", SIZE, glass::start, view))
            .srgb_blend(false)
            .compositor(render::Scene::default())
            .headless_stepper(Default::default())
            .unwrap();
        let (frame, _) = scene.step_and_read_rgba().unwrap();
        // The controls can render even when Metal drops the custom draw calls.
        // Check the lime skin above the palette and the light glass behind it.
        let mut skin = 0;
        let mut glass = 0;
        for y in 0..380 {
            for &[r, g, b, _] in frame.row(y).unwrap().as_chunks::<4>().0 {
                skin += usize::from(g > r.saturating_add(30) && g > b.saturating_add(50));
                glass += usize::from(r > 180 && g > 170 && b > 140);
            }
        }
        assert!(skin > 3_000, "missing chameleon: {skin} green pixels");
        assert!(glass > 100_000, "missing glasshouse: {glass} light pixels");
    }

    #[test]
    fn history_keeps_six_distinct_colors_in_stable_slots() {
        let mut s = Huey::new(Mode::Studio);
        for c in 1..=8 {
            s.remember(c);
        }
        s.remember(4);
        assert_eq!(s.history, [8, 7, 6, 5, 4, 3]);
        assert_eq!(s.selected, Some(4));
        assert_eq!(rgb(0xff0080), [1., 0., 128. / 255., 1.]);
    }

    #[test]
    fn desktop_only_responds_on_the_pet_and_swatches() {
        let mut s = Huey::new(Mode::Desktop);
        s.remember(0xdeface);
        let mut rt = Runtime::new(s, view, (1440., 900.), Env::default());
        rt.frame(0.);
        let pick = rune::Pick::new().interactive(true);
        assert!(
            rt.element_at_with(251., 690., pick)
                .unwrap()
                .key()
                .unwrap()
                .starts_with("huey-")
        );
        assert!(rt.element_at_with(800., 400., pick).is_none());
        assert!(
            rt.element_at_with(48., 812., pick)
                .unwrap()
                .key()
                .unwrap()
                .starts_with("ink-")
        );
    }
    #[test]
    fn resize_preserves_aim_and_hit_testing() {
        for (w, h) in [(960., 540.), (1280., 720.), (900., 800.)] {
            let mut rt = Runtime::new(Huey::new(Mode::Studio), view, (w, h), Env::default());
            rt.frame(0.);
            let (o, k) = placement(true, w, h);
            let ([x, y], _, c) = DROPS[1];
            let (x, y) = (o[0] + x * k, o[1] + y * k);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.01);
            assert_eq!(rt.state.history, vec![c]);
            assert_eq!(rt.state.target, DROPS[1].0);
        }
    }
    #[test]
    fn lock_contact_return_and_pigment_wave() {
        let mut s = Huey::new(Mode::Studio);
        s.shot = 0.;
        let mut pose = Pose::default();
        for (time, gape, reach, pigment) in [
            (0., 0., 0., 0.),
            (0.32, 1., 1., 0.),
            (0.61, 0., 0., 0.122),
            (1.4, 0., 0., 1.),
        ] {
            s.time = time;
            let u = pose.frame(&s, 960., 540., 0.016, true, false);
            assert_eq!(u[4][1], gape);
            assert_eq!(u[5][2], reach);
            assert!((u[5][3] - pigment).abs() < 0.001);
            assert!(u.into_iter().flatten().all(f32::is_finite));
        }
    }

    #[test]
    fn cancelled_pick_preserves_skin_and_history() {
        let mut rt = Runtime::new(
            Huey::new(Mode::Desktop),
            view,
            (1440., 900.),
            Env::default(),
        );
        rt.update(|s, tx| {
            s.picking = true;
            s.receive(
                Pick {
                    x: 431.,
                    y: 250.,
                    rgb: 0xff9a34,
                },
                1440.,
                tx,
            );
            assert!(!s.picking);
            assert_eq!(s.to, rgb(0xff9a34));
            assert_eq!(s.target, [431., 250.]);
            s.time = 3.;
            s.picking = true;
            s.receive(
                Pick {
                    x: 560.,
                    y: 294.,
                    rgb: -2,
                },
                1440.,
                tx,
            );
            assert!(s.picking);
            assert_eq!(s.target, [560., 294.]);
            s.receive(
                Pick {
                    x: 560.,
                    y: 294.,
                    rgb: -1,
                },
                1440.,
                tx,
            );
            assert!(!s.picking);
            assert_eq!(s.history, [0xff9a34]);
            assert_eq!(s.to, rgb(0xff9a34));
            assert_eq!(s.shot, 0.);
        });
    }

    #[test]
    fn asleep_and_reduced_motion() {
        let mut s = Huey::new(Mode::Desktop);
        let mut pose = Pose::default();
        s.time = 18.;
        for _ in 0..10 {
            pose.frame(&s, 1280., 720., 0.08, true, false);
        }
        assert!(s.resting());
        assert_eq!(pose.frame(&s, 1280., 720., 0.08, true, false)[3][3], 1.);
        s.picking = true;
        assert!(s.active() && !s.resting());
        s.shot = s.time - 0.31;
        let u = pose.frame(&s, 1280., 720., 0.016, true, true);
        assert_eq!(u[4], [0.; 4]);
        assert_eq!(u[5][2..], [0., 1.]);
    }

    #[test]
    fn hex_button_copies_the_selection_without_recoloring_or_reordering() {
        let mut s = Huey::new(Mode::Desktop);
        s.remember(0x00ab04);
        s.remember(0xff9a34);
        s.remember(0x00ab04);
        s.to = rgb(0x00ab04);
        let mut rt = Runtime::new(s, view, (1440., 900.), Env::default());
        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);
        rt.frame(0.);
        // The same target stays clickable while the confirmation is visible.
        for t in [0.1, 0.2] {
            rt.update(|_, tx| tx.copy("unrelated"));
            rt.pointer_down(133., 812.);
            rt.pointer_up(133., 812.);
            rt.frame(t);
            assert_eq!(
                clipboard.text().as_deref().map(String::as_str),
                Some("#00AB04")
            );
            assert_eq!(rt.state.copied, rt.state.time);
            assert_eq!(rt.state.history, [0xff9a34, 0x00ab04]);
            assert_eq!(rt.state.selected, Some(0x00ab04));
            assert_eq!(rt.state.to, rgb(0x00ab04));
            assert!(rt.state.recolor.is_none() && !rt.state.picking);
        }
    }

    #[test]
    fn hovering_aims_the_eye_without_wearing_or_copying_the_swatch() {
        let mut s = Huey::new(Mode::Desktop);
        s.remember(0xff2080);
        s.remember(0x3568e4);
        s.to = rgb(0x3568e4);
        let mut rt = Runtime::new(s, view, SIZE, Env::default());
        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);
        rt.frame(0.);
        rt.pointer_move(82., 454.);
        rt.frame(0.1);
        let mut pose = Pose::default();
        let u = pose.frame(&rt.state, 960., 540., 0.1, true, false);
        assert_eq!(&u[5][..2], &[82., 454.]);
        assert!(u[3][1] > 0., "look down at the swatch");
        assert_eq!(u[7], rgb(0x3568e4));
        assert_eq!(u[5][3], 1.);
        assert_eq!(rt.state.selected, Some(0x3568e4));
        assert!(rt.state.recolor.is_none());
        assert!(clipboard.text().is_none());
        rt.pointer_move(412., 150.);
        rt.frame(0.2);
        assert!(rt.state.hovered.is_none());
        assert_eq!(rt.state.selected, Some(0x3568e4));
        assert_eq!(rt.state.to, rgb(0x3568e4));
        assert!(clipboard.text().is_none());
    }

    #[test]
    fn recall_recolors_without_reordering_or_firing_the_tongue() {
        let mut s = Huey::new(Mode::Desktop);
        s.remember(0x3568e4);
        s.remember(0xff9a34);
        s.to = rgb(0xff9a34);
        let mut rt = Runtime::new(s, view, (1440., 900.), Env::default());
        rt.frame(0.);
        rt.pointer_down(82., 812.);
        rt.pointer_up(82., 812.);
        rt.frame(0.1);
        let s = &mut rt.state;
        assert_eq!(s.history, [0xff9a34, 0x3568e4]);
        assert_eq!(s.selected, Some(0x3568e4));
        assert_eq!(s.from, rgb(0xff9a34));
        assert_eq!(s.to, rgb(0x3568e4));
        s.time = 0.25;
        let u = Pose::default().frame(s, 1440., 900., 0.016, true, false);
        assert_eq!(u[5][2], 0.);
        assert!((0.3..0.7).contains(&u[5][3]));
    }
}
