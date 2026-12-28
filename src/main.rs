//! Huey — desktop and studio share the same strike and material renderer.
mod companion;
mod demo;
#[cfg(not(target_arch = "wasm32"))]
mod desktop;
mod glass;
mod instinct;
mod motion;
use companion::{Activity, Companion};
mod render;
#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
mod sampler_stub;
#[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
mod smoke;
#[cfg(test)]
mod tear;
use motion::{Point, Pose};
use rune::machine::{Attempt, Seq};
#[cfg(not(target_arch = "wasm32"))]
use rune::{Align, OverlayInput, OverlayOptions, OverlayPlacement, OverlaySpec, ScreenEdge};
use rune::{App, AppSpec, Color, Cx, El, Key, KeyEvent, LiveRegion, Mods, TextStyle, Tx, el, text};

#[repr(C)]
struct Pick {
    x: f32,
    y: f32,
    rgb: i32,
}
#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
use sampler_stub::{huey_begin, huey_cursor, huey_menu, huey_pointer};
#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn huey_begin();
    fn huey_pointer(w: *mut f32, h: *mut f32) -> Pick;
    fn huey_cursor(width: *mut f32) -> Pick;
    fn huey_menu(shortcut: bool, icon: *const u8, len: usize);
}

const SIZE: (f32, f32) = (960., 540.);
const PALETTE_SIZE: usize = 6;
const COPY_CONFIRM_DURATION: f64 = 1.65;
pub(crate) const DROP_KEYS: [&str; 5] = ["drop-0", "drop-1", "drop-2", "drop-3", "drop-4"];
const BODY_KEYS: [&str; 4] = ["huey-0", "huey-1", "huey-2", "huey-3"];
const DROPS: [(Point, f32, u32); 5] = [
    ([715., 143.], 44., 0xff384e),
    ([833., 221.], 36., 0x2753ff),
    ([658., 331.], 39., 0xffad00),
    ([818., 342.], 28., 0xa63dff),
    ([598., 81.], 21., 0x90d533),
];
fn color(c: u32) -> Color {
    Color::srgb(c)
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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum CopyState {
    #[default]
    Idle,
    Pending {
        attempt: Attempt,
        ink: u32,
    },
    Confirmed {
        attempt: Attempt,
        ink: u32,
        at: f64,
        until: f64,
    },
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
    film_index: usize,
    copy_seq: Seq,
    copy_state: CopyState,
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
            film_index: 0,
            copy_seq: Seq::new(),
            copy_state: CopyState::Idle,
        }
    }
    fn studio(&self) -> bool {
        matches!(self.mode, Mode::Studio | Mode::Film)
    }
    fn age(&self) -> f32 {
        (self.time - self.shot) as f32
    }
    fn copy_until(&self) -> Option<f64> {
        match self.copy_state {
            CopyState::Confirmed { until, .. } => Some(until),
            _ => None,
        }
    }
    pub(crate) fn copied_visible(&self, now: f64) -> bool {
        matches!(self.copy_state, CopyState::Confirmed { until, .. } if now < until)
    }
    #[cfg(test)]
    fn copied_at(&self) -> Option<f64> {
        match self.copy_state {
            CopyState::Confirmed { at, .. } => Some(at),
            _ => None,
        }
    }
    fn resting(&self) -> bool {
        !self.studio()
            && !self.is_picking()
            && !self.is_carried()
            && (self.is_asleep()
                || (!self.pet.near
                    && self.time - self.pet.awake_at >= companion::IDLE_NAP_AFTER
                    && self.age() >= companion::IDLE_NAP_AFTER as f32))
    }
    fn active(&self) -> bool {
        self.is_picking()
            || self.time < self.glance_until
            || self.pet.animating(self.time)
            || self.dream().is_some()
            || self.recolor.is_some_and(|t| self.time - t < 0.56)
            || self.age() < 1.55
            || self.mode == Mode::Film
    }
    fn begin(&mut self, tx: &mut Tx) {
        let now = tx.clock();
        self.time = now;
        if self.begin_at(now) {
            self.schedule_wake(now, tx);
        }
    }
    pub(crate) fn begin_at(&mut self, now: f64) -> bool {
        if matches!(self.mode, Mode::Desktop | Mode::Demo | Mode::Glass)
            && !self.is_picking()
            && !self.pet.activity.has_grab()
            && self.age() >= 1.35
        {
            self.pet.wake(now);
            self.pet.cancel_turn();
            self.pet.instinct.reset();
            self.hovered = None;
            self.pet.activity = Activity::Picking { grab: None };
            // All native calls run on Rune's main event thread.
            #[cfg(not(target_arch = "wasm32"))]
            if self.mode == Mode::Desktop {
                unsafe { huey_begin() }
            }
            return true;
        }
        false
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
    fn finish_copy(&mut self, attempt: Attempt, ink: u32, ok: bool, tx: &mut Tx) {
        let now = tx.clock();
        self.time = now;
        if self.copy_state != (CopyState::Pending { attempt, ink }) {
            return;
        }
        if ok && self.selected == Some(ink) {
            let until = now + COPY_CONFIRM_DURATION;
            self.copy_state = CopyState::Confirmed {
                attempt,
                ink,
                at: now,
                until,
            };
            tx.wake_at(until);
            tx.announce(format!("Copied #{ink:06X}"), LiveRegion::Polite);
        } else {
            self.copy_state = CopyState::Idle;
        }
    }
    fn copy_hex(&mut self, tx: &mut Tx) {
        let now = tx.clock();
        self.time = now;
        if let Some(ink) = self.selected {
            let attempt = self.copy_seq.next();
            if self.mode == Mode::Glass {
                self.copy_state = CopyState::Pending { attempt, ink };
                tx.copy_then(format!("#{ink:06X}"), move |s: &mut Huey, result, tx| {
                    s.finish_copy(attempt, ink, result.is_ok(), tx);
                });
                return;
            }
            let until = now + COPY_CONFIRM_DURATION;
            self.copy_state = CopyState::Confirmed {
                attempt,
                ink,
                at: now,
                until,
            };
            tx.wake_at(until);
            if self.mode != Mode::Demo {
                tx.copy(format!("#{ink:06X}"));
                tx.announce(format!("Copied #{ink:06X}"), LiveRegion::Polite);
            }
        }
    }
    fn recall(&mut self, ink: u32, tx: &mut Tx) {
        let now = tx.clock();
        self.time = now;
        if self.selected != Some(ink) {
            self.from = self.to;
            self.to = rgb(ink);
            self.recolor = Some(now);
        }
        self.remember(ink);
        self.copy_hex(tx);
        self.schedule_wake(now, tx);
    }
    fn hover_ink(&mut self, ink: u32, center: Point, entered: bool, tx: &mut Tx) {
        let now = tx.clock();
        self.time = now;
        if self.hover_ink_at(ink, center, entered, now) {
            self.schedule_wake(now, tx);
        }
    }
    pub(crate) fn hover_ink_at(
        &mut self,
        ink: u32,
        center: Point,
        entered: bool,
        now: f64,
    ) -> bool {
        if entered && !self.is_asleep() && !self.is_carried() && !self.is_picking() {
            self.hovered = Some((ink, center));
        } else if self.hovered.is_some_and(|(c, _)| c == ink) {
            self.hovered = None;
        } else {
            return false;
        }
        self.glance_until = now + 0.52;
        true
    }
    fn strike(&mut self, p: Point, ink: u32, display_width: Option<f32>, tx: &mut Tx) {
        let now = tx.clock();
        self.time = now;
        if self.age() < 1.35 {
            return;
        }
        self.pet.instinct.reset();
        // Copy and save immediately, even when the tongue waits for a pivot.
        self.shot = display_width.map_or(now, |w| self.pet.face_sample(p[0], w, now));
        self.recolor = None;
        self.target = p;
        self.from = self.to;
        self.to = rgb(ink);
        if self.mode != Mode::Film {
            self.remember(ink);
            self.copy_hex(tx);
        }
        self.schedule_wake(now, tx);
    }
    fn receive(&mut self, p: Pick, width: f32, tx: &mut Tx) {
        let now = tx.clock();
        self.time = now;
        self.target = [p.x, p.y];
        match p.rgb {
            -2 => (), // the system loupe is still tracking
            rgb if (0..=0xffffff).contains(&rgb) => {
                self.pet.activity = Activity::Awake { grab: None };
                self.strike(self.target, rgb as u32, Some(width), tx);
            }
            _ => {
                self.pet.activity = Activity::Awake { grab: None };
                self.pet.instinct.react(instinct::Reaction::Miss, now);
                self.schedule_wake(now, tx);
            }
        }
    }
    fn poll(&mut self, t: f64, tx: &mut Tx) -> bool {
        let was_prompt = self.time < 4.;
        let was_copy = self.copied_visible(self.time);
        let sampling = self.is_picking();
        let was_near = self.pet.near;
        let was_resting = self.resting();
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
        if self.mode == Mode::Desktop && !self.is_picking() && !self.is_asleep() {
            let (mut w, mut h) = (0., 0.);
            let mouse = unsafe { huey_pointer(&mut w, &mut h) };
            self.watch([mouse.x, mouse.y], w, h);
        }
        if self.needs_pointer_poll()
            && let Some((point, w, h)) = self.preview_pointer
        {
            self.watch(point, w, h);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.is_picking() && self.mode == Mode::Desktop {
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
            self.schedule_wake(t, tx);
        }
        // Only rebuild the UI tree when UI-visible state changes; shader-only
        // motion is driven by Compositor::animating() and exact Tx::wake_at deadlines.
        turned
            || returning
            || (!moving && self.active())
            || was_near != self.pet.near
            || was_resting != self.resting()
            || sampling != self.is_picking()
            || was_prompt != (t < 4.)
            || was_copy != self.copied_visible(t)
    }
}

fn handle_key_capture(s: &mut Huey, e: &KeyEvent, tx: &mut Tx) -> bool {
    if s.is_picking() && e.key == Key::Escape {
        s.cancel_aim(tx);
        return true;
    }
    false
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
        root = root.on_pointer_move_local(move |s: &mut Huey, p, tx| {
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
    }
    if s.mode == Mode::Film {
        return root;
    }
    let ([x, y], width) = s.body(w, h);
    if s.studio() {
        root = root.on_pointer_move_local(move |s: &mut Huey, p, tx| {
            s.time = tx.clock();
            if s.age() > 0.68 {
                s.target = [(p.x - o[0]) / k, (p.y - o[1]) / k]
            }
        });
        for (i, (p, r, c)) in DROPS.iter().copied().enumerate() {
            let d = 2. * (r + 4.) * k;
            root = root.child(
                el().key(DROP_KEYS[i])
                    .role("button")
                    .focusable(true)
                    .label(format!("Pick #{c:06X}"))
                    .absolute(o[0] + p[0] * k - d / 2., o[1] + p[1] * k - d / 2.)
                    .size(d, d)
                    .radius(d / 2.)
                    .cursor(rune::Cursor::Pointer)
                    .on_press(move |s: &mut Huey, tx: &mut Tx| s.strike(p, c, None, tx)),
            );
        }
    } else {
        let down = if s.is_asleep() || s.resting() {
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
            let mut region = el()
                .absolute(
                    x + left * width,
                    y + (v + down * (i != 0) as u8 as f32) * width,
                )
                .size(a * width, b * width)
                .key(BODY_KEYS[i])
                .hit()
                .cursor(if s.mode == Mode::Glass {
                    rune::Cursor::Grab
                } else {
                    rune::Cursor::Default
                })
                .on_drag(move |s: &mut Huey, d, tx| {
                    tx.instant();
                    s.drag(d, w, h, tx);
                    if reduced && s.mode == Mode::Glass && !s.is_carried() {
                        s.pet.location = None;
                    }
                });
            if i == 1 {
                region = region
                    .role("button")
                    .focusable(true)
                    .label("Huey — drag to move, activate to wake or pick a color")
                    .on_key(|s: &mut Huey, e: &KeyEvent, tx: &mut Tx| {
                        let activate = e.mods == Mods::default()
                            && (e.key == Key::Enter || matches!(&e.key, Key::Text(t) if t == " "));
                        if activate {
                            s.activate_body(tx);
                            return true;
                        }
                        false
                    });
            } else {
                region = region.a11y_hidden();
            }
            root = root.child(region);
        }
    }
    if s.mode == Mode::Glass {
        return glass::controls(s, root, w, h);
    }
    if s.is_carried() {
        return root;
    }
    if !s.studio() && !s.is_picking() && (s.pet.near || s.is_asleep() || s.time < 4.) {
        root = root.child(s.pet.button(x, y));
    }
    if s.is_asleep() {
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
    if !s.is_picking() && !s.history.is_empty() {
        let mut swatches = rune::row()
            .role("radiogroup")
            .label("Saved colors")
            .items_center()
            .gap(6.);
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
            swatches = swatches.child(
                el().size(24., 24.)
                    .radius(12.)
                    .center()
                    .hit()
                    .key(format!("ink-{c}"))
                    .role("radio")
                    .focusable(true)
                    .checked(selected)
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
                    .on_hover_change(move |s: &mut Huey, entered, tx| {
                        s.hover_ink(c, center, entered, tx)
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
        bar = bar.child(swatches);
    }
    let caption = |msg: String| text(msg).font(TextStyle::new(13., 560.)).color(ink);
    bar = bar.child(if s.is_picking() {
        caption("Pick a pixel · Esc cancels".into())
            .role("status")
            .live_region(LiveRegion::Polite)
    } else if let Some(c) = s.selected {
        let copied = s.copied_visible(s.time);
        let msg = if copied {
            "Copied".into()
        } else {
            format!("#{c:06X}")
        };
        let label = if copied {
            format!("Copied #{c:06X}")
        } else {
            format!("Copy #{c:06X}")
        };
        el().key("copy-hex")
            .role("button")
            .focusable(true)
            .label(label)
            .hit()
            .min_w(66.)
            .h(30.)
            .center()
            .radius(15.)
            .cursor(rune::Cursor::Pointer)
            .hover_fill(ink.alpha(0.10))
            .press_fill(ink.alpha(0.18))
            .on_press(Huey::copy_hex)
            .child(caption(msg).live_region(LiveRegion::Polite).nowrap())
    } else {
        caption("Click Huey to pick".into())
    });
    if !s.history.is_empty() || s.is_picking() || s.time < 4. {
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
        panel.update(|s, tx| s.begin(tx));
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
            .on_key_capture(handle_key_capture)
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
        .on_key_capture(handle_key_capture)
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
            s.pet.activity = Activity::Picking { grab: None };
            s.receive(
                Pick {
                    x: 431.,
                    y: 250.,
                    rgb: 0xff9a34,
                },
                1440.,
                tx,
            );
            assert!(!s.is_picking());
            assert_eq!(s.to, rgb(0xff9a34));
            assert_eq!(s.target, [431., 250.]);
        });
        rt.frame(3.);
        rt.update(|s, tx| {
            s.pet.activity = Activity::Picking { grab: None };
            s.receive(
                Pick {
                    x: 560.,
                    y: 294.,
                    rgb: -2,
                },
                1440.,
                tx,
            );
            assert!(s.is_picking());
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
            assert!(!s.is_picking());
            assert_eq!(s.history, [0xff9a34]);
            assert_eq!(s.to, rgb(0xff9a34));
            assert_eq!(s.shot, 0.);
        });
    }

    #[test]
    fn out_of_range_ffi_rgb_cancels_safely() {
        let mut rt = Runtime::new(
            Huey::new(Mode::Desktop),
            view,
            (1440., 900.),
            Env::default(),
        );
        rt.frame(2.0);
        for bad in [-3, -100, 0x100_0000, i32::MAX, i32::MIN] {
            rt.update(|s, tx| {
                s.pet.activity = Activity::Picking { grab: None };
                s.receive(
                    Pick {
                        x: 200.,
                        y: 200.,
                        rgb: bad,
                    },
                    1440.,
                    tx,
                );
                assert!(!s.is_picking());
                assert!(s.history.is_empty());
            });
        }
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
        s.pet.activity = Activity::Picking { grab: None };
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
            assert_eq!(rt.state.copied_at(), Some(rt.clock()));
            assert_eq!(rt.state.history, [0xff9a34, 0x00ab04]);
            assert_eq!(rt.state.selected, Some(0x00ab04));
            assert_eq!(rt.state.to, rgb(0x00ab04));
            assert!(rt.state.recolor.is_none() && !rt.state.is_picking());
        }
    }

    #[test]
    fn stale_copy_attempt_cannot_clobber_newer_copy_state() {
        let mut rt = Runtime::new(glass::start(), view, SIZE, Env::default());
        rt.frame(1.0);
        rt.update(|s, tx| {
            let ink = s.selected.unwrap();
            let first = s.copy_seq.next();
            let second = s.copy_seq.next();
            s.copy_state = CopyState::Pending {
                attempt: second,
                ink,
            };
            // A late callback from `first` must be ignored even for the same color.
            s.finish_copy(first, ink, true, tx);
            assert_eq!(
                s.copy_state,
                CopyState::Pending {
                    attempt: second,
                    ink
                }
            );
            assert!(!s.copied_visible(tx.clock()));
            // The matching attempt confirms cleanly.
            s.finish_copy(second, ink, true, tx);
            assert!(s.copied_visible(tx.clock()));
        });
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
        s.time = s.recolor.unwrap() + 0.25;
        let u = Pose::default().frame(s, 1440., 900., 0.016, true, false);
        assert_eq!(u[5][2], 0.);
        assert!((0.3..0.7).contains(&u[5][3]));
    }

    #[test]
    fn escape_cancels_aim_and_body_keyboard_activation_works() {
        let mut rt = Runtime::new(glass::start(), view, SIZE, Env::default());
        rt.frame(1.5);
        rt.update(|s, tx| s.activate_body(tx));
        rt.frame(0.05);
        assert!(rt.state.is_picking());
        let mut consumed = false;
        rt.update(|s, tx| {
            consumed = handle_key_capture(
                s,
                &KeyEvent {
                    key: Key::Escape,
                    mods: Mods::default(),
                },
                tx,
            );
        });
        assert!(consumed);
        assert!(!rt.state.is_picking());
        // Put to sleep, then activate body via keyboard -> wakes without picking.
        rt.update(Companion::toggle);
        assert!(rt.state.is_asleep());
        rt.update(|s, tx| s.activate_body(tx));
        assert!(!rt.state.is_asleep() && !rt.state.is_picking());
    }

    #[test]
    fn glasshouse_settles_to_rest_without_infinite_rebuild_spin() {
        let mut rt = Runtime::new(glass::start(), view, SIZE, Env::default());
        rt.frame(0.);
        // Move the pointer once and leave it stationary.
        rt.pointer_move(500., 260.);
        rt.frame(0.05);
        assert!(rt.state.pet.near);
        let mut pose = Pose::default();
        let mut rebuilt_after_rest = false;
        let mut t = rt.clock();
        for _ in 0..400 {
            let dt = 0.05;
            t += dt;
            let mut rebuilt = false;
            rt.update(|s, tx| {
                rebuilt = s.poll(t, tx);
            });
            rt.frame(dt);
            pose.frame(&rt.state, SIZE.0, SIZE.1, dt as f32, false, false);
            if t > 14.0 && t < 20.0 && rebuilt {
                rebuilt_after_rest = true;
            }
        }
        assert!(rt.state.resting(), "Glasshouse must settle into resting");
        assert!(!rt.state.active(), "Glasshouse must stop active loop");
        assert!(!pose.animating(&rt.state), "Compositor must settle");
        assert!(!rebuilt_after_rest, "poll must not spin while resting");
    }

    #[test]
    fn headless_runtime_passes_a11y_audit_across_modes() {
        let mut desktop = Huey::new(Mode::Desktop);
        desktop.remember(0xff384e);
        desktop.remember(0x2753ff);
        let mut studio = Huey::new(Mode::Studio);
        studio.remember(0xffad00);

        for (name, state, size) in [
            ("desktop", desktop, (1440., 900.)),
            ("preview", Huey::new(Mode::Preview), SIZE),
            ("studio", studio, SIZE),
            ("glass", glass::start(), (1280., 800.)),
        ] {
            let mut rt = Runtime::new(state, view, size, Env::default());
            let clipboard = rune::clipboard::memory();
            rt.use_clipboard(&clipboard);
            rt.frame(0.);
            let issues = rt.a11y_audit();
            assert!(issues.is_empty(), "{name} default a11y issues: {issues:?}");

            // Check while "Copied" confirmation is active.
            if rt.state.selected.is_some() {
                rt.update(|s, tx| s.copy_hex(tx));
                rt.frame(0.05);
                let issues = rt.a11y_audit();
                assert!(issues.is_empty(), "{name} copied a11y issues: {issues:?}");
            }

            // Check while sleeping (where sleep button is visible).
            if matches!(rt.state.mode, Mode::Desktop | Mode::Preview | Mode::Glass) {
                rt.frame(1.5);
                rt.update(Companion::toggle);
                rt.frame(0.05);
                let issues = rt.a11y_audit();
                assert!(issues.is_empty(), "{name} asleep a11y issues: {issues:?}");
            }
        }
    }
}
