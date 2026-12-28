//! The ledge is the anchor for both the rig and the controls. Drop centers are
//! shared by the hit regions, the tongue and the glass shader.
use crate::{DROP_KEYS, Huey, Mode, Point, color, companion, rgb};
use rune::{Color, Cursor, El, Icon, LiveRegion, TextStyle, Tx, el, icon, row, text};

pub const RETURN_TIME: f32 = 0.25;
pub(crate) const LIME: u32 = 0x90d533;
pub(crate) const INKS: [u32; 5] = [0xff765c, 0x2058ef, 0xffb800, LIME, 0xb358ec];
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
            let t = if s.is_carried() {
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

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn parse_glass_palette(raw: &str) -> Option<(Vec<u32>, u32)> {
    let (history, ink) = serde_json::from_str::<(Vec<u32>, u32)>(raw).ok()?;
    if history.is_empty()
        || history.len() > INKS.len()
        || !history.contains(&ink)
        || !history
            .iter()
            .enumerate()
            .all(|(i, c)| INKS.contains(c) && !history[..i].contains(c))
    {
        return None;
    }
    Some((history, ink))
}

pub fn start() -> Huey {
    let mut s = Huey::new(Mode::Glass);
    s.history = INKS[..4].to_vec();
    s.selected = Some(LIME);
    #[cfg(target_arch = "wasm32")]
    if let Some(store) = storage()
        && let Ok(Some(value)) = store.get_item("huey.palette")
        && let Some((history, ink)) = parse_glass_palette(&value)
    {
        s.history = history;
        s.selected = Some(ink);
    }
    let selected = s.selected.unwrap_or(LIME);
    s.to = rgb(selected);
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
    let now = tx.clock();
    s.time = now;
    if s.age() < 1.35 || s.is_carried() {
        return;
    }
    s.pet.cancel_turn();
    s.pet.wake(now);
    s.pet.activity = companion::Activity::Awake { grab: None };
    s.hovered = None;
    s.feeding = Some(index);
    s.strike(p, INKS[index], None, tx);
    s.shot = s.pet.face_target(p[0], center, now);
    s.schedule_wake(now, tx);
}

pub fn controls(s: &Huey, mut root: El, w: f32, h: f32) -> El {
    let layout = Layout::new(w, h);
    let [x, y] = layout.perch;
    let mid = x + layout.width * 0.5;
    let k = layout.scale;
    if s.is_carried() {
        return root;
    }
    for (i, (p, r, c)) in layout.drops.into_iter().enumerate() {
        let r = r.max(22.);
        root = root.child(
            el().key(DROP_KEYS[i])
                .role("button")
                .focusable(true)
                .label(format!("Feed Huey #{c:06X}"))
                .absolute(p[0] - r, p[1] - r)
                .size(2. * r, 2. * r)
                .radius(r)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut Huey, tx: &mut Tx| feed(s, i, p, mid, tx)),
        );
    }
    if s.is_picking() {
        return root.child(
            text("Choose a drop")
                .role("status")
                .live_region(LiveRegion::Polite)
                .font(TextStyle::new(20. * k, 550.))
                .color(color(0x302319))
                .absolute(mid - 73. * k, h * 0.785 - 12. * k),
        );
    }
    let moon_x = x + layout.width * if s.pet.left { 0.87 } else { 0.13 };
    // Leave room for the full touch target above the smaller tail.
    let moon_y = y + (layout.width * 0.10).min(layout.width * 0.18 - 26. * k - 10.);
    let sleeping = s.is_asleep();
    root = root.child(
        el().key("sleep")
            .role("button")
            .focusable(true)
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
    let bar = row()
        .absolute(left, cy - 31. * k)
        .size(bar_width, 62. * k)
        .items_center()
        .px(22. * k)
        .gap(5. * k)
        .radius(31. * k)
        .fill(color(0x241d17).alpha(0.975))
        .border(1. * k, Color::WHITE.alpha(0.18))
        .shadow(7. * k, 17. * k, color(0x351e0b).alpha(0.42));
    let mut swatches = row()
        .role("radiogroup")
        .label("Saved colors")
        .items_center()
        .gap(5. * k);
    for (i, &c) in s.history.iter().enumerate() {
        let center = [left + (43. + 47. * i as f32) * k, cy];
        let selected = s.selected == Some(c);
        let d = if s.hovered.is_some_and(|(ink, _)| ink == c) && !selected {
            36.
        } else {
            31.
        } * k;
        swatches = swatches.child(
            el().key(format!("ink-{c}"))
                .role("radio")
                .focusable(true)
                .checked(selected)
                .label(format!("Wear and copy #{c:06X}"))
                .size(42. * k, 42. * k)
                .radius(21. * k)
                .center()
                .hit()
                .cursor(Cursor::Pointer)
                .border(2.5 * k, Color::WHITE.alpha(if selected { 1. } else { 0. }))
                .on_hover_change(move |s: &mut Huey, entered, tx| {
                    s.hover_ink(c, center, entered, tx)
                })
                .on_press(move |s: &mut Huey, tx: &mut Tx| {
                    let now = tx.clock();
                    s.time = now;
                    s.pet.wake(now);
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
    let selected = s.selected.unwrap_or(LIME);
    let code = format!("#{selected:06X}");
    let copied = s.copied_visible(s.time);
    let copy_label = if copied {
        format!("Copied {code}")
    } else {
        format!("Copy {code}")
    };
    let copy = row()
        .key("copy-hex")
        .role("button")
        .focusable(true)
        .label(copy_label)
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
                .live_region(LiveRegion::Polite)
                .nowrap()
                .font(TextStyle::new(21. * k, 450.).mono())
                .color(Color::WHITE),
        )
        .child(icon(&COPY, 23. * k).color(Color::WHITE));
    root.child(bar.child(swatches).child(copy))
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
        s.pet.activity = companion::Activity::Carried { grab: layout.perch };
        s.pet.location = Some([layout.perch[0] + 120., layout.perch[1] - 160.]);
        for _ in 0..20 {
            pose.frame(&s, w, h, 1. / 60., true, false);
        }
        s.pet.activity = companion::Activity::Awake { grab: None };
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
            assert!(rt.state.is_picking());

            rt.pointer_down(410., 420.);
            rt.pointer_move(412., 421.);
            rt.frame(0.02);
            assert!(rt.state.is_picking() && !rt.state.is_carried());
            if lift {
                rt.pointer_move(545., 260.);
                rt.frame(0.02);
                assert!(rt.state.is_carried() && !rt.state.is_picking());
                assert_eq!(rt.state.body(size.0, size.1).0, [x + 135., y - 160.]);
                rt.pointer_up(545., 260.);
            } else {
                rt.pointer_up(412., 421.);
            }
            rt.frame(0.02);
            assert!(!rt.state.is_picking() && !rt.state.is_carried());
            assert!(!rt.state.pet.activity.has_grab());
            assert_eq!(rt.state.pet.landed.is_some(), lift);
            assert_eq!(rt.state.selected, Some(LIME));
            assert!(clipboard.text().is_none());
        }
    }

    #[test]
    fn cancelling_a_held_press_leaves_aim_and_returns_to_idle() {
        let mut rt = Runtime::new(start(), view, (1280., 800.), Env::default());
        rt.frame(1.0);
        rt.update(|s, tx| s.begin(tx));
        rt.frame(0.02);
        rt.pointer_down(410., 420.);
        rt.frame(0.02);
        assert!(rt.state.pet.activity.has_grab());
        rt.cancel_pointer();
        rt.frame(0.02);
        assert!(!rt.state.is_picking() && !rt.state.pet.activity.has_grab());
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
        assert!(rt.state.is_carried());
        rt.pointer_up(545., 260.);
        rt.frame(0.12);
        assert!(!rt.state.is_carried());
        assert_eq!(rt.state.body(size.0, size.1), home);
    }
}
