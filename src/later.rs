//! A file that takes its time. Whoever measures only hands over what's to be written and goes on at once. A thread of its own does the
//! writing, and if the disk is busy for some seconds, everything waits in memory meanwhile, in its order.

use crate::calwizard::lock;
use std::io::{self, Seek, SeekFrom, Write};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

/// How many bytes may wait. That's hours of the fastest recording: by then, the disk is gone and not just busy.
const MOST: u64 = 1 << 26;
/// How long someone who reads waits for what isn't in the file yet.
const PATIENCE: Duration = Duration::from_secs(20);

enum Job {
    /// At the end of the file.
    Add(Vec<u8>),
    /// Over what's at its beginning.
    Begin(Vec<u8>),
}

#[derive(Default)]
struct State {
    /// Bytes that were handed over, and those that are done with.
    given: u64,
    done: u64,
    error: Option<io::Error>,
    failed: bool,
}

type Shared = Arc<(Mutex<State>, Condvar)>;

pub struct Later {
    /// None once it's closed.
    jobs: Option<Sender<Job>>,
    shared: Shared,
    thread: Option<JoinHandle<()>>,
}

impl Later {
    /// `file` has to be at its end.
    pub fn new(mut file: impl Write + Seek + Send + 'static) -> Self {
        let (jobs, todo) = channel::<Job>();
        let shared = Shared::default();
        let state = shared.clone();
        let thread = std::thread::spawn(move || {
            for job in todo {
                // after an error, nothing that comes later is of any use
                let failed = lock(&state.0).failed;
                let (n, result) = match &job {
                    Job::Add(b) => (b.len(), if failed { Ok(()) } else { file.write_all(b) }),
                    Job::Begin(b) => (b.len(), if failed { Ok(()) } else { begin(&mut file, b) }),
                };
                let mut s = lock(&state.0);
                s.done += n as u64;
                if let Err(e) = result {
                    (s.error, s.failed) = (Some(e), true);
                }
                state.1.notify_all();
            }
        });
        Self { jobs: Some(jobs), shared, thread: Some(thread) }
    }

    /// Something for the end of the file. An error may be that of something earlier.
    pub fn add(&self, b: Vec<u8>) -> io::Result<()> {
        self.give(b.len(), Job::Add(b))
    }

    /// Something that replaces the beginning of the file.
    pub fn begin(&self, b: Vec<u8>) -> io::Result<()> {
        self.give(b.len(), Job::Begin(b))
    }

    fn give(&self, n: usize, job: Job) -> io::Result<()> {
        let mut s = lock(&self.shared.0);
        if s.failed {
            return Err(s.error.take().unwrap_or_else(|| io::Error::other("the file can't be written any more")));
        }
        if s.given - s.done > MOST {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the disk doesn't take anything any more"));
        }
        s.given += n as u64;
        drop(s);
        self.jobs.as_ref().and_then(|j| j.send(job).ok()).ok_or_else(|| io::Error::other("the file is closed"))
    }

    /// Something to call without holding any lock: it waits until all that was handed over so far is in the file.
    pub fn written(&self) -> impl FnOnce() + use<> {
        let (shared, goal) = (self.shared.clone(), lock(&self.shared.0).given);
        move || {
            let _ = shared.1.wait_timeout_while(lock(&shared.0), PATIENCE, |s| s.done < goal && !s.failed).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Writes the rest and closes the file.
    pub fn close(mut self) -> io::Result<()> {
        self.end();
        lock(&self.shared.0).error.take().map_or(Ok(()), Err)
    }

    fn end(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// So that the file is closed for sure: Windows can't delete or rename it otherwise.
impl Drop for Later {
    fn drop(&mut self) {
        self.end();
    }
}

fn begin(file: &mut (impl Write + Seek), b: &[u8]) -> io::Result<()> {
    file.seek(SeekFrom::Start(0))?;
    file.write_all(b)?;
    file.seek(SeekFrom::End(0)).map(|_| ())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::Instant;

    /// A disk that's busy for a while before it takes something, and full after `room` bytes.
    pub struct Slow<F> {
        pub file: F,
        pub busy: Duration,
        pub room: usize,
    }

    impl<F: Write> Write for Slow<F> {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            std::thread::sleep(self.busy);
            self.room = self.room.checked_sub(b.len()).ok_or(io::ErrorKind::StorageFull)?;
            self.file.write(b)
        }
        fn flush(&mut self) -> io::Result<()> { self.file.flush() }
    }

    impl<F: Seek> Seek for Slow<F> {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> { self.file.seek(to) }
    }

    /// Something to look into while it's written.
    #[derive(Clone, Default)]
    struct Disk(Arc<Mutex<Cursor<Vec<u8>>>>);

    impl Write for Disk {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> { lock(&self.0).write(b) }
        fn flush(&mut self) -> io::Result<()> { Ok(()) }
    }

    impl Seek for Disk {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> { lock(&self.0).seek(to) }
    }

    fn slow(ms: u64, room: usize) -> (Later, Disk) {
        let file = Disk::default();
        (Later::new(Slow { file: file.clone(), busy: Duration::from_millis(ms), room }), file)
    }

    #[test]
    fn nobody_waits_for_a_busy_disk_and_nothing_gets_lost() {
        let (file, disk) = slow(20, 1000);
        let start = Instant::now();
        for i in 0..20_u8 {
            file.add(vec![i; 10]).unwrap();
        }
        file.begin(b"head".to_vec()).unwrap();
        file.add(vec![99; 3]).unwrap();
        assert!(start.elapsed() < Duration::from_millis(200), "{:?}", start.elapsed());
        file.written()();
        let want: Vec<u8> = b"head".iter().copied().chain((0..20_u8).flat_map(|i| [i; 10]).skip(4)).chain([99; 3]).collect();
        assert_eq!(*lock(&disk.0).get_ref(), want);
        file.add(vec![100]).unwrap();
        file.close().unwrap();
        assert_eq!(lock(&disk.0).get_ref().last(), Some(&100));
    }

    #[test]
    fn a_full_disk_is_told() {
        let (file, disk) = slow(1, 25);
        (0..3).for_each(|_| file.add(vec![1; 10]).unwrap());
        file.written()();
        assert_eq!(file.add(vec![1; 5]).unwrap_err().kind(), io::ErrorKind::StorageFull);
        assert!(file.add(vec![1; 5]).is_err());
        assert_eq!(lock(&disk.0).get_ref().len(), 20);
        // also if it's only the last thing that didn't fit
        let (file, _) = slow(1, 5);
        file.add(vec![1; 10]).unwrap();
        assert_eq!(file.close().unwrap_err().kind(), io::ErrorKind::StorageFull);
    }
}
