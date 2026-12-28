//! All lengths are in points. The desktop and studio share one animal rig.
use crate::{Huey, placement};
pub type Uniforms = [[f32; 4]; 18];
pub type Point = [f32; 2];
fn ramp(x: f32, a: f32, b: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn pulse(t: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    ramp(t, a, b) * (1. - ramp(t, c, d))
}

#[derive(Default)]
pub struct Pose {
    ready: f32,
    gaze: Point,
    pitch: f32,
    sleep: f32,
    target_doze: f32,
    lift: f32,
    previous_x: Option<f32>,
    magnification: [f32; 5],
    // Angular position and velocity of the suspended limbs.
    pendulum: [f32; 2],
}
impl Pose {
    pub fn animating(&self, s: &Huey) -> bool {
        // Aiming ends on click or Escape, but the neck, throat, eyelid, and
        // drop hover zoom still need frames until they have relaxed.
        s.active()
            || self.ready > 0.002
            || (self.sleep - self.target_doze).abs() > 0.002
            || self.magnification.iter().any(|&m| m > 0.002 && m < 0.998)
    }

    pub fn frame(
        &mut self,
        s: &Huey,
        w: f32,
        h: f32,
        dt: f32,
        linear: bool,
        reduced: bool,
    ) -> Uniforms {
        let mut u = Uniforms::default();
        let w = if w.is_finite() && w > 0. { w } else { 960. };
        let h = if h.is_finite() && h > 0. { h } else { 540. };
        let dt = if dt.is_finite() {
            dt.clamp(0.001, 0.1)
        } else {
            0.016
        };
        let time = s.time as f32;
        let age = s.age();
        use crate::instinct::Reaction::*;
        let elapsed = |kind| {
            if reduced {
                10.
            } else {
                s.pet.instinct.age(s.time, kind)
            }
        };
        let weight = s.pet.instinct.weight();
        let stroke = pulse(elapsed(Stroke), 0., 0.24, 0.5, 1.08);
        let flinch = weight * pulse(elapsed(Flinch), 0., 0.085, 0.18, 0.82);
        let inspect = weight * pulse(elapsed(Inspect), 0., 0.32, 0.65, 1.3);
        let tickle = weight * pulse(elapsed(Tickle), 0., 0.17, 0.4, 1.12);
        let hunt = pulse(elapsed(Hunt), 0., 0.19, 0.65, 1.05);
        let peek = pulse(elapsed(Hunt), 0.38, 0.5, 0.59, 0.74);
        let miss = pulse(elapsed(Miss), 0., 0.14, 0.39, 0.98);
        let wake = elapsed(Rise);
        let rise = pulse(wake, 0.24, 0.62, 0.70, 1.15);
        let (origin, k) = placement(s.studio(), w, h);
        let (pos, width) = s.body(w, h);
        let picking = s.is_picking();
        let hover = s.hovered.filter(|_| age > 0.82 && !picking);
        // An orientation change can move a drop during the wind-up. Lock onto
        // its current center until the tongue returns, then resume tracking.
        let glass = (s.mode == crate::Mode::Glass).then(|| crate::glass::Layout::new(w, h));
        let target = match (&glass, s.feeding) {
            (Some(layout), Some(i)) if age < 0.72 => layout.drops[i].0,
            _ => hover.map_or(s.target, |(_, center)| center),
        };
        let goal = [target[0].clamp(0., w / k), target[1].clamp(0., h / k)];
        let facing = s.pet.direction();
        let dx = facing * (goal[0] - pos[0] - width * 0.5) - width * 0.367;
        let dy = goal[1] - pos[1] - width * 0.096;
        let len = dx.hypot(dy).max(0.06 * width);
        let engaged = s.studio() || s.pet.near || hover.is_some() || picking || age < 1.6;
        let mut aim = if engaged {
            [dx / len, dy / len]
        } else {
            // Idle gaze shifts in short saccades, pausing between targets.
            let beat = (time * 0.74).floor();
            [(beat * 4.7).sin() * 0.62, (beat * 1.65).sin() * 0.65 - 0.18]
        };
        aim[0] += (-1. - aim[0]) * tickle;
        aim[1] += (0.25 - aim[1]) * tickle;
        aim[0] += (0.78 * (elapsed(Miss) * 10.).cos() - aim[0]) * miss;
        let response = |freq: f32| 1. - (-dt * freq).exp();
        if reduced {
            self.ready = 0.;
        } else {
            self.ready += (picking as u8 as f32 - self.ready) * response(13.);
        }
        let ready = self.ready;
        for (v, g) in self.gaze.iter_mut().zip(aim) {
            *v += (g - *v) * response(if age < 0.2 || hunt > 0. { 44. } else { 22. });
        }
        let strike = if reduced {
            0.
        } else {
            pulse(age, 0., 0.17, 0.51, 0.82)
        };
        let gape = if reduced {
            0.
        } else {
            pulse(age, 0.07, 0.185, 0.477, 0.577)
        };
        // The neck follows the eyes. Lean away on the wind-up, then thrust forward.
        let look_down = if hover.is_some() && !reduced {
            0.19
        } else {
            0.
        };
        let tilt = look_down - 0.17 * stroke + 0.23 * flinch - 0.19 * tickle
            + 0.16 * inspect * (elapsed(Inspect) * 5.).sin()
            - 0.18 * miss
            - 0.08 * rise;
        self.pitch += ((0.08 + 0.32 * strike + 0.14 * ready + 0.18 * hunt) * aim[1] + tilt
            - self.pitch)
            * response(13.);
        let lunge = 0.037 * inspect - 0.036 * flinch - 0.021 * tickle
            + 0.058 * pulse(age, 0.146, 0.26, 0.35, 0.68)
            - 0.02 * pulse(age, 0., 0.108, 0.108, 0.192);
        let gulp = pulse(age, 0.47, 0.605, 0.62, 0.89) + ready * 0.52 + hunt * 0.35;
        let blink = pulse(time % 4.77, 3.8, 3.87, 3.89, 4.01)
            .max(pulse(age, 0.504, 0.57, 0.588, 0.70))
            .max(stroke)
            .max(pulse(elapsed(Flinch), 0., 0.06, 0.11, 0.35))
            .max(pulse(elapsed(Miss), 0.28, 0.36, 0.44, 0.56));
        let reach = if reduced {
            0.
        } else {
            pulse(age, 0.172, 0.295, 0.354, 0.50)
        };
        let progress = if reduced {
            1.
        } else if let Some(start) = s.recolor {
            ramp((s.time - start) as f32, 0., 0.51)
        } else {
            ((age - 0.51) / 0.82).clamp(0., 1.)
        };
        // The eye closes first. The neck then settles towards the feet. A
        // new pick can interrupt the transition at any point in the blink.
        let doze = if let Some(t) = s.sleep_since() {
            ramp((s.time - t) as f32, 0., 0.74)
        } else if wake < 0.74 {
            // After a long nap the eye opens first, then the chin lifts
            // while the legs are still folded. Keep the feet under the hips.
            1. - ramp(wake, 0.17, 0.74)
        } else if engaged || s.is_carried() {
            0.
        } else {
            ramp(age.min((s.time - s.pet.awake_at) as f32), 10.45, 11.8)
        };
        self.target_doze = doze;
        self.sleep += (doze - self.sleep) * response(if doze < self.sleep { 16. } else { 10. });
        if reduced {
            self.sleep = doze;
        }
        let (lid, neck) = if wake < 1.15 {
            (1. - ramp(wake, 0., 0.32), 1. - ramp(wake, 0.08, 0.62))
        } else {
            ((1.15 * self.sleep).min(1.), self.sleep)
        };
        let freeze = reduced || s.resting();
        let displacement = pos[0] - self.previous_x.replace(pos[0]).unwrap_or(pos[0]);
        let carried = s.is_carried() && !reduced;
        // The desktop is already under his feet on release. In the glasshouse
        // the feet should unfold on the way down and plant at the ledge.
        let release = s.pet.landed.map_or(2., |t| (s.time - t) as f32);
        let contact = release
            - if glass.is_some() {
                crate::glass::RETURN_TIME
            } else {
                0.
            };
        if carried {
            self.lift += (1. - self.lift) * response(17.);
        } else if glass.is_some() {
            self.lift = self.lift.min(1. - ramp(contact, -0.16, 0.));
        } else {
            self.lift *= 1. - response(29.);
        }
        // Integrate in bounded steps. Trailing toes swing back through vertical
        // when the hand stops rather than freezing at the last mouse speed.
        let [mut angle, mut velocity] = self.pendulum;
        if carried {
            angle = (angle + facing * displacement / width * 0.76).clamp(-0.31, 0.31);
        }
        let n = (dt * 120.).ceil().max(1.);
        for _ in 0..n as usize {
            velocity -= (140. * angle.sin() + 8.3 * velocity) * dt / n;
            angle += velocity * dt / n;
        }
        self.pendulum = [angle, velocity];
        // Absorb the landing once through the knees, without stepping in place.
        let compression = 0.28 * pulse(contact, 0., 0.06, 0.06, 0.22);
        u[16][0] = facing;
        if !reduced {
            let turn = s.pet.turn_at.map_or(1., |t| (s.time - t) as f32);
            u[16][1] = pulse(turn, 0., 0.20, 0.22, 0.49);
            u[16][2] = pulse(turn, 0.2, 0.33, 0.4, 0.63);
            if let Some((phase, ink)) = s.dream() {
                u[16][3] = pulse(phase, 0.12, 0.19, 0.21, 0.32)
                    + 0.62 * pulse(phase, 0.34, 0.4, 0.41, 0.53);
                if let Some(ink) = ink {
                    u[17] = crate::rgb(ink);
                    u[17][3] = phase;
                }
            }
            u[13] = [self.lift, angle, compression, self.sleep];
            u[14] = [flinch + 0.53 * hunt + 0.32 * ready, rise, tickle, stroke];
            u[15][2] = 0.24 * pulse(contact, 0., 0.09, 0.09, 0.25);
            u[15][3] = peek;
        } else {
            u[13][3] = self.sleep;
        }
        u[0] = [w, h, linear as u8 as f32, s.studio() as u8 as f32];
        u[1] = [origin[0], origin[1], k, time];
        u[2] = [pos[0], pos[1], width, age];
        u[3] = [
            self.gaze[0],
            self.gaze[1],
            self.pitch * (1. - neck) + neck * 0.38,
            if reduced { doze } else { blink.max(lid) },
        ];
        u[4] = if reduced {
            [0.; 4]
        } else {
            [
                lunge,
                gape + 0.48 * peek,
                gulp,
                if freeze { 0. } else { (time * 3.1).sin() },
            ]
        };
        u[5] = [goal[0], goal[1], reach, progress];
        u[6] = s.from;
        u[7] = s.to;
        let drops = if let Some(layout) = glass {
            // The contact shadow belongs on the stone throughout the descent.
            u[15][0] = layout.perch[0] - pos[0];
            u[15][1] = layout.perch[1] - pos[1];
            u[0][3] = 4.;
            layout.drops
        } else if s.mode == crate::Mode::Demo {
            u[0][3] = 2.;
            crate::demo::DROPS
        } else {
            crate::DROPS
        };
        for (i, (p, r, c)) in drops.iter().copied().enumerate() {
            let mut radius = r;
            if s.mode == crate::Mode::Glass && !reduced {
                let over = s
                    .preview_pointer
                    .is_some_and(|([x, y], _, _)| (x - p[0]).hypot(y - p[1]) < r);
                let zoom = &mut self.magnification[i];
                *zoom += (over as u8 as f32 - *zoom) * response(18.);
                radius *= 1. + 0.065 * *zoom;
                if s.feeding == Some(i) {
                    radius *= 1. - 0.96 * pulse(age, 0.28, 0.42, 0.58, 1.04)
                        + 0.065 * pulse(age, 0.93, 1.05, 1.05, 1.22);
                }
            }
            u[8 + i] = [p[0], p[1], radius, c as f32];
        }
        u
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelling_aim_keeps_rendering_until_the_pose_relaxes() {
        for hz in [60., 120.] {
            let mut s = crate::glass::start();
            let mut pose = Pose::default();
            let dt = 1. / hz;
            s.begin_at(0.);
            for _ in 0..hz as usize {
                s.time += f64::from(dt);
                pose.frame(&s, 1280., 800., dt, false, false);
            }
            s.pet.activity = crate::companion::Activity::Awake { grab: None };
            assert!(!s.active(), "the initial wake animation has expired");
            let mut frames = 0;
            while pose.animating(&s) {
                s.time += f64::from(dt);
                pose.frame(&s, 1280., 800., dt, false, false);
                frames += 1;
                assert!(frames < hz as usize, "must return to idle");
            }
            assert!(frames as f32 * dt >= 0.35);
            assert!(pose.ready < 0.003);
        }
    }
}
