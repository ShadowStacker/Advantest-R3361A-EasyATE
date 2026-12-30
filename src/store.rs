//! A folder of files of one kind, such as recordings: lists them, and gives them names people have typed.
use crate::prologix::Res;
use serde_json::{json, Map, Value};
use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::PathBuf;

pub struct Store {
    pub folder: PathBuf,
    /// What names of new files begin with.
    what: &'static str,
    extension: &'static str,
}

impl Store {
    pub fn new(folder: PathBuf, what: &'static str, extension: &'static str) -> Self {
        Self { folder, what, extension }
    }

    pub fn names(&self) -> Vec<String> {
        fs::read_dir(&self.folder).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.ends_with(self.extension)).collect()
    }

    /// Only for names that are in the folder, so that a request can't reach any other file.
    pub fn path(&self, name: &str) -> Res<PathBuf> {
        if self.names().iter().any(|n| n == name) { Ok(self.folder.join(name)) } else { Err(format!("\"{name}\" isn't there any more")) }
    }

    /// The file name for what someone has typed, without the characters that some system doesn't allow in one.
    pub fn file_name(&self, typed: &str) -> Res<String> {
        let fine = |c: char| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { ' ' } else { c };
        let name: String = typed.trim().trim_end_matches(self.extension).chars().map(fine).collect();
        let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(['.', ' ']).chars().take(80).collect();
        if name.is_empty() || cfg!(windows) && is_device(&name) { Err("that name can't be used".into()) } else { Ok(format!("{}{}", name.trim_end(), self.extension)) }
    }

    /// A new file with the time in its name.
    pub fn create(&self) -> Res<(String, File)> {
        let stamp = chrono::Local::now().format("%Y-%m-%d-%H%M%S");
        let make = || {
            fs::create_dir_all(&self.folder)?;
            for n in 1.. {
                let name = if n == 1 { format!("{}-{stamp}{}", self.what, self.extension) } else { format!("{}-{stamp}-{n}{}", self.what, self.extension) };
                match File::options().write(true).create_new(true).open(self.folder.join(&name)) {
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                    made => return Ok((name, made?)),
                }
            }
            unreachable!()
        };
        make().map_err(|e| self.cannot_save(&e))
    }

    /// Write a small file. If there is one of that name, only with `replace`.
    pub fn write(&self, name: &str, data: &[u8], replace: bool) -> Res<()> {
        if !replace && self.folder.join(name).exists() {
            return Err(self.exists(name));
        }
        fs::create_dir_all(&self.folder).and_then(|()| fs::write(self.folder.join(name), data)).map_err(|e| self.cannot_save(&e))
    }

    /// Write a new file with the name that someone has typed. The next one of the same name gets a number, and one without a name the time.
    pub fn keep(&self, typed: &str, data: &[u8]) -> Res<String> {
        if typed.trim().is_empty() {
            let (name, _) = self.create()?;
            return self.write(&name, data, true).map(|()| name);
        }
        let name = (1..).map(|n| self.file_name(&if n == 1 { typed.to_string() } else { format!("{} {n}", typed.trim()) }))
            .find(|f| f.as_ref().map_or(true, |f| !self.folder.join(f).exists())).expect("one of them is free")?;
        self.write(&name, data, false).map(|()| name)
    }

    fn cannot_save(&self, e: &std::io::Error) -> String {
        format!("could not save to {}: {e}", self.folder.display())
    }

    fn exists(&self, name: &str) -> String {
        format!("there already is a \"{}\"", name.trim_end_matches(self.extension))
    }

    pub fn delete(&self, name: &str) -> Res<()> {
        fs::remove_file(self.path(name)?).map_err(|e| format!("could not delete {name}: {e}"))
    }

    pub fn rename(&self, name: &str, to: &str) -> Res<String> {
        let (old, to) = (self.path(name)?, self.file_name(to)?);
        if to != name {
            // where "a" and "A" are the same file, that's still only a new name
            if self.folder.join(&to).exists() && to.to_lowercase() != name.to_lowercase() {
                return Err(self.exists(&to));
            }
            fs::rename(old, self.folder.join(&to)).map_err(|e| format!("could not rename {name}: {e}"))?;
        }
        Ok(to)
    }

    /// The PDF about a file has its name.
    pub fn as_pdf(&self, name: &str) -> String {
        format!("{}.pdf", name.trim_end_matches(self.extension))
    }

    /// A report about one of the files as a PDF, in Base64. The page makes that, and it's kept next to the file until something about that changes.
    pub fn keep_pdf(&self, name: &str, base64: &str) -> Res<String> {
        self.path(name)?;
        let data = from_base64(base64).filter(|d| d.starts_with(b"%PDF-")).ok_or("that isn't a PDF")?;
        let pdf = self.as_pdf(name);
        self.write(&pdf, &data, true).map(|()| pdf)
    }

    /// Where a PDF is. Like with the other files, a request can't reach anything else with that.
    pub fn pdf(&self, pdf: &str) -> Option<PathBuf> {
        self.path(&format!("{}{}", pdf.strip_suffix(".pdf")?, self.extension)).ok()?;
        Some(self.folder.join(pdf)).filter(|p| p.is_file())
    }

    /// Where one of the files or a PDF about it is.
    pub fn either(&self, name: &str) -> Option<PathBuf> {
        self.path(name).ok().or_else(|| self.pdf(name))
    }

    pub fn forget_pdf(&self, name: &str) {
        let _ = fs::remove_file(self.folder.join(self.as_pdf(name))); // mostly there's none
    }
}

/// Results of measurements, a file for each. Next to it is a PDF about it, if someone wanted one. In every file, `at` says when that was.
pub struct Records {
    pub store: Store,
    format: &'static str,
    /// Whether a file has what makes it useful.
    fine: fn(&Value) -> bool,
    /// The file that something was measured for last.
    pub last: Option<String>,
}

impl Records {
    /// `what`: what the names of files begin with. `format`: what they say about themselves.
    pub fn new(folder: PathBuf, what: &'static str, format: &'static str, fine: fn(&Value) -> bool) -> Self {
        Self { store: Store::new(folder, what, ".json"), format, fine, last: None }
    }

    /// A new file, with the name that someone has typed or none.
    pub fn keep(&mut self, typed: &str, mut all: Value) -> Res<String> {
        (all["format"], all["version"]) = (json!(self.format), json!(env!("CARGO_PKG_VERSION")));
        let name = self.store.keep(typed, all.to_string().as_bytes())?;
        self.last = Some(name.clone());
        Ok(name)
    }

    pub fn read(&self, name: &str) -> Option<Value> {
        let all: Value = serde_json::from_slice(&fs::read(self.store.path(name).ok()?).ok()?).ok()?;
        (all["format"] == self.format && (self.fine)(&all)).then_some(all)
    }

    pub fn change(&mut self, name: &str, change: impl FnOnce(&mut Value)) -> Res<()> {
        let mut all = self.read(name).ok_or("that file can't be read")?;
        change(&mut all);
        self.store.write(name, all.to_string().as_bytes(), true)?;
        self.store.forget_pdf(name);
        Ok(())
    }

    /// More was measured for it.
    pub fn add(&mut self, name: &str, change: impl FnOnce(&mut Value)) -> Res<()> {
        self.last = Some(name.into());
        self.change(name, change)
    }

    /// Someone has told more about what was measured.
    pub fn note(&mut self, name: &str, more: &Map<String, Value>) -> Res<()> {
        self.change(name, |all| if let Value::Object(notes) = &mut all["notes"] { notes.extend(more.clone()) })
    }

    pub fn delete(&mut self, name: &str) -> Res<()> {
        self.store.delete(name)?;
        self.store.forget_pdf(name);
        Ok(())
    }

    pub fn rename(&mut self, name: &str, to: &str) -> Res<String> {
        let new = self.store.rename(name, to)?;
        if new != name {
            self.store.forget_pdf(name);
        }
        if self.last.as_deref() == Some(name) {
            self.last = Some(new.clone());
        }
        Ok(new)
    }

    /// For a page: all of them, the newest first. `shorten` leaves out what the page doesn't need for its list.
    pub fn json(&self, shorten: impl Fn(&mut Value)) -> Value {
        let mut all: Vec<Value> = self.store.names().iter().filter_map(|n| {
            let mut one = self.read(n)?;
            one["name"] = json!(n);
            one["pdf"] = json!(self.store.pdf(&self.store.as_pdf(n)).is_some());
            shorten(&mut one);
            Some(one)
        }).collect();
        all.sort_by(|a, b| b["at"].as_f64().partial_cmp(&a["at"].as_f64()).unwrap_or(Ordering::Equal));
        json!({"folder": self.store.folder.display().to_string(), "last": self.last, "list": all})
    }
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut n) = (Vec::with_capacity(text.len() / 4 * 3), 0_u32, 0);
    for c in text.trim_end_matches('=').bytes() {
        let six = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        (bits, n) = (bits << 6 | u32::from(six), n + 6);
        if n >= 8 {
            n -= 8;
            out.push((bits >> n & 0xff) as u8);
        }
    }
    Some(out)
}

/// Names that Windows keeps for devices, with any extension.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim().to_uppercase();
    ["CON", "PRN", "AUX", "NUL"].contains(&&*stem) || ["COM", "LPT"].iter().any(|d| stem.strip_prefix(d).is_some_and(|n| n.len() == 1 && n != "0" && n.chars().all(|c| c.is_ascii_digit())))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A folder of its own for every test, gone afterwards.
    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let f = std::env::temp_dir().join(format!("easyate-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&f);
            Self(f)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn names_cannot_escape_the_folder() {
        let folder = Folder::new("store");
        let s = Store::new(folder.0.clone(), "note", ".txt");
        assert!(s.names().is_empty());
        let (name, file) = s.create().unwrap();
        drop(file);
        assert!(name.starts_with("note-2") && name.ends_with(".txt"), "{name}");
        assert_ne!(s.create().unwrap().0, name, "a second one in the same second");
        fs::write(folder.0.join("secret.md"), "x").unwrap();
        for bad in ["secret.md", "../secret.md", "../note.txt", "/etc/passwd", "", "."] {
            assert!(s.path(bad).is_err() && s.delete(bad).is_err() && s.rename(bad, "x").is_err(), "{bad}");
        }
        for bad in [" .. ", "/", "", " .txt", ". .", "\n"] {
            assert!(s.file_name(bad).is_err() && s.rename(&name, bad).is_err(), "{bad}");
        }
        assert_eq!(s.file_name("Attic/antenna:day 1").unwrap(), "Attic antenna day 1.txt");
        assert_eq!(s.file_name(&"é".repeat(200)).unwrap().chars().count(), 84);
        assert!(["aux", "Com1", "NUL.old"].iter().all(|n| is_device(n)) && !["Auxiliary", "COM10", "Com port", "2 m"].iter().any(|n| is_device(n)));
        let new = s.rename(&name, " ../Night: 915 MHz? ").unwrap();
        assert_eq!(new, "Night 915 MHz.txt");
        assert!(s.path(&new).is_ok() && s.path(&name).is_err());
        assert_eq!([" Day ", "Day", "Day"].map(|n| s.keep(n, n.as_bytes()).unwrap()), ["Day.txt", "Day 2.txt", "Day 3.txt"]);
        assert_eq!(fs::read(s.path(&s.keep("", b"x").unwrap()).unwrap()).unwrap(), b"x");
        s.delete("Day.txt").unwrap();
        s.write("Day.txt", b"1", false).unwrap();
        assert!(s.rename("Day.txt", "Night 915 MHz").unwrap_err().contains("already"), "must not replace another one");
        assert!(s.write("Day.txt", b"2", false).unwrap_err().contains("\"Day\""));
        s.write("Day.txt", b"2", true).unwrap();
        assert_eq!(fs::read(s.path("Day.txt").unwrap()).unwrap(), b"2");
        assert_eq!(s.rename("Day.txt", "day").unwrap(), "day.txt");
        s.delete(&new).unwrap();
        assert!(s.path(&new).is_err());
    }

    #[test]
    fn base64() {
        assert_eq!(from_base64("AAECA/8=").as_deref(), Some(&[0, 1, 2, 3, 255][..]));
        assert_eq!(from_base64("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/").map(|b| (b.len(), b[47])), Some((48, 0xbf)));
        assert!(from_base64("a b").is_none());
    }
}
