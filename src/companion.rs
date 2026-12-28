//! Desktop interaction lives in screen points. A drag retains its original
//! grab point, even when the hit region moves under the captured pointer.
use crate::{Huey, Mode, Point, glass};
use rune::{Color, Cursor, Drag, El, Icon, Phase, Tx, el, icon};

const WIDTH: f32 = 268.;
pub(crate) const TURN_PIVOT: f64 = 0.21;
const SLOP: f32 = 4.;
const DOZE_START: f64 = 10.45;
pub(crate) const IDLE_NAP_AFTER: f64 = 12.;
pub(crate) const GLASS_NEAR_TIMEOUT: f64 = 3.;
const DREAM_AFTER: f64 = 11.;
const DREAM_PERIOD: f64 = 27.;
const DREAM_LENGTH: f64 = 1.4;
pub(super) const MOON: Icon = Icon {
    name: "huey-moon",
    view: 24.,
    body: r#"<path fill="currentColor" d="M21.5 14.2A10 10 0 0 1 9.8 2.5a9.9 9.9 0 1 0 11.7 11.7Z"/><path fill="currentColor" d="M16 3l1 3 3 1-3 1-1 3-1-3-3-1 3-1Z"/>"#,
};
pub(super) const SUN: Icon = Icon {
    name: "huey-sun",
    view: 24.,
    body: r#"<circle fill="currentColor" cx="12" cy="12" r="5"/><path stroke="currentColor" stroke-width="1.8" stroke-linecap="round" d="M12 1V4M12 20V23M1 12H4M20 12H23M4 4L6 6M18 18L20 20M4 20L6 18M18 6L20 4"/>"#,
};

/// Mutually exclusive companion lifecycle states.
///
/// Illegal combinations such as `picking && carried`, `asleep && picking`,
/// `asleep && carried`, or `carried` without a grab origin are unrepresentable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Activity {
    Awake { grab: Option<Point> },
    Picking { grab: Option<Point> },
    Carried { grab: Point },
    Asleep { since: f64, grab: Option<Point> },
}

impl Default for Activity {
    fn default() -> Self {
        Self::Awake { grab: None }
    }
}

impl Activity {
    pub const fn is_picking(self) -> bool {
        matches!(self, Self::Picking { .. })
    }

    pub const fn is_carried(self) -> bool {
        matches!(self, Self::Carried { .. })
    }

    pub const fn is_asleep(self) -> bool {
        matches!(self, Self::Asleep { .. })
    }

    pub const fn sleep_since(self) -> Option<f64> {
        match self {
            Self::Asleep { since, .. } => Some(since),
            _ => None,
        }
    }

    pub const fn grab(self) -> Option<Point> {
        match self {
            Self::Awake { grab } | Self::Picking { grab } | Self::Asleep { grab, .. } => grab,
            Self::Carried { grab } => Some(grab),
        }
    }

    pub const fn has_grab(self) -> bool {
        self.grab().is_some()
    }
}

pub struct Companion {
    pub instinct: crate::instinct::Instinct,
    pub activity: Activity,
    pub left: bool,
    behind_since: Option<f64>,
    pub turn_at: Option<f64>,
    pub(super) location: Option<Point>,
    pub near: bool,
    pub awake_at: f64,
    pub landed: Option<f64>,
    follow_until: f64,
    last_pointer: Option<Point>,
    pointer_moved_at: f64,
}

impl Default for Companion {
    fn default() -> Self {
        Self {
            instinct: crate::instinct::Instinct::default(),
            activity: Activity::default(),
            left: false,
            behind_since: None,
            turn_at: None,
            location: None,
            near: false,
            awake_at: 0.,
            landed: None,
            follow_until: 0.,
            last_pointer: None,
            pointer_moved_at: -100.,
        }
    }
}

impl Companion {
    pub fn direction(&self) -> f32 {
        if self.left { -1. } else { 1. }
    }

    pub fn behind_deadline(&self) -> Option<f64> {
        self.behind_since.map(|since| since + 0.68)
    }

    fn notice(&mut self, local: Point, now: f64, near: bool) {
        if self.turn_at.is_some_and(|t| now - t < 0.6) {
            return;
        }
        let [x, y] = local;
        // A little room inside the tail lets Huey turn even at the screen edge.
        if near && x < 11. && (-35.0..132.).contains(&y) {
            let since = *self.behind_since.get_or_insert(now);
            if now - since >= 0.68 {
                self.turn_at = Some(now);
                self.behind_since = None;
                self.instinct.reset();
            }
        } else {
            self.behind_since = None;
        }
        self.instinct.sample(local, now, near);
    }

    pub fn face_sample(&mut self, x: f32, width: f32, now: f64) -> f64 {
        let center = self.position(width, 0.)[0] + WIDTH * 0.5;
        self.face_target(x, center, now)
    }
    pub fn face_target(&mut self, x: f32, center: f32, now: f64) -> f64 {
        if (x - center) * self.direction() < 0. {
            self.turn_at = Some(now);
            self.behind_since = None;
            return now + TURN_PIVOT;
        }
        now
    }

    pub fn advance_turn(&mut self, previous: f64, now: f64) -> bool {
        let pivot = self.turn_at.map(|t| t + TURN_PIVOT);
        if pivot.is_some_and(|t| previous < t && now >= t) {
            self.left = !self.left;
            return true;
        }
        false
    }

    pub fn cancel_turn(&mut self) {
        self.turn_at = None;
        self.behind_since = None;
    }

    pub fn animating(&self, now: f64) -> bool {
        self.activity.is_carried()
            || self.turn_at.is_some_and(|t| now - t < 0.69)
            || self.instinct.moving(now)
            || now < self.follow_until
            || self.landed.is_some_and(|t| now - t < 0.52)
    }

    pub fn wake(&mut self, now: f64) {
        if self.activity.sleep_since().is_some_and(|t| now - t >= 4.) {
            self.instinct.react(crate::instinct::Reaction::Rise, now);
        }
        if self.activity.is_asleep() {
            self.activity = Activity::Awake { grab: None };
        }
        self.awake_at = now;
        self.follow_until = now + 0.52;
    }

    pub fn change_sleep(&mut self, now: f64) {
        if self.activity.is_asleep() {
            self.wake(now);
        } else {
            self.cancel_turn();
            self.instinct.reset();
            self.activity = Activity::Asleep {
                since: now,
                grab: None,
            };
            self.near = false;
            self.follow_until = now + 1.15;
        }
    }

    pub fn toggle(s: &mut Huey, tx: &mut Tx) {
        let now = tx.clock();
        s.time = now;
        if !s.is_picking() && !s.is_carried() && s.age() > 0.68 {
            s.pet.change_sleep(now);
            s.hovered = None;
            s.schedule_wake(now, tx);
        }
    }

    pub fn position(&self, w: f32, h: f32) -> Point {
        let [x, y] = self.location.unwrap_or([24., h - 244.]);
        // Keep all swatches and the sleeping eye reachable at the edges.
        [
            x.clamp(6., (w - WIDTH - 6.).max(6.)),
            y.clamp(32., (h - 182.).max(32.)),
        ]
    }

    pub fn button(&self, x: f32, y: f32) -> El {
        let asleep = self.activity.is_asleep();
        let (image, label) = if asleep {
            (&SUN, "Wake Huey")
        } else {
            (&MOON, "Put Huey to sleep")
        };
        el().key("sleep")
            .role("button")
            .focusable(true)
            .label(label)
            .hit()
            .absolute(x + if self.left { WIDTH - 37. } else { 5. }, y + 2.)
            .size(32., 32.)
            .radius(16.)
            .center()
            .fill(crate::color(0x191c1b).alpha(0.91))
            .border(1., Color::WHITE.alpha(0.15))
            .shadow(2., 6., Color::BLACK.alpha(0.17))
            .cursor(Cursor::Pointer)
            .child(icon(image, 17.).color(crate::color(if asleep { 0xffd675 } else { 0xfff9e6 })))
            .on_press(Self::toggle)
    }
}

impl Huey {
    pub fn is_picking(&self) -> bool {
        self.pet.activity.is_picking()
    }

    pub fn is_carried(&self) -> bool {
        self.pet.activity.is_carried()
    }

    pub fn is_asleep(&self) -> bool {
        self.pet.activity.is_asleep()
    }

    pub fn sleep_since(&self) -> Option<f64> {
        self.pet.activity.sleep_since()
    }

    // Both kinds of naps share a clock, but proximity only wakes an idle nap.
    fn nap_age(&self) -> f64 {
        self.time
            - self
                .sleep_since()
                .unwrap_or(self.pet.awake_at.max(self.shot) + IDLE_NAP_AFTER)
    }

    pub fn dream(&self) -> Option<(f32, Option<u32>)> {
        if !self.resting() {
            return None;
        }
        let t = self.nap_age() - DREAM_AFTER;
        if t < 0. || t % DREAM_PERIOD >= DREAM_LENGTH {
            return None;
        }
        let index = (t / DREAM_PERIOD) as usize;
        let ink = self
            .history
            .iter()
            .copied()
            .filter(|c| Some(*c) != self.selected)
            .cycle()
            .nth(index % self.history.len().max(1))
            .or(self.selected);
        Some(((t % DREAM_PERIOD / DREAM_LENGTH) as f32, ink))
    }

    pub fn next_sleep_check(&self) -> std::time::Duration {
        if self.mode == Mode::Desktop && !self.is_asleep() {
            return std::time::Duration::from_millis(110);
        }
        let age = self.nap_age();
        // Check the long-nap threshold once, then sleep until a dream is due.
        let delay = if self.is_asleep() && age < 4. {
            4. - age
        } else if age < DREAM_AFTER {
            DREAM_AFTER - age
        } else {
            DREAM_PERIOD - (age - DREAM_AFTER) % DREAM_PERIOD
        };
        std::time::Duration::from_secs_f64(delay.max(0.01))
    }

    pub fn next_wake(&self, now: f64) -> Option<f64> {
        if self.mode == Mode::Film {
            return None;
        }
        let mut due: Option<f64> = None;
        let mut consider = |t: f64| {
            if t.is_finite() {
                let clamped = t.max(now + 0.005);
                due = Some(due.map_or(clamped, |cur| cur.min(clamped)));
            }
        };

        if let Some(until) = self.copy_until()
            && now < until
        {
            consider(until);
        }
        if !self.studio() && self.mode != Mode::Glass && now < 4. {
            consider(4.);
        }
        if let Some(turn_at) = self.pet.turn_at {
            let pivot = turn_at + TURN_PIVOT;
            if now < pivot {
                consider(pivot);
            }
        }
        if let Some(behind) = self.pet.behind_deadline() {
            consider(behind);
        }
        if let Some(nose) = self.pet.instinct.nose_deadline() {
            consider(nose);
        }
        if self.mode == Mode::Glass && self.pet.near {
            consider(self.pet.pointer_moved_at + GLASS_NEAR_TIMEOUT);
        }

        if self.is_picking() {
            if self.mode == Mode::Desktop {
                consider(now + 0.016);
            }
            return due;
        }

        if self.resting() {
            consider(now + self.next_sleep_check().as_secs_f64());
        } else if !self.studio() && !self.is_carried() {
            let idle_base = self.pet.awake_at.max(self.shot);
            let doze = idle_base + DOZE_START;
            let nap = idle_base + IDLE_NAP_AFTER;
            if now < doze {
                consider(doze);
            } else if now < nap {
                consider(nap);
            }
            if self.mode == Mode::Desktop {
                consider(now + 0.08);
            }
        }
        due
    }

    pub fn schedule_wake(&self, now: f64, tx: &mut Tx) {
        if let Some(due) = self.next_wake(now) {
            tx.wake_at(due);
        }
    }

    pub fn body(&self, w: f32, h: f32) -> (Point, f32) {
        if self.mode == Mode::Glass {
            glass::Layout::new(w, h).body(self)
        } else if self.studio() {
            ([62., 136.], 526.)
        } else {
            (self.pet.position(w, h), WIDTH)
        }
    }

    pub fn watch(&mut self, point: Point, w: f32, h: f32) {
        if self.studio() || self.is_picking() || self.is_asleep() || self.age() < 0.72 {
            return;
        }
        let now = self.time;
        let moved = self.pet.last_pointer != Some(point);
        if moved {
            self.pet.last_pointer = Some(point);
            self.pet.pointer_moved_at = now;
        }
        let ([x, y], width) = self.body(w, h);
        let scale = width / WIDTH;
        if let Some((ink, center)) = self.hovered
            && (center[0] - point[0]).hypot(center[1] - point[1]) > 18.
        {
            self.hover_ink_at(ink, center, false, now);
        }
        let dx = point[0] - point[0].clamp(x, x + width);
        let dy = point[1] - point[1].clamp(y, y + width / 2.);
        let was_near = self.pet.near;
        let near = if self.mode == Mode::Glass {
            moved || now - self.pet.pointer_moved_at < GLASS_NEAR_TIMEOUT
        } else {
            dx.hypot(dy) < if was_near { 195. } else { 165. }
                && (moved || now - self.pet.pointer_moved_at < IDLE_NAP_AFTER)
        };
        if !self.pet.activity.has_grab() && self.hovered.is_none() {
            if near && self.resting() && now - self.pet.awake_at >= 16. {
                self.pet
                    .instinct
                    .react(crate::instinct::Reaction::Rise, now);
            }
            let local_x = if self.pet.left {
                x + width - point[0]
            } else {
                point[0] - x
            };
            self.pet
                .notice([local_x / scale, (point[1] - y) / scale], now, near);
        }
        if near {
            if moved || !was_near {
                self.pet.awake_at = now;
            }
            if point != self.target || !was_near {
                self.pet.follow_until = now + 0.35;
                self.target = point;
            }
        }
        self.pet.near = near;
    }

    pub fn needs_pointer_poll(&self) -> bool {
        let Some((point, _, _)) = self.preview_pointer else {
            return false;
        };
        self.pet.last_pointer != Some(point) || self.pet.near
    }

    pub fn cancel_aim(&mut self, tx: &mut Tx) {
        let now = tx.clock();
        self.time = now;
        self.cancel_aim_at(now);
        self.schedule_wake(now, tx);
    }

    pub fn cancel_aim_at(&mut self, now: f64) {
        if let Activity::Picking { .. } = self.pet.activity {
            self.pet.activity = Activity::Awake { grab: None };
        }
        // Hold off scheduling idle timers while the gaze returns to normal.
        self.glance_until = now + 0.52;
    }

    pub fn activate_body(&mut self, tx: &mut Tx) {
        let now = tx.clock();
        self.time = now;
        match self.pet.activity {
            Activity::Picking { .. } => self.cancel_aim(tx),
            Activity::Asleep { .. } => {
                self.pet.wake(now);
                self.schedule_wake(now, tx);
            }
            Activity::Awake { grab: None } => self.begin(tx),
            Activity::Awake { grab: Some(_) } | Activity::Carried { .. } => {}
        }
    }

    pub fn drag(&mut self, d: &Drag, w: f32, h: f32, tx: &mut Tx) {
        let now = tx.clock();
        self.time = now;
        // The native loupe owns its pointer. In the glasshouse a second
        // press can still become either a cancel click or a pickup.
        if self.is_picking() && self.mode != Mode::Glass {
            return;
        }
        let (start, width) = self.body(w, h);
        if d.phase == Phase::Down {
            self.pet.cancel_turn();
            self.hovered = None;
            self.pet.activity = match self.pet.activity {
                Activity::Awake { .. } => Activity::Awake { grab: Some(start) },
                Activity::Picking { .. } => Activity::Picking { grab: Some(start) },
                Activity::Asleep { since, .. } => Activity::Asleep {
                    since,
                    grab: Some(start),
                },
                Activity::Carried { grab } => Activity::Carried { grab },
            };
            return;
        }
        let Some([x, y]) = self.pet.activity.grab() else {
            return;
        };
        if d.cancelled() {
            // Rune routes Escape here first when the pointer is held.
            match self.pet.activity {
                Activity::Picking { .. } => {
                    self.cancel_aim(tx);
                }
                Activity::Carried { .. } => {
                    self.pet.location = Some([x, y]);
                    self.pet.activity = Activity::Awake { grab: None };
                    self.pet.landed = Some(now);
                    self.schedule_wake(now, tx);
                }
                Activity::Asleep { since, .. } => {
                    self.pet.activity = Activity::Asleep { since, grab: None };
                }
                Activity::Awake { .. } => {
                    self.pet.activity = Activity::Awake { grab: None };
                }
            }
            return;
        }
        if !self.is_carried() && d.dx.hypot(d.dy) >= SLOP {
            self.pet.wake(now);
            self.pet.activity = Activity::Carried { grab: [x, y] };
            self.pet.instinct.reset();
            self.pet.landed = None;
        }
        if self.is_carried() {
            self.pet.location = Some([x + d.dx, y + d.dy]);
            self.pet.location = Some(if self.mode == Mode::Glass {
                [
                    (x + d.dx).clamp(0., (w - width).max(0.)),
                    (y + d.dy).clamp(0., (h - 0.55 * width).max(0.)),
                ]
            } else {
                self.pet.position(w, h)
            });
        }
        if d.phase == Phase::Up {
            match self.pet.activity {
                Activity::Carried { .. } => {
                    self.pet.activity = Activity::Awake { grab: None };
                    self.pet.landed = Some(now);
                    self.pet.awake_at = now;
                    #[cfg(not(target_arch = "wasm32"))]
                    self.save_desktop();
                    self.schedule_wake(now, tx);
                }
                Activity::Picking { .. } => self.cancel_aim(tx),
                Activity::Asleep { .. } => {
                    self.pet.wake(now);
                    self.schedule_wake(now, tx);
                }
                Activity::Awake { .. } => {
                    self.pet.activity = Activity::Awake { grab: None };
                    self.begin(tx);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mode, view};
    use rune::{Env, Runtime};

    fn overlay() -> Runtime<Huey> {
        let mut rt = Runtime::new(Huey::new(Mode::Desktop), view, (960., 540.), Env::default());
        rt.frame(0.);
        rt
    }
    #[test]
    fn drag_across_hit_regions_preserves_grab_and_does_not_sample() {
        let mut rt = overlay();
        rt.pointer_move(130., 342.);
        rt.pointer_down(130., 342.);
        rt.pointer_move(132., 343.);
        assert!(!rt.state.is_carried());
        rt.pointer_move(249., 302.);
        rt.frame(0.1);
        assert!(rt.state.is_carried());
        rt.pointer_move(431., 232.);
        rt.frame(0.2);
        rt.pointer_up(431., 232.);
        rt.frame(0.3);
        assert_eq!(rt.state.body(960., 540.).0, [325., 186.]);
        assert!(!rt.state.is_carried() && !rt.state.is_picking());
        assert!(rt.state.pet.landed.is_some());
    }

    #[test]
    fn proximity_wakes_a_nap_but_respects_explicit_sleep() {
        let mut rt = overlay();
        rt.frame(20.);
        rt.state.time = 20.;
        assert!(rt.state.resting());
        rt.state.watch([342., 250.], 960., 540.);
        assert!(rt.state.pet.near && !rt.state.resting());
        assert_eq!(rt.state.target, [342., 250.]);
        rt.state.watch([820., 125.], 960., 540.);
        assert!(!rt.state.pet.near);
        rt.update(Companion::toggle);
        rt.state.watch([154., 300.], 960., 540.);
        assert!(rt.state.is_asleep() && !rt.state.pet.near);
        assert_eq!(rt.state.target, [342., 250.]);
        rt.update(Companion::toggle);
        assert!(!rt.state.resting());
    }

    #[test]
    fn shoulder_click_after_turn_can_target_the_opposite_side() {
        let mut rt = Runtime::new(crate::demo::start(), view, (480., 270.), Env::default());
        rt.frame(0.);
        rt.state.preview_pointer = Some(([10., 107.], 480., 270.));
        for t in [0.01, 0.72, 0.95, 1.55] {
            rt.update(|s, tx| {
                s.poll(t, tx);
            });
            rt.frame(t);
        }
        assert!(rt.state.pet.left);
        rt.pointer_move(145., 99.);
        rt.pointer_down(145., 99.);
        rt.pointer_up(145., 99.);
        rt.frame(0.15);
        assert!(rt.state.is_picking());
        rt.pointer_move(422., 120.);
        rt.pointer_down(422., 120.);
        rt.pointer_up(422., 120.);
        rt.frame(0.1);
        assert_eq!(rt.state.selected, Some(0x2753ff));
        assert!(rt.state.pet.left && rt.state.age() < 0.);
        rt.update(|s, tx| {
            s.poll(s.shot, tx);
        });
        assert!(!rt.state.pet.left);
    }

    #[test]
    fn dreams_borrow_a_swatch_without_changing_the_selection() {
        let mut s = Huey::new(Mode::Preview);
        let mut pose = crate::Pose::default();
        s.remember(0xff2080);
        s.remember(0x3568e4);
        s.to = crate::rgb(0x3568e4);
        s.pet.change_sleep(0.);
        s.time = 6.;
        assert!(!s.active());
        assert_eq!(s.next_sleep_check().as_secs_f64(), 5.);
        s.time = 11.28;
        assert!(s.resting() && s.active());
        let dream = pose.frame(&s, 960., 540., 0.016, true, false);
        assert_eq!(dream[17][..3], crate::rgb(0xff2080)[..3]);
        assert!(dream[16][3] > 0.9);
        let still = pose.frame(&s, 960., 540., 0.016, true, true);
        assert_eq!(still[17], [0.; 4]);
        assert_eq!(still[16][3], 0.);
        s.time = 13.;
        assert!(!s.active());
        s.pet.change_sleep(13.);
        for i in 0..=75 {
            s.time = 13. + i as f64 / 60.;
            let u = pose.frame(&s, 960., 540., 1. / 60., true, false);
            assert_eq!(u[4][0], 0., "no forward lunge");
            assert_eq!(u[13][2], 0., "no landing dip");
            if i == 19 {
                assert!(u[3][3] < 0.1 && u[13][3] > 0.75, "look up before rising");
            }
            if i == 75 {
                assert!(u[13][3] < 0.01 && u[14][1] == 0., "settle into standing");
            }
        }
        assert_eq!(s.history, [0x3568e4, 0xff2080]);
        assert_eq!(s.selected, Some(0x3568e4));
        assert_eq!(s.to, crate::rgb(0x3568e4));
    }

    #[test]
    fn sleeping_pet_only_wakes_on_first_click() {
        let mut rt = overlay();
        rt.pointer_down(45., 314.);
        rt.pointer_up(45., 314.);
        rt.frame(0.1);
        assert!(rt.state.is_asleep());
        rt.pointer_down(129., 353.);
        rt.pointer_up(129., 353.);
        rt.frame(0.2);
        assert!(!rt.state.is_asleep() && !rt.state.is_picking());
    }
}
