//! The ledge is the anchor for both the rig and the controls. Drop centers are
//! shared by the hit regions, the tongue and the glass shader.
use crate::{Huey, Mode, Point, color, companion, rgb};
use rune::{Color, Cursor, El, Icon, TextStyle, Tx, el, icon, row, text};

pub const RETURN_TIME: f32 = 0.25;
const LIME: u32 = 0x90d533;
const INKS: [u32; 5] = [0xff765c, 0x2058ef, 0xffb800, LIME, 0xb358ec];
const COPY: Icon = Icon {
    name: "copy-hex",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.8"><rect x="2" y="2" width="13.5" height="13.5" rx="2"/><rect x="8.5" y="8.5" width="13.5" height="13.5" rx="2"/></g>"#,
};

pub struct Layout {
    pub perch: Point,
    pub width: f32,
    pub drops: [(Point, f32, u32); 5],
    scale: f32,
}

impl Layout {
    pub fn new(w: f32, h: f32) -> Self {
        let portrait = w <= 1.1 * h;
        let width = if portrait {
            (w * 0.78).min(h * 0.63)
        } else {
            (w * 0.43).min(h * 0.73)
        };
        let center = w * if portrait { 0.5 } else { 0.319 };
        let perch = [center - width * 0.5, 0.716 * h - width * 0.465];
        let k = (w / 1586.).min(h / 992.);
        let drops = if portrait {
            // Compress the cluster vertically on tablets, keeping the lowest
            // drop clear of the dorsal spines.
            let r = (w / 390.).min((perch[1] - h * 0.12) / 205.);
            let mid = (h * 0.12 + perch[1]) * 0.5;
            [
                (0.245, -48., 32.),
                (0.52, 10., 44.),
                (0.19, 51., 29.),
                (0.727, -56., 24.),
                (0.83, 48., 31.),
            ]
            .map(|(x, y, radius)| ([w * x, mid + y * r], radius * r))
        } else {
            [
                (1043., 333., 55.),
                (1184., 461., 77.),
                (1026., 585., 52.),
                (1310., 316., 40.),
                (1354., 586., 54.),
            ]
            .map(|(x, y, r)| ([w * x / 1586., h * y / 992.], r * k))
        };
        Self {
            perch,
            width,
            drops: std::array::from_fn(|i| (drops[i].0, drops[i].1, INKS[i])),
            scale: k.clamp(0.72, 1.45).min(w / 466.).min(h / 500.),
        }
    }

    pub fn body(&self, s: &Huey) -> (Point, f32) {
        let [x, y] = self.perch;
        let pos = if let Some([a, b]) = s.pet.location {
            let t = if s.pet.carried {
                0.
            } else {
                s.pet.landed.map_or(1., |start| {
                    ((s.time - start) as f32 / RETURN_TIME).clamp(0., 1.)
                })
            };
            let t = t * t * (3. - 2. * t);
            [a + (x - a) * t, b + (y - b) * t]
        } else {
            self.perch
        };
        (pos, self.width)
    }
}

pub fn start() -> Huey {
    let mut s = Huey::new(Mode::Glass);
    s.history = INKS[..4].to_vec();
    s.selected = Some(LIME);
    #[cfg(target_arch = "wasm32")]
    if let Some(store) = storage()
        && let Ok(Some(value)) = store.get_item("huey.palette")
        && let Ok((history, ink)) = serde_json::from_str::<(Vec<u32>, u32)>(&value)
        && history.len() <= INKS.len()
        && history.contains(&ink)
        && history
            .iter()
            .enumerate()
            .all(|(i, c)| INKS.contains(c) && !history[..i].contains(c))
    {
        s.history = history;
        s.selected = Some(ink);
    }
    s.to = rgb(s.selected.unwrap());
    s.from = s.to;
    s
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

#[cfg(target_arch = "wasm32")]
pub fn save(s: &Huey) {
    if let Some(store) = storage()
        && let Ok(data) = serde_json::to_string(&(&s.history, s.selected))
    {
        let _ = store.set_item("huey.palette", &data);
    }
}

fn feed(s: &mut Huey, index: usize, p: Point, center: f32, tx: &mut Tx) {
    if s.age() < 1.35 || s.pet.carried {
        return;
    }
    s.pet.cancel_turn();
    s.pet.wake(s.time);
    s.picking = false;
    s.hovered = None;
    s.feeding = Some(index);
    s.strike(p, INKS[index], None, tx);
    s.shot = s.pet.face_target(p[0], center, s.time);
}

pub fn controls(s: &Huey, mut root: El, w: f32, h: f32) -> El {
    let layout = Layout::new(w, h);
    let [x, y] = layout.perch;
    let mid = x + layout.width * 0.5;
    let k = layout.scale;
    if s.pet.carried {
        return root;
    }
    for (i, (p, r, c)) in layout.drops.into_iter().enumerate() {
        let r = r.max(22.);
        root = root.child(
            el().key(format!("drop-{i}"))
                .label(format!("Feed Huey #{c:06X}"))
                .absolute(p[0] - r, p[1] - r)
                .size(2. * r, 2. * r)
                .radius(r)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut Huey, tx: &mut Tx| feed(s, i, p, mid, tx)),
        );
    }
    if s.picking {
        return root.child(
            text("Choose a drop")
                .font(TextStyle::new(20. * k, 550.))
                .color(color(0x302319))
                .absolute(mid - 73. * k, h * 0.785 - 12. * k),
        );
    }
    let moon_x = x + layout.width * if s.pet.left { 0.87 } else { 0.13 };
    // Leave room for the full touch target above the smaller tail.
    let moon_y = y + (layout.width * 0.10).min(layout.width * 0.18 - 26. * k - 10.);
    let sleeping = s.pet.asleep;
    root = root.child(
        el().key("sleep")
            .label(if sleeping {
                "Wake Huey"
            } else {
                "Put Huey to sleep"
            })
            .absolute(moon_x - 26. * k, moon_y - 26. * k)
            .size(52. * k, 52. * k)
            .radius(26. * k)
            .center()
            .hit()
            .cursor(Cursor::Pointer)
            .fill(color(0xffefd6).alpha(0.58))
            .hover_fill(color(0xfff6e5).alpha(0.85))
            .border(1.2 * k, Color::WHITE.alpha(0.88))
            .shadow(5. * k, 13. * k, color(0x744121).alpha(0.21))
            .child(
                icon(
                    if sleeping {
                        &companion::SUN
                    } else {
                        &companion::MOON
                    },
                    25. * k,
                )
                .color(color(0x392c22)),
            )
            .on_press(companion::Companion::toggle),
    );
    let bar_width = (193. + 47. * s.history.len() as f32) * k;
    let left = mid - bar_width * 0.5;
    let cy = (h * 0.785).max(h * 0.717 + 46. * k);
    let mut bar = row()
        .absolute(left, cy - 31. * k)
        .size(bar_width, 62. * k)
        .items_center()
        .px(22. * k)
        .gap(5. * k)
        .radius(31. * k)
        .fill(color(0x241d17).alpha(0.975))
        .border(1. * k, Color::WHITE.alpha(0.18))
        .shadow(7. * k, 17. * k, color(0x351e0b).alpha(0.42));
    for (i, &c) in s.history.iter().enumerate() {
        let center = [left + (43. + 47. * i as f32) * k, cy];
        let selected = s.selected == Some(c);
        let d = if s.hovered.is_some_and(|(ink, _)| ink == c) && !selected {
            36.
        } else {
            31.
        } * k;
        bar = bar.child(
            el().key(format!("ink-{c}"))
                .label(format!("Wear and copy #{c:06X}"))
                .size(42. * k, 42. * k)
                .radius(21. * k)
                .center()
                .hit()
                .cursor(Cursor::Pointer)
                .border(2.5 * k, Color::WHITE.alpha(if selected { 1. } else { 0. }))
                .on_hover_change(move |s: &mut Huey, entered, _| s.hover_ink(c, center, entered))
                .on_press(move |s: &mut Huey, tx: &mut Tx| {
                    s.pet.wake(s.time);
                    s.recall(c, tx)
                })
                .child(
                    el().size(d, d)
                        .radius(d * 0.5)
                        .fill(color(c))
                        .border(k, Color::WHITE.alpha(0.2)),
                ),
        );
    }
    let code = format!("#{:06X}", s.selected.unwrap());
    let copied = s.time - s.copied < 1.65;
    let copy = row()
        .key("copy-hex")
        .label(format!("Copy {code}"))
        .hit()
        .cursor(Cursor::Pointer)
        .size(146. * k, 42. * k)
        .radius(21. * k)
        .center()
        .gap(12. * k)
        .hover_fill(Color::WHITE.alpha(0.10))
        .on_press(Huey::copy_hex)
        .child(
            text(if copied { "Copied".into() } else { code })
                .nowrap()
                .font(TextStyle::new(21. * k, 450.).mono())
                .color(Color::WHITE),
        )
        .child(icon(&COPY, 23. * k).color(Color::WHITE));
    root.child(bar.child(copy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pose, view};
    use rune::{Env, Runtime};

    #[test]
    fn release_plants_once_at_contact_and_keeps_the_shadow_on_the_ledge() {
        let (w, h) = (1280., 800.);
        let layout = Layout::new(w, h);
        let mut s = start();
        let mut pose = Pose::default();
        s.pet.carried = true;
        s.pet.location = Some([layout.perch[0] + 120., layout.perch[1] - 160.]);
        for _ in 0..20 {
            pose.frame(&s, w, h, 1. / 60., true, false);
        }
        s.pet.carried = false;
        s.pet.landed = Some(0.);
        let mut peak = 0_f32;
        for i in 0..=60 {
            s.time = i as f64 / 60.;
            let u = pose.frame(&s, w, h, 1. / 60., true, false);
            for axis in 0..2 {
                assert!((u[2][axis] + u[15][axis] - layout.perch[axis]).abs() < 0.001);
            }
            let [lift, _, dip, _] = u[13];
            if i < 15 {
                assert!(lift > 0.);
                assert_eq!(dip, 0., "no midair compression");
            } else {
                assert_eq!(lift, 0.);
                assert!(dip >= 0., "no rebound");
                peak = peak.max(dip);
            }
            if i >= 30 {
                assert_eq!((dip, u[15][2]), (0., 0.), "no second step or tail flick");
            }
        }
        assert!((0.2..0.3).contains(&peak));
    }

    #[test]
    fn second_press_can_cancel_aim_or_lift_without_an_extra_click() {
        let size = (1280., 800.);
        let mut rt = Runtime::new(start(), view, size, Env::default());
        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);
        rt.frame(0.);
        let [x, y] = rt.state.body(size.0, size.1).0;
        for lift in [false, true] {
            rt.pointer_down(410., 420.);
            rt.pointer_up(410., 420.);
            rt.frame(0.02);
            assert!(rt.state.picking);

            rt.pointer_down(410., 420.);
            rt.pointer_move(412., 421.);
            rt.frame(0.02);
            assert!(rt.state.picking && !rt.state.pet.carried);
            if lift {
                rt.pointer_move(545., 260.);
                rt.frame(0.02);
                assert!(rt.state.pet.carried && !rt.state.picking);
                assert_eq!(rt.state.body(size.0, size.1).0, [x + 135., y - 160.]);
                rt.pointer_up(545., 260.);
            } else {
                rt.pointer_up(412., 421.);
            }
            rt.frame(0.02);
            assert!(!rt.state.picking && !rt.state.pet.carried);
            assert!(rt.state.pet.grab.is_none());
            assert_eq!(rt.state.pet.landed.is_some(), lift);
            assert_eq!(rt.state.selected, Some(LIME));
            assert!(clipboard.text().is_none());
        }
    }

    #[test]
    fn cancelling_a_held_press_leaves_aim_and_returns_to_idle() {
        let mut rt = Runtime::new(start(), view, (1280., 800.), Env::default());
        rt.state.begin();
        rt.state.time = 1.;
        rt.frame(0.);
        rt.pointer_down(410., 420.);
        rt.frame(0.02);
        assert!(rt.state.pet.grab.is_some());
        rt.cancel_pointer();
        rt.frame(0.02);
        assert!(!rt.state.picking && rt.state.pet.grab.is_none());
        assert!(rt.state.active());
        rt.state.time += 0.6;
        assert!(!rt.state.active());
    }

    #[test]
    fn reduced_motion_returns_directly_to_the_perch() {
        let size = (1280., 800.);
        let mut rt = Runtime::new(start(), view, size, Env::default());
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        let home = rt.state.body(size.0, size.1);
        rt.pointer_move(410., 420.);
        rt.pointer_down(410., 420.);
        rt.pointer_move(545., 260.);
        rt.frame(0.1);
        assert!(rt.state.pet.carried);
        rt.pointer_up(545., 260.);
        rt.frame(0.12);
        assert!(!rt.state.pet.carried);
        assert_eq!(rt.state.body(size.0, size.1), home);
    }
}
