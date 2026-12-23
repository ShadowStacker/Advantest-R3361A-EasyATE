//! Log of everything sent to and received from the analyzer, for the terminal window.
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Who caused some traffic. `Survey`, `Poll` and `Eeprom` are high-volume and hidden by default.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    You,
    App,
    /// A key that was clicked on the front panel.
    Panel,
    Guard,
    Wizard,
    Survey,
    /// The ghost test, the noise finder and the mains test.
    Check,
    Poll,
    Eeprom,
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Source::You => "you",
            Source::App => "app",
            Source::Panel => "panel",
            Source::Guard => "guard",
            Source::Wizard => "wizard",
            Source::Survey => "survey",
            Source::Check => "check",
            Source::Poll => "poll",
            Source::Eeprom => "eeprom",
        }
    }

    fn background(self) -> bool {
        matches!(self, Source::Poll | Source::Eeprom | Source::Survey)
    }
}

struct Entry {
    n: u64,
    body: Value,
}

#[derive(Default)]
struct Rings {
    next: u64,
    main: VecDeque<Entry>,
    /// Kept apart so live polling can't push the interesting traffic out.
    background: VecDeque<Entry>,
}

const KEEP_MAIN: usize = 2000;
const KEEP_BACKGROUND: usize = 500;

#[derive(Default)]
pub struct Console(Mutex<Rings>);

impl Console {
    pub fn log(&self, src: Source, tx: &str, rx: Result<Option<String>, &str>, took: Duration) {
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let (rx, err) = match rx {
            Ok(r) => (r, None),
            Err(e) => (None, Some(e)),
        };
        let mut r = crate::calwizard::lock(&self.0);
        r.next += 1;
        let n = r.next;
        let body = json!({"n": n, "t": t, "src": src.name(), "tx": tx, "rx": rx, "err": err, "ms": took.as_millis() as u64});
        let (ring, keep) = if src.background() { (&mut r.background, KEEP_BACKGROUND) } else { (&mut r.main, KEEP_MAIN) };
        ring.push_back(Entry { n, body });
        if ring.len() > keep {
            ring.pop_front();
        }
    }

    /// Entries after number `since`, oldest first.
    pub fn since(&self, since: u64, background: bool) -> Value {
        let r = crate::calwizard::lock(&self.0);
        let mut out: Vec<&Entry> = r.main.iter().filter(|e| e.n > since).collect();
        if background {
            out.extend(r.background.iter().filter(|e| e.n > since));
            out.sort_by_key(|e| e.n);
        }
        json!({"last": r.next, "entries": out.iter().map(|e| &e.body).collect::<Vec<_>>()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polling_cannot_push_out_user_traffic() {
        let c = Console::default();
        c.log(Source::You, "CF?", Ok(Some("1".into())), Duration::ZERO);
        for _ in 0..3000 {
            c.log(Source::Poll, "FA?", Err("timeout"), Duration::ZERO);
        }
        assert_eq!(c.since(0, false)["entries"].as_array().unwrap().len(), 1);
        let all = c.since(0, true);
        assert_eq!(all["entries"].as_array().unwrap().len(), 1 + KEEP_BACKGROUND);
        assert_eq!(all["last"], 3001);
        assert_eq!(c.since(3000, true)["entries"].as_array().unwrap().len(), 1);
    }
}
