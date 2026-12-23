use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use playdqmj1_engine::session::MAX_PREFERENCES_BYTES;

use crate::changes::merged;
use crate::config_dir::ConfigDir;
use crate::message::report;

pub const PACE: Pace = Pace {
    quiet: Duration::from_secs(1),
    retry: Duration::from_secs(5),
    lock: Duration::from_secs(1),
};

#[derive(Debug, Clone, Copy)]
pub struct Pace {
    quiet: Duration,
    retry: Duration,
    pub lock: Duration,
}

#[derive(Debug)]
pub struct Saver {
    inbox: Option<Sender<String>>,
    failures: Receiver<String>,
    thread: Option<JoinHandle<Option<String>>>,
}

impl Saver {
    pub fn start(
        dir: ConfigDir,
        name: &'static str,
        known: String,
        pace: Pace,
    ) -> io::Result<Self> {
        let (inbox, texts) = mpsc::channel();
        let (report, failures) = mpsc::channel();
        let writer = Writer {
            dir,
            name,
            known,
            pace,
            texts,
            report,
            unlocked: false,
        };
        let thread = thread::Builder::new()
            .name(String::from("settings writer"))
            .spawn(move || writer.run())?;
        Ok(Self {
            inbox: Some(inbox),
            failures,
            thread: Some(thread),
        })
    }

    pub fn save(&self, text: String) {
        if let Some(inbox) = self.inbox.as_ref() {
            drop(inbox.send(text));
        }
    }

    pub fn failure(&self) -> Option<String> {
        self.failures.try_recv().ok()
    }

    pub fn close(&mut self) -> Option<String> {
        drop(self.inbox.take());
        self.thread.take()?.join().ok()?
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        if let Some(failure) = self.close() {
            report(&failure);
        }
    }
}

struct Writer {
    dir: ConfigDir,
    name: &'static str,
    known: String,
    pace: Pace,
    texts: Receiver<String>,
    report: Sender<String>,
    unlocked: bool,
}

impl Writer {
    fn run(mut self) -> Option<String> {
        let mut unsaved = None;
        let mut failure = None;
        loop {
            let (text, open) = next(&self.texts, self.pace, unsaved.take());
            if let Some(text) = text {
                failure = self.try_write(&text, failure.as_deref());
                unsaved = failure.is_some().then_some(text);
            }
            if !open {
                return failure;
            }
        }
    }

    fn try_write(&mut self, text: &str, before: Option<&str>) -> Option<String> {
        let failed = self.write(text);
        if let Some(line) = failed.as_ref().filter(|_| failed.as_deref() != before) {
            drop(self.report.send(line.clone()));
        }
        failed
    }

    fn write(&mut self, text: &str) -> Option<String> {
        let Err(err) = self.merge(text) else {
            text.clone_into(&mut self.known);
            return None;
        };
        let path = self.dir.file(self.name);
        Some(format!("{} not saved: {err}", path.display()))
    }

    fn merge(&mut self, text: &str) -> io::Result<()> {
        let lock = self.dir.lock(self.name, self.pace.lock)?;
        self.tell_missing(lock.missing.as_ref());
        let found = self.dir.read(self.name, MAX_PREFERENCES_BYTES)?;
        let text = match found {
            Some(found) => merged(&found, &self.known, text),
            None => text.to_owned(),
        };
        self.dir.write(self.name, &text)?;
        Ok(())
    }

    fn tell_missing(&mut self, lock: Option<&io::Error>) {
        let was_unlocked = core::mem::replace(&mut self.unlocked, lock.is_some());
        if let Some(err) = lock.filter(|_| !was_unlocked) {
            drop(self.report.send(unlocked(self.name, err)));
        }
    }
}

pub fn unlocked(name: &str, err: &io::Error) -> String {
    format!("{name} is written without a lock: {err}")
}

fn next(texts: &Receiver<String>, pace: Pace, unsaved: Option<String>) -> (Option<String>, bool) {
    let first = if unsaved.is_some() {
        texts.recv_timeout(pace.retry)
    } else {
        texts.recv().map_err(|_| RecvTimeoutError::Disconnected)
    };
    let mut last = match first {
        Ok(text) => text,
        Err(err) => return (unsaved, err == RecvTimeoutError::Timeout),
    };
    loop {
        match texts.recv_timeout(pace.quiet) {
            Ok(text) => last = text,
            Err(err) => return (Some(last), err == RecvTimeoutError::Timeout),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::Instant;

    use super::*;
    use crate::scratch::Scratch;

    const HOUR: Duration = Duration::from_secs(3_600);
    const ONLY_ON_EXIT: Pace = Pace {
        quiet: HOUR,
        retry: HOUR,
        lock: PATIENCE,
    };
    const PATIENCE: Duration = Duration::from_secs(30);

    fn writer(dir: ConfigDir, known: &str, lock: Duration) -> (Writer, Receiver<String>) {
        let (report, failures) = mpsc::channel();
        let writer = Writer {
            dir,
            name: "s.conf",
            known: String::from(known),
            pace: Pace {
                lock,
                ..ONLY_ON_EXIT
            },
            texts: mpsc::channel().1,
            report,
            unlocked: false,
        };
        (writer, failures)
    }

    #[test]
    fn settings_another_program_locks_are_left_alone_and_the_app_still_closes() -> io::Result<()> {
        let scratch = Scratch::new("saver-locked")?;
        let dir = ConfigDir::at(scratch.path());
        dir.write("s.conf", "volume=5\n")?;
        let held = dir.lock("s.conf", Duration::ZERO)?;
        assert!(held.missing.is_none(), "{held:?}");
        let pace = Pace {
            lock: Duration::ZERO,
            ..ONLY_ON_EXIT
        };
        let known = String::from("volume=5\n");
        let mut saver = Saver::start(dir.clone(), "s.conf", known, pace)?;
        saver.save(String::from("volume=0\n"));
        let failure = saver.close().unwrap_or_default();
        assert!(
            failure.ends_with("not saved: another PlayDQMJ1 holds them"),
            "{failure}"
        );
        assert_eq!(dir.read("s.conf", 64)?.as_deref(), Some("volume=5\n"));
        drop(held);
        let (mut writer, failures) = writer(dir.clone(), "volume=5\n", Duration::ZERO);
        assert_eq!(writer.write("volume=0\n"), None);
        assert_eq!(dir.read("s.conf", 64)?.as_deref(), Some("volume=0\n"));
        assert_eq!(failures.try_iter().count(), 0);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn the_lock_is_held_until_the_last_byte_is_written() -> io::Result<()> {
        use std::io::Read;

        const MORE_THAN_A_PIPE_HOLDS: usize = 4 << 20;
        let scratch = Scratch::new("saver-held")?;
        let dir = ConfigDir::at(scratch.path());
        let pipe = dir.file(&format!(".s.conf.{}.tmp", std::process::id()));
        let made = std::process::Command::new("mkfifo").arg(&pipe).status()?;
        assert!(made.success());
        let (mut writer, _failures) = writer(dir.clone(), "", PATIENCE);
        let text = "#".repeat(MORE_THAN_A_PIPE_HOLDS);
        let writing = thread::spawn(move || writer.write(&text));
        let (sender, opened) = mpsc::channel();
        thread::spawn(move || sender.send(fs::File::open(&pipe)));
        let opened = opened.recv_timeout(PATIENCE);
        assert!(
            opened.is_ok(),
            "the settings do not go through their temporary file"
        );
        let mut reader = opened.map_err(io::Error::other)??;
        let taken = dir.lock("s.conf", Duration::ZERO);
        assert_eq!(
            taken.map_err(|err| err.kind()).err(),
            Some(io::ErrorKind::TimedOut)
        );
        let mut written = Vec::new();
        reader.read_to_end(&mut written)?;
        assert_eq!(written.len(), MORE_THAN_A_PIPE_HOLDS);
        drop(writing.join());
        assert!(dir.lock("s.conf", Duration::ZERO).is_ok());
        Ok(())
    }

    #[test]
    fn a_change_already_written_never_replaces_a_later_one_of_another_app() -> io::Result<()> {
        let scratch = Scratch::new("saver-known")?;
        let dir = ConfigDir::at(scratch.path());
        let known = "volume=5\nvsync=on\n";
        dir.write("s.conf", known)?;
        let (mut writer, _failures) = writer(dir.clone(), known, PATIENCE);
        assert_eq!(writer.write("volume=0\nvsync=on\n"), None);
        dir.write("s.conf", "volume=9\nvsync=on\n")?;
        assert_eq!(writer.write("volume=0\nvsync=off\n"), None);
        let text = dir.read("s.conf", 64)?;
        assert_eq!(text.as_deref(), Some("volume=9\nvsync=off\n"));
        Ok(())
    }

    #[test]
    fn a_missing_lock_is_told_once_while_it_lasts() {
        let (mut writer, told) = writer(ConfigDir::at(Path::new("/")), "", PATIENCE);
        let missing = io::Error::other("no lock service");
        for (lock, lines) in [
            (Some(&missing), 1),
            (Some(&missing), 0),
            (None, 0),
            (Some(&missing), 1),
        ] {
            writer.tell_missing(lock);
            assert_eq!(told.try_iter().count(), lines);
        }
    }

    #[test]
    fn close_changes_are_grouped_and_the_last_one_is_written_on_exit() -> io::Result<()> {
        let (sender, texts) = mpsc::channel();
        for text in ["one", "two", "three"] {
            drop(sender.send(String::from(text)));
        }
        drop(sender);
        let last = Some(String::from("three"));
        assert_eq!(next(&texts, ONLY_ON_EXIT, None), (last, false));
        assert_eq!(next(&texts, ONLY_ON_EXIT, None), (None, false));
        let (sender, texts) = mpsc::channel();
        drop(sender.send(String::from("new")));
        drop(sender);
        let old = Some(String::from("old"));
        let newest = Some(String::from("new"));
        assert_eq!(next(&texts, ONLY_ON_EXIT, old), (newest, false));

        let scratch = Scratch::new("saver-exit")?;
        let dir = ConfigDir::at(scratch.path());
        let saver = Saver::start(dir.clone(), "s.conf", String::new(), ONLY_ON_EXIT)?;
        saver.save(String::from("volume=1\n"));
        saver.save(String::from("volume=2\n"));
        drop(saver);
        assert_eq!(dir.read("s.conf", 64)?.as_deref(), Some("volume=2\n"));
        Ok(())
    }

    #[test]
    fn a_failed_write_is_reported_once_and_tried_again_until_it_succeeds() -> io::Result<()> {
        let scratch = Scratch::new("saver-retry")?;
        let blocked = scratch.path().join("folder");
        fs::write(&blocked, "")?;
        let dir = ConfigDir::at(&blocked);
        let pace = Pace {
            quiet: Duration::ZERO,
            retry: Duration::from_millis(1),
            lock: PATIENCE,
        };
        let mut saver = Saver::start(dir.clone(), "s.conf", String::new(), pace)?;
        saver.save(String::from("volume=1\n"));
        let failure = saver.failures.recv_timeout(PATIENCE);
        assert!(failure.is_ok_and(|text| text.contains("not saved")));
        fs::remove_file(&blocked)?;
        let start = Instant::now();
        while dir.read("s.conf", 64).ok().flatten().is_none() {
            assert!(start.elapsed() < PATIENCE, "never tried again");
            thread::yield_now();
        }
        assert_eq!(saver.failures.try_recv().ok(), None);
        assert_eq!(saver.close(), None);
        assert_eq!(dir.read("s.conf", 64)?.as_deref(), Some("volume=1\n"));
        Ok(())
    }

    #[test]
    fn a_text_still_unsaved_on_exit_is_tried_a_last_time() -> io::Result<()> {
        let scratch = Scratch::new("saver-last")?;
        let blocked = scratch.path().join("folder");
        let dir = ConfigDir::at(&blocked);
        let pace = Pace {
            quiet: Duration::ZERO,
            retry: HOUR,
            lock: PATIENCE,
        };
        for repaired in [true, false] {
            fs::write(&blocked, "")?;
            let mut saver = Saver::start(dir.clone(), "s.conf", String::new(), pace)?;
            saver.save(String::from("volume=1\n"));
            assert!(saver.failures.recv_timeout(PATIENCE).is_ok());
            if repaired {
                fs::remove_file(&blocked)?;
            }
            assert_eq!(saver.close().is_none(), repaired);
            if repaired {
                assert_eq!(dir.read("s.conf", 64)?.as_deref(), Some("volume=1\n"));
                fs::remove_dir_all(&blocked)?;
            }
        }
        Ok(())
    }

    #[test]
    fn a_failure_is_told_once_while_it_lasts_and_again_after_a_success() -> io::Result<()> {
        let scratch = Scratch::new("saver-once")?;
        let blocked = scratch.path().join("folder");
        let (mut writer, failures) = writer(ConfigDir::at(&blocked), "", PATIENCE);
        let mut failure = None;
        for (is_blocked, told) in [(true, 1), (true, 0), (false, 0), (true, 1)] {
            if is_blocked && !blocked.is_file() {
                drop(fs::remove_dir_all(&blocked));
                fs::write(&blocked, "")?;
            } else if !is_blocked {
                fs::remove_file(&blocked)?;
            }
            failure = writer.try_write("volume=1\n", failure.as_deref());
            assert_eq!(failure.is_some(), is_blocked);
            assert_eq!(failures.try_iter().count(), told);
        }
        Ok(())
    }

    #[test]
    fn two_writers_keep_the_changes_of_each_other() -> io::Result<()> {
        let scratch = Scratch::new("saver-two")?;
        let dir = ConfigDir::at(scratch.path());
        let known = "volume=5\nvsync=on\nrom=/a\n";
        dir.write("s.conf", known)?;
        let start = || Saver::start(dir.clone(), "s.conf", String::from(known), ONLY_ON_EXIT);
        let (one, two) = (start()?, start()?);
        one.save(String::from("volume=0\nvsync=on\nrom=/a\n"));
        two.save(String::from("volume=5\nvsync=off\n"));
        drop((one, two));
        let text = dir.read("s.conf", 64)?;
        assert_eq!(text.as_deref(), Some("volume=0\nvsync=off\n"));
        Ok(())
    }
}
