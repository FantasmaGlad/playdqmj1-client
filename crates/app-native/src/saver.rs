use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::config_dir::ConfigDir;
use crate::message::report;

pub const PACE: Pace = Pace {
    quiet: Duration::from_secs(1),
    retry: Duration::from_secs(5),
};

#[derive(Debug, Clone, Copy)]
pub struct Pace {
    quiet: Duration,
    retry: Duration,
}

#[derive(Debug)]
pub struct Saver {
    inbox: Option<Sender<String>>,
    failures: Receiver<String>,
    thread: Option<JoinHandle<Option<String>>>,
}

impl Saver {
    pub fn start(dir: ConfigDir, name: &'static str, pace: Pace) -> io::Result<Self> {
        let (inbox, texts) = mpsc::channel();
        let (report, failures) = mpsc::channel();
        let writer = Writer {
            dir,
            name,
            pace,
            texts,
            report,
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

    fn close(&mut self) -> Option<String> {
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
    pace: Pace,
    texts: Receiver<String>,
    report: Sender<String>,
}

impl Writer {
    fn run(self) -> Option<String> {
        let mut unsaved = None;
        let mut failure = None;
        loop {
            let (text, open) = next(&self.texts, self.pace, unsaved.take());
            if let Some(text) = text {
                let failed = self.write(&text);
                if let Some(line) = failed.as_ref() {
                    if failed != failure {
                        drop(self.report.send(line.clone()));
                    }
                    unsaved = Some(text);
                }
                failure = failed;
            }
            if !open {
                return failure;
            }
        }
    }

    fn write(&self, text: &str) -> Option<String> {
        let err = self.dir.write(self.name, text).err()?;
        let path = self.dir.file(self.name);
        Some(format!("{} not saved: {err}", path.display()))
    }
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

    use super::*;
    use crate::scratch::Scratch;

    const HOUR: Duration = Duration::from_secs(3_600);
    const ONLY_ON_EXIT: Pace = Pace {
        quiet: HOUR,
        retry: HOUR,
    };
    const PATIENCE: Duration = Duration::from_secs(30);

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

        let scratch = Scratch::new("saver-exit")?;
        let dir = ConfigDir::at(scratch.path());
        let saver = Saver::start(dir.clone(), "s.conf", ONLY_ON_EXIT)?;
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
        };
        let mut saver = Saver::start(dir.clone(), "s.conf", pace)?;
        saver.save(String::from("volume=1\n"));
        let failure = saver.failures.recv_timeout(PATIENCE);
        assert!(failure.is_ok_and(|text| text.contains("not saved")));
        fs::remove_file(&blocked)?;
        while dir.read("s.conf", 64).ok().flatten().is_none() {
            thread::yield_now();
        }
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
        };
        for repaired in [true, false] {
            fs::write(&blocked, "")?;
            let mut saver = Saver::start(dir.clone(), "s.conf", pace)?;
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
}
