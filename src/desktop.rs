//! Only the live desktop opens a state file. Recordings and smoke checks
//! always start with a clean overlay and never change the user's desktop.
use crate::{Huey, PALETTE_SIZE, Point, rgb};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use tempfile::NamedTempFile;

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Desktop {
    position: Option<Point>,
    history: Vec<u32>,
    selected: Option<u32>,
}

// A snapshot is complete, so only the newest one waiting behind an in-flight
// write matters. Never hold the slot lock during serialization or disk I/O.
#[derive(Default)]
struct Pending {
    next: Option<Desktop>,
    closing: bool,
}

pub(super) struct Saver {
    queue: Arc<(Mutex<Pending>, Condvar)>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Saver {
    fn start(mut write: impl FnMut(Desktop) + Send + 'static) -> io::Result<Self> {
        let queue = Arc::new((Mutex::new(Pending::default()), Condvar::new()));
        let reader = Arc::clone(&queue);
        let worker = thread::Builder::new()
            .name("huey-save".into())
            .spawn(move || {
                let (slot, ready) = &*reader;
                loop {
                    let next = {
                        let guard = slot.lock().unwrap_or_else(|e| e.into_inner());
                        let mut pending = ready
                            .wait_while(guard, |p| p.next.is_none() && !p.closing)
                            .unwrap_or_else(|e| e.into_inner());
                        pending.next.take()
                    };
                    let Some(snapshot) = next else { break };
                    write(snapshot);
                }
            })?;
        Ok(Self {
            queue,
            worker: Mutex::new(Some(worker)),
        })
    }

    fn submit(&self, snapshot: Desktop) {
        let (slot, ready) = &*self.queue;
        slot.lock().unwrap_or_else(|e| e.into_inner()).next = Some(snapshot);
        ready.notify_one();
    }

    pub fn finish(&self) {
        let Some(worker) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        let (slot, ready) = &*self.queue;
        slot.lock().unwrap_or_else(|e| e.into_inner()).closing = true;
        ready.notify_one();
        if worker.join().is_err() {
            eprintln!("Huey's save thread stopped unexpectedly");
        }
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.finish();
    }
}

impl Huey {
    pub fn restore(&mut self, path: PathBuf) {
        let contents = fs::read(&path);
        match Saver::start(move |snapshot| {
            if let Err(e) = snapshot.write(&path) {
                eprintln!("Could not save Huey's desktop: {e}");
            }
        }) {
            Ok(saver) => self.saver = Some(Arc::new(saver)),
            Err(e) => eprintln!("Could not start Huey's save thread: {e}"),
        }
        let saved: Desktop = match contents.and_then(|bytes| Ok(serde_json::from_slice(&bytes)?)) {
            Ok(saved) => saved,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return,
            Err(e) => {
                eprintln!("Could not restore Huey's desktop: {e}");
                return;
            }
        };
        // Companion::position clamps to the current display at layout time.
        self.pet.location = saved.position.filter(|p| p.iter().all(|v| v.is_finite()));
        for ink in saved.history {
            if ink <= 0xffffff && !self.history.contains(&ink) {
                self.history.push(ink);
                if self.history.len() == PALETTE_SIZE {
                    break;
                }
            }
        }
        self.selected = saved
            .selected
            .filter(|ink| self.history.contains(ink))
            .or_else(|| self.history.first().copied());
        // Start in the final pose without replaying a pick or touching the clipboard.
        if let Some(ink) = self.selected {
            self.from = rgb(ink);
            self.to = self.from;
        }
    }

    pub fn save_desktop(&self) {
        let Some(saver) = &self.saver else { return };
        saver.submit(Desktop {
            position: self.pet.location,
            history: self.history.clone(),
            selected: self.selected,
        });
    }
}

impl Desktop {
    fn write(&self, path: &Path) -> io::Result<()> {
        let dir = path
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(dir)?;
        // Replace the previous snapshot only after the new one is complete.
        let mut file = NamedTempFile::new_in(dir)?;
        {
            let mut writer = BufWriter::new(&mut file);
            serde_json::to_writer(&mut writer, self)?;
            writer.flush()?;
        }
        file.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mode, view};
    use rune::{Env, Runtime};

    fn reopen(path: &Path) -> Huey {
        let mut s = Huey::new(Mode::Desktop);
        s.restore(path.into());
        s
    }

    #[test]
    fn a_stalled_save_does_not_block_input_and_only_the_latest_snapshot_follows() {
        use std::sync::mpsc::channel;
        use std::time::Duration;

        let (written, events) = channel();
        let (release, stalled) = channel();
        let saver = Saver::start(move |snapshot| {
            let first = snapshot.selected == Some(0);
            written.send((thread::current().id(), snapshot)).unwrap();
            if first {
                // A timeout fails the test instead of hanging if submit waits on I/O.
                stalled.recv_timeout(Duration::from_secs(5)).unwrap();
            }
        })
        .unwrap();
        let mut s = Huey::new(Mode::Desktop);
        s.saver = Some(Arc::new(saver));
        s.remember(0);
        let (writer, _) = events.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_ne!(writer, thread::current().id());
        for ink in 1..=100 {
            s.pet.location = Some([ink as f32, 90.]);
            s.remember(ink);
        }
        release.send(()).unwrap();
        s.saver.as_ref().unwrap().finish();
        let (last_writer, last) = events.try_recv().unwrap();
        assert_eq!(last_writer, writer);
        assert_eq!(last.position, Some([100., 90.]));
        assert_eq!(last.history, [100, 99, 98, 97, 96, 95]);
        assert_eq!(last.selected, Some(100));
        assert!(events.try_recv().is_err());
    }

    #[test]
    #[ignore = "manual timing probe for the interaction thread"]
    fn save_latency() {
        use std::time::{Duration, Instant};
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("desktop.json");
        let mut s = reopen(&file);
        let mut samples = Vec::with_capacity(2_000);
        for ink in 0..2_000 {
            let start = Instant::now();
            s.remember(ink);
            samples.push(start.elapsed());
            // Leave time for an independent writer to run between interactions.
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(s);
        assert_eq!(reopen(&file).selected, Some(1_999));
        samples.sort_unstable();
        eprintln!(
            "2,000 selections: median {:?}, p99 {:?}, max {:?}, over 8 ms: {}",
            samples[999],
            samples[1979],
            samples[1999],
            samples
                .iter()
                .filter(|&&t| t > Duration::from_millis(8))
                .count()
        );
    }

    #[test]
    fn only_a_completed_drag_moves_the_saved_position() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Huey/desktop.json");
        let mut rt = Runtime::new(reopen(&file), view, (1440., 900.), Env::default());
        rt.frame(0.);
        rt.pointer_down(130., 700.);
        rt.pointer_move(1130., 650.);
        rt.frame(0.1);
        assert!(rt.state.is_carried() && !file.exists());
        rt.pointer_up(1130., 650.);
        rt.frame(0.2);
        assert_eq!(rt.state.pet.location, Some([1024., 606.]));
        assert!(!rt.state.is_carried());
        drop(rt);
        assert!(file.exists());
        let restored = reopen(&file);
        assert_eq!(restored.pet.position(1440., 900.), [1024., 606.]);
        assert_eq!(restored.pet.position(960., 540.), [686., 358.]);
    }

    #[test]
    fn reopen_keeps_palette_order_and_wears_the_recalled_color() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("desktop.json");
        let mut rt = Runtime::new(reopen(&file), view, (1440., 900.), Env::default());
        rt.state.pet.location = Some([48., 72.]);
        for ink in [1, 0, 0xffffff, 3, 4, 5, 6] {
            rt.state.remember(ink);
        }
        rt.update(|s, tx| s.recall(0, tx));
        drop(rt);
        let s = reopen(&file);
        assert_eq!(s.pet.location, Some([48., 72.]));
        assert_eq!(s.history, [6, 5, 4, 3, 0xffffff, 0]);
        assert_eq!(s.selected, Some(0));
        assert_eq!(s.from, rgb(0));
        assert_eq!(s.to, rgb(0));
        assert!(!s.active() && !s.copied_visible(0.));
    }

    #[test]
    fn damaged_state_does_not_prevent_the_next_save() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("desktop.json");
        fs::write(&file, "{").unwrap();
        let mut s = reopen(&file);
        assert!(s.history.is_empty() && s.pet.location.is_none());
        s.remember(0x123456);
        drop(s);
        assert_eq!(reopen(&file).selected, Some(0x123456));
        fs::write(&file, r#"{"history":[16777216,2,2,1],"selected":4}"#).unwrap();
        let s = reopen(&file);
        assert_eq!(s.history, [2, 1]);
        assert_eq!(s.selected, Some(2));
    }
}
