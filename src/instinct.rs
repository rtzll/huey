//! Pointer samples in body-local points, with the nose on the right.
//! Recognise motion over a short path, never from a single hover event.
use crate::Point;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reaction {
    Stroke,
    Flinch,
    Inspect,
    Tickle,
    Hunt,
    Miss,
    Rise,
}

#[derive(Default)]
pub struct Instinct {
    reaction: Option<(Reaction, f64, f32)>,
    last: Option<(Point, f64)>,
    stroke: f32,
    tail_delta: f32,
    reversals: u8,
    nose_since: Option<f64>,
    heading: Option<f32>,
    arc: f32,
    last_move: f64,
}

impl Instinct {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn react(&mut self, kind: Reaction, now: f64) {
        if !now.is_finite() {
            return;
        }
        // Vary the weight and tempo slightly while keeping recordings reproducible.
        self.reaction = Some((kind, now, 0.94 + 0.06 * (now * 7.31).sin() as f32));
    }

    #[cfg(test)]
    pub fn current(&self) -> Option<Reaction> {
        self.reaction.map(|(kind, _, _)| kind)
    }

    pub fn nose_deadline(&self) -> Option<f64> {
        self.nose_since
            .filter(|since| since.is_finite())
            .map(|since| since + 0.34)
    }

    pub fn age(&self, now: f64, kind: Reaction) -> f32 {
        if !now.is_finite() {
            return 10.;
        }
        self.reaction
            .filter(|(k, _, _)| *k == kind)
            .map_or(10., |(_, t, gain)| ((now - t).max(0.) as f32) / gain)
    }

    pub fn moving(&self, now: f64) -> bool {
        now.is_finite()
            && self
                .reaction
                .is_some_and(|(_, t, _)| now >= t && now - t < 1.65)
    }

    pub fn weight(&self) -> f32 {
        self.reaction.map_or(1., |(_, _, gain)| gain)
    }

    pub fn sample(&mut self, p: Point, now: f64, near: bool) {
        use Reaction::*;
        let [x, y] = p;
        if !x.is_finite() || !y.is_finite() || !now.is_finite() {
            return;
        }
        let nose = (x - 263.).hypot(y - 39.);
        // Rune can deliver a new pointer position after a poll at the same
        // timestamp. Accumulate that movement until the next clock step.
        if self.last.is_some_and(|(_, prev)| now - prev < 0.004) {
            return;
        }
        let Some(([px, py], prev)) = self.last.replace((p, now)) else {
            return;
        };
        let dt = (now - prev) as f32;
        if !dt.is_finite() || dt <= 0. {
            return;
        }
        let (dx, dy) = (x - px, y - py);
        let distance = dx.hypot(dy);
        let speed = distance / dt.max(0.004);
        if !near || now - self.last_move > 0.22 {
            self.stroke = 0.;
            self.tail_delta = 0.;
            self.reversals = 0;
            self.arc = 0.;
            self.heading = None;
        }
        if !near || nose > 39. || speed > 75. {
            self.nose_since = None;
        } else {
            let since = *self.nose_since.get_or_insert(now);
            if now - since > 0.34 && !self.moving(now) {
                self.react(Inspect, now);
                self.nose_since = Some(f64::INFINITY); // rearm only after leaving
            }
        }
        if distance < 0.15 {
            return;
        }
        self.last_move = now;
        if !near || dt > 0.18 {
            return;
        }
        let before = (px - 140.).hypot(py - 59.);
        let after = (x - 140.).hypot(y - 59.);
        if speed > 1250.
            && before > 165.
            && before - after > distance * 0.6
            && after <= 165.
            && self.age(now, Flinch) > 2.0
        {
            self.react(Flinch, now);
            return;
        }
        if self.age(now, Flinch) < 0.6 {
            return;
        }
        // Follow the curved dorsal ridge. A stationary cursor cannot pet him.
        let ridge_dx = x - 122.;
        let ridge = 15. + 0.004 * (ridge_dx * ridge_dx);
        if (53.0..=192.).contains(&x) && (y - ridge).abs() < 27. && speed < 430. {
            self.stroke += dx.abs().min(14.);
            if self.stroke > 37. && self.age(now, Stroke) > 0.88 {
                self.react(Stroke, now);
                self.stroke = 0.;
            }
        } else {
            self.stroke = 0.;
        }
        // Count deliberate direction changes within the coil.
        if (x - 30.).hypot(y - 90.) < 39. {
            let delta = if dx.abs() > dy.abs() { dx } else { dy };
            if self.tail_delta * delta < 0. && self.tail_delta.abs() >= 7. {
                self.reversals += 1;
                self.tail_delta = 0.;
            }
            self.tail_delta += delta;
            if self.reversals >= 2 && self.age(now, Tickle) > 1. {
                self.react(Tickle, now);
                self.reversals = 0;
            }
        } else {
            self.reversals = 0;
            self.tail_delta = 0.;
        }
        // Signed heading change separates a small loop from a back-and-forth.
        if x > 190. && nose < 138. && distance < 42. {
            let heading = dy.atan2(dx);
            if let Some(old) = self.heading.replace(heading) {
                let turn = (heading - old).sin().atan2((heading - old).cos());
                if turn.abs() < 1.85 {
                    self.arc += turn;
                } else {
                    self.arc = 0.;
                }
            }
            if self.arc.abs() > 4.85 && self.age(now, Hunt) > 1.35 {
                self.react(Hunt, now);
                self.arc = 0.;
            }
        } else {
            self.heading = None;
            self.arc = 0.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Instinct, Reaction::*};

    #[test]
    fn gesture_paths_survive_multiple_polls_per_frame() {
        let run = |points: &[crate::Point]| {
            let mut r = Instinct::default();
            let mut prev = points[0];
            for (i, &p) in points.iter().enumerate() {
                let t = i as f64 / 30.;
                r.sample(prev, t, true);
                r.sample(p, t, true);
                prev = p;
            }
            r.sample(prev, points.len() as f64 / 30., true);
            r.reaction.map(|(kind, _, _)| kind)
        };
        assert_eq!(
            run(&[
                [85., 21.],
                [96., 18.],
                [108., 15.],
                [120., 14.],
                [131., 13.]
            ]),
            Some(Stroke)
        );
        assert_eq!(
            run(&[[15., 92.], [37., 92.], [13., 92.], [40., 92.]]),
            Some(Tickle)
        );
        assert_eq!(run(&[[405., 56.], [275., 56.]]), Some(Flinch));
        assert_eq!(run(&[[276., 41.]; 20]), Some(Inspect));
        assert_eq!(run(&[[120., 16.]; 20]), None);
        let circle: Vec<_> = (0..24)
            .map(|i| {
                let t = i as f32 * 0.32;
                [310. + 24. * t.cos(), 42. + 24. * t.sin()]
            })
            .collect();
        assert_eq!(run(&circle), Some(Hunt));
    }
}
