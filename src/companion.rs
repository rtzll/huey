//! Desktop interaction lives in screen points. A drag retains its original
//! grab point, even when the hit region moves under the captured pointer.
use crate::{Huey, Mode, Point, glass};
use rune::{Color, Cursor, Drag, El, Icon, Phase, el, icon};

const WIDTH: f32 = 268.;
const TURN_PIVOT: f64 = 0.21;
const SLOP: f32 = 4.;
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

#[derive(Default)]
pub struct Companion {
    pub instinct: crate::instinct::Instinct,
    pub left: bool,
    behind_since: Option<f64>,
    pub turn_at: Option<f64>,
    pub(super) location: Option<Point>,
    pub(super) grab: Option<Point>,
    pub carried: bool,
    pub near: bool,
    pub asleep: bool,
    pub awake_at: f64,
    pub sleep_at: Option<f64>,
    pub landed: Option<f64>,
    follow_until: f64,
}
impl Companion {
    pub fn direction(&self) -> f32 {
        if self.left { -1. } else { 1. }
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
        self.carried
            || self.turn_at.is_some_and(|t| now - t < 0.69)
            || self.instinct.moving(now)
            || now < self.follow_until
            || self.landed.is_some_and(|t| now - t < 0.52)
    }
    pub fn wake(&mut self, now: f64) {
        if self.sleep_at.is_some_and(|t| now - t >= 4.) {
            self.instinct.react(crate::instinct::Reaction::Rise, now);
        }
        self.asleep = false;
        self.sleep_at = None;
        self.awake_at = now;
        self.follow_until = now + 0.52;
    }
    fn change_sleep(&mut self, now: f64) {
        if self.asleep {
            self.wake(now)
        } else {
            self.cancel_turn();
            self.instinct.reset();
            self.asleep = true;
            self.sleep_at = Some(now);
            self.near = false;
            self.follow_until = now + 1.15;
        }
    }
    pub fn toggle(s: &mut Huey) {
        if !s.picking && !s.pet.carried && s.age() > 0.68 {
            s.pet.change_sleep(s.time);
            s.hovered = None;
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
        let (image, label) = if self.asleep {
            (&SUN, "Wake Huey")
        } else {
            (&MOON, "Put Huey to sleep")
        };
        el().key("sleep")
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
            .child(icon(image, 17.).color(crate::color(if self.asleep {
                0xffd675
            } else {
                0xfff9e6
            })))
            .on_press(Self::toggle)
    }
}

impl Huey {
    // Both kinds of naps share a clock, but proximity only wakes an idle nap.
    fn nap_age(&self) -> f64 {
        self.time
            - self
                .pet
                .sleep_at
                .unwrap_or(self.pet.awake_at.max(self.shot) + 12.)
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
        if !self.pet.asleep {
            return std::time::Duration::from_millis(110);
        }
        let age = self.nap_age();
        // Check the long-nap threshold once, then sleep until a dream is due.
        let delay = if age < 4. {
            4. - age
        } else if age < DREAM_AFTER {
            DREAM_AFTER - age
        } else {
            DREAM_PERIOD - (age - DREAM_AFTER) % DREAM_PERIOD
        };
        std::time::Duration::from_secs_f64(delay.max(0.01))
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
        if self.studio() || self.picking || self.pet.asleep || self.age() < 0.72 {
            return;
        }
        let ([x, y], width) = self.body(w, h);
        let scale = width / WIDTH;
        if let Some((ink, center)) = self.hovered
            && (center[0] - point[0]).hypot(center[1] - point[1]) > 18.
        {
            self.hover_ink(ink, center, false);
        }
        let dx = point[0] - point[0].clamp(x, x + width);
        let dy = point[1] - point[1].clamp(y, y + width / 2.);
        let near =
            self.mode == Mode::Glass || dx.hypot(dy) < if self.pet.near { 195. } else { 165. };
        if self.pet.grab.is_none() && self.hovered.is_none() {
            if near && self.resting() && self.time - self.pet.awake_at >= 16. {
                self.pet
                    .instinct
                    .react(crate::instinct::Reaction::Rise, self.time);
            }
            let local_x = if self.pet.left {
                x + width - point[0]
            } else {
                point[0] - x
            };
            self.pet
                .notice([local_x / scale, (point[1] - y) / scale], self.time, near);
        }
        if near {
            self.pet.awake_at = self.time;
            if point != self.target || !self.pet.near {
                self.pet.follow_until = self.time + 0.35;
                self.target = point;
            }
        }
        self.pet.near = near;
    }
    pub fn cancel_aim(&mut self) {
        self.picking = false;
        self.pet.grab = None;
        // Hold off scheduling idle timers while the gaze returns to normal.
        self.glance_until = self.time + 0.52;
    }

    pub fn drag(&mut self, d: &Drag, w: f32, h: f32) {
        // The native loupe owns its pointer. In the glasshouse a second
        // press can still become either a cancel click or a pickup.
        if self.picking && self.mode != Mode::Glass {
            return;
        }
        let (start, width) = self.body(w, h);
        if d.phase == Phase::Down {
            self.pet.cancel_turn();
            self.hovered = None;
            self.pet.grab = Some(start);
            return;
        }
        let Some([x, y]) = self.pet.grab else { return };
        if d.cancelled() {
            // Rune routes Escape here first when the pointer is held.
            if self.picking {
                self.cancel_aim();
                return;
            }
            self.pet.grab = None;
            if self.pet.carried {
                self.pet.location = Some([x, y]);
                self.pet.carried = false;
                self.pet.landed = Some(self.time);
            }
            return;
        }
        if !self.pet.carried && d.dx.hypot(d.dy) >= SLOP {
            self.picking = false;
            self.pet.carried = true;
            self.pet.wake(self.time);
            self.pet.instinct.reset();
            self.pet.landed = None;
        }
        if self.pet.carried {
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
            self.pet.grab = None;
            if self.pet.carried {
                self.pet.carried = false;
                self.pet.landed = Some(self.time);
                self.pet.awake_at = self.time;
                #[cfg(not(target_arch = "wasm32"))]
                self.save_desktop();
            } else if self.picking {
                self.cancel_aim();
            } else if self.pet.asleep {
                self.pet.wake(self.time)
            } else {
                self.begin()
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
        assert!(!rt.state.pet.carried);
        rt.pointer_move(249., 302.);
        rt.frame(0.1);
        assert!(rt.state.pet.carried);
        rt.pointer_move(431., 232.);
        rt.frame(0.2);
        rt.pointer_up(431., 232.);
        rt.frame(0.3);
        assert_eq!(rt.state.body(960., 540.).0, [325., 186.]);
        assert!(!rt.state.pet.carried && !rt.state.picking);
        assert!(rt.state.pet.landed.is_some());
    }

    #[test]
    fn proximity_wakes_a_nap_but_respects_explicit_sleep() {
        let mut rt = overlay();
        let s = &mut rt.state;
        s.time = 20.;
        assert!(s.resting());
        s.watch([342., 250.], 960., 540.);
        assert!(s.pet.near && !s.resting());
        assert_eq!(s.target, [342., 250.]);
        s.watch([820., 125.], 960., 540.);
        assert!(!s.pet.near);
        Companion::toggle(s);
        s.watch([154., 300.], 960., 540.);
        assert!(s.pet.asleep && !s.pet.near);
        assert_eq!(s.target, [342., 250.]);
        Companion::toggle(s);
        assert!(!s.resting());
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
        rt.frame(1.7);
        assert!(rt.state.picking);
        rt.pointer_move(422., 120.);
        rt.pointer_down(422., 120.);
        rt.pointer_up(422., 120.);
        rt.frame(1.8);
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
        Companion::toggle(&mut s);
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
        Companion::toggle(&mut s);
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
        assert!(rt.state.pet.asleep);
        rt.pointer_down(129., 353.);
        rt.pointer_up(129., 353.);
        rt.frame(0.2);
        assert!(!rt.state.pet.asleep && !rt.state.picking);
    }
}
