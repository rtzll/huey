//! Exercise the real accessory host with a simulated sample. No OS click,
//! system picker, desktop capture or clipboard write is needed for this check.
use super::{Huey, rgb};
use rune::{AppHandle, OverlayHandle, PointerButton, PointerInput};
use std::thread::{sleep, spawn};
use std::time::Duration;

const LAST_COLOR: u32 = 0xff9a34;

pub fn verify_saved(dir: tempfile::TempDir) {
    let data = std::fs::read(dir.path().join("desktop.json")).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&data).unwrap();
    assert_eq!(saved["selected"], LAST_COLOR);
    assert_eq!(saved["history"], serde_json::json!([LAST_COLOR, 0x3568e4]));
    assert_eq!(saved["position"][0], 254.);
    eprintln!("Huey saved the final color and drop before quitting.");
}

pub fn verify(panel: OverlayHandle<Huey>, app: AppHandle<()>) {
    spawn(|| {
        sleep(Duration::from_secs(12));
        eprintln!("Huey overlay check timed out");
        std::process::exit(1)
    });
    spawn(move || {
        sleep(Duration::from_millis(850));
        let (screen, size) = std::sync::mpsc::channel();
        panel.update(move |_, _| {
            let (mut w, mut h) = (0., 0.);
            unsafe { super::huey_pointer(&mut w, &mut h) };
            screen.send((w, h)).unwrap();
        });
        let (w, h) = size.recv().unwrap();
        let step = |event| {
            panel.send_pointer(event);
            sleep(Duration::from_millis(75));
        };
        let left = PointerButton::Primary;
        let y = h - 244.;
        step(PointerInput::move_to(140., y + 44.));
        step(PointerInput::down(140., y + 44., left));
        step(PointerInput::move_to(370., y - 96.));
        panel.update(|s, _| assert!(s.is_carried()));
        step(PointerInput::up(370., y - 96., left));
        panel.update(move |s, _| {
            assert!(!s.is_carried() && !s.is_picking() && s.pet.landed.is_some());
            assert_eq!(s.pet.position(w, h), [254., y - 140.]);
        });
        let click = |x, y| {
            step(PointerInput::move_to(x, y));
            step(PointerInput::down(x, y, left));
            step(PointerInput::up(x, y, left));
        };
        click(275., y - 122.);
        panel.update(|s, _| assert!(s.is_asleep()));
        click(370., y - 76.);
        let (send, recv) = std::sync::mpsc::channel();
        panel.update(move |s, _| {
            assert!(!s.is_asleep() && !s.is_picking());
            eprintln!("Huey passed drag, drop, sleep and wake checks.");
            s.shot = s.time;
            s.target = [853., 174.];
            s.to = rgb(0x3568e4);
            s.remember(0x3568e4);
            send.send(s.time).unwrap();
        });
        let start = recv.recv().unwrap();
        sleep(Duration::from_millis(2050));
        let stats = panel.surface_stats().summary();
        panel.update(move |s, _| {
            assert!(s.time > start + 1.33, "Overlay animation stalled");
            assert_eq!(s.history, [0x3568e4]);
            eprintln!("Huey completed a simulated strike. {stats}");
            s.remember(LAST_COLOR);
            app.quit();
        });
    });
}
