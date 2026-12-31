//! The apps for the analyzer's own screen: loading them, and leaving the analyzer alone while someone uses one. The part that talks to
//! the analyzer is r3361/apps.rs, and the list of the apps is in web/apps.js.
use crate::calwizard::lock;
use crate::console::Source;
use crate::prologix::Res;
use crate::r3361::apps::{battery_sizes, parts, work, Behind, Look, Set, MEMORY};
use crate::r3361::R3361;
use crate::saved::Setup;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

/// What's being done, how the last time ended, and what's known about the analyzer.
#[derive(Default)]
pub struct Apps {
    /// While it's running: since when, and what.
    since: Option<(Instant, &'static str)>,
    done: usize,
    size: usize,
    pub stop: bool,
    trouble: Option<String>,
    /// The copy of the settings memory that was made last.
    copy: Option<String>,
    found: Option<Look>,
    /// Someone uses an app, so nothing may be said to the analyzer. The settings from before, if they're to come back.
    pub away: Option<Setup>,
}

impl Apps {
    pub fn begin(&mut self, what: &'static str) {
        (self.since, self.done, self.size, self.stop, self.trouble) = (Some((Instant::now(), what)), 0, 0, false, None);
    }

    pub fn end(&mut self, res: Res<()>) {
        (self.since, self.trouble) = (None, res.err());
    }

    pub fn running(&self) -> bool {
        self.since.is_some()
    }

    pub fn found(&mut self, look: &Look) {
        self.found = Some(look.clone());
    }

    pub fn json(&self) -> Value {
        let left = |t: Instant| (self.done > 0).then(|| t.elapsed().as_secs_f64() * (self.size as f64 / self.done as f64 - 1.0).max(0.0));
        let behind = self.found.as_ref().map(|l| {
            let is = match l.behind {
                Behind::Nothing => "nothing",
                Behind::Ours => "ours",
                Behind::Older => "older",
            };
            json!({"is": is, "keys": l.keys, "traces": l.traces})
        });
        // what each one takes, so the page can tell how long a choice needs
        let mut sizes: Map<String, Value> = parts().iter().map(|p| (p.name.to_string(), json!({"size": p.at.len(), "needs": p.needs}))).collect();
        for (name, size) in ["battery", "guard"].into_iter().zip(battery_sizes()) {
            sizes.insert(name.into(), json!({"size": size}));
        }
        json!({"doing": self.since.map(|s| s.1), "done": self.done, "size": self.size, "left": self.since.and_then(|s| left(s.0)), "trouble": self.trouble,
               "behind": behind, "inside": self.found.as_ref().map(|l| l.inside.names()), "parts": sizes, "copy": self.copy, "away": self.away.is_some()})
    }
}

/// From what's in the analyzer to exactly this choice; to none of them if it's empty. `replace`: what the analyzer's owner has there may be
/// overwritten.
pub fn change(sa: &mut R3361, apps: &Mutex<Apps>, folder: &Path, want: Set, replace: bool) -> Res<()> {
    sa.source = Source::Backup;
    let mut step = |n: usize| {
        let mut a = lock(apps);
        a.done += n;
        if a.stop { Err("stopped. What was loaded so far does no harm, and the next time goes on from there".into()) } else { Ok(()) }
    };
    let mut look = sa.apps_look()?;
    lock(apps).found(&look);
    if want.is_empty() {
        if look.behind == Behind::Nothing {
            return Err("the apps aren't there".into());
        }
        return sa.apps_remove(&look, &mut step);
    }
    let (battery, size) = work(&look, want);
    lock(apps).size = size + if battery { MEMORY.len() } else { 0 };
    if battery {
        // the samples may have missed something, but this doesn't
        let copy = sa.settings_memory(&mut step)?;
        look = look.with(&copy);
        if look.in_the_way(want) && !replace {
            lock(apps).found(&look);
            return Err("there's something of yours in the way. Nothing was changed".into());
        }
        let name = format!("settings-memory-{}.bin", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        fs::create_dir_all(folder).and_then(|()| fs::write(folder.join(&name), copy)).map_err(|e| format!("could not save a copy of the settings memory to {}: {e}", folder.display()))?;
        lock(apps).copy = Some(name);
    }
    sa.apps_load(&look, want, &mut step)
}
