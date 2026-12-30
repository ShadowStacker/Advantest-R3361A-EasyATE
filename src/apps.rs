//! The apps for the analyzer's own screen: loading them, and leaving the analyzer alone while someone uses one. The part that talks to
//! the analyzer is r3361/apps.rs, and the list of the apps is in web/apps.js.
use crate::calwizard::lock;
use crate::console::Source;
use crate::prologix::Res;
use crate::r3361::apps::{behind, work, Behind, Look, MEMORY};
use crate::r3361::R3361;
use crate::saved::Setup;
use serde_json::{json, Value};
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
    found: Option<(Behind, bool)>,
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
        self.found = Some((look.behind, look.loaded));
    }

    /// Whether the maze and the waterfall can be started, and the others.
    pub fn ready(&self) -> (bool, bool) {
        self.found.map_or((false, false), |(b, loaded)| (b == Behind::Ours, b == Behind::Ours && loaded))
    }

    pub fn json(&self) -> Value {
        let left = |t: Instant| (self.done > 0).then(|| t.elapsed().as_secs_f64() * (self.size as f64 / self.done as f64 - 1.0).max(0.0));
        let behind = self.found.map(|(b, _)| match b {
            Behind::Nothing => json!({"is": "nothing"}),
            Behind::Ours => json!({"is": "ours"}),
            Behind::Older => json!({"is": "older"}),
            Behind::Theirs { keys, traces } => json!({"is": "theirs", "keys": keys, "traces": traces}),
        });
        json!({"doing": self.since.map(|s| s.1), "done": self.done, "size": self.size, "left": self.since.and_then(|s| left(s.0)), "trouble": self.trouble,
               "behind": behind, "loaded": self.found.map(|f| f.1), "copy": self.copy, "away": self.away.is_some()})
    }
}

/// Load them, or take them out. `replace`: what the analyzer's owner has there may be overwritten.
pub fn change(sa: &mut R3361, apps: &Mutex<Apps>, folder: &Path, remove: bool, replace: bool) -> Res<()> {
    sa.source = Source::Backup;
    let mut step = |n: usize| {
        let mut a = lock(apps);
        a.done += n;
        if a.stop { Err("stopped. What was loaded so far does no harm, but it can't be started".into()) } else { Ok(()) }
    };
    let look = sa.apps_look()?;
    lock(apps).found(&look);
    if remove {
        if !matches!(look.behind, Behind::Ours | Behind::Older) {
            return Err("the apps aren't there".into());
        }
        return sa.apps_remove(&mut step);
    }
    let battery = look.behind != Behind::Ours;
    lock(apps).size = work(battery) + if battery { MEMORY.len() } else { 0 };
    if battery {
        // the samples may have missed something, but this doesn't
        let copy = sa.settings_memory(&mut step)?;
        let behind = behind(&copy);
        if matches!(behind, Behind::Theirs { .. }) && !replace {
            lock(apps).found(&Look { behind, loaded: look.loaded });
            return Err("there's something of yours in the way. Nothing was changed".into());
        }
        let name = format!("settings-memory-{}.bin", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        fs::create_dir_all(folder).and_then(|()| fs::write(folder.join(&name), copy)).map_err(|e| format!("could not save a copy of the settings memory to {}: {e}", folder.display()))?;
        lock(apps).copy = Some(name);
    }
    sa.apps_load(battery, &mut step)
}
