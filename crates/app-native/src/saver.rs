use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::config_dir::ConfigDir;

pub const QUIET: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub struct Saver {
    inbox: Option<Sender<String>>,
    failures: Receiver<String>,
    thread: Option<JoinHandle<()>>,
}

impl Saver {
    pub fn start(dir: ConfigDir, name: &'static str, quiet: Duration) -> io::Result<Self> {
        let (inbox, texts) = mpsc::channel();
        let (report, failures) = mpsc::channel();
        let work = move || {
            while let Some(text) = settled(&texts, quiet) {
                if let Err(err) = dir.write(name, &text) {
                    let path = dir.file(name);
                    drop(report.send(format!("{} not saved: {err}", path.display())));
                }
            }
        };
        let thread = thread::Builder::new()
            .name(String::from("settings writer"))
            .spawn(work)?;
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
}

impl Drop for Saver {
    fn drop(&mut self) {
        drop(self.inbox.take());
        if let Some(thread) = self.thread.take() {
            drop(thread.join());
        }
    }
}

fn settled(texts: &Receiver<String>, quiet: Duration) -> Option<String> {
    let mut last = texts.recv().ok()?;
    loop {
        match texts.recv_timeout(quiet) {
            Ok(text) => last = text,
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return Some(last),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::scratch::Scratch;

    #[test]
    fn close_changes_are_grouped_and_the_last_one_is_written_on_exit() -> io::Result<()> {
        let (sender, texts) = mpsc::channel();
        for text in ["one", "two", "three"] {
            drop(sender.send(String::from(text)));
        }
        drop(sender);
        let hour = Duration::from_secs(3_600);
        assert_eq!(settled(&texts, hour).as_deref(), Some("three"));
        assert_eq!(settled(&texts, hour), None);

        let scratch = Scratch::new("saver-exit")?;
        let dir = ConfigDir::at(scratch.path());
        let saver = Saver::start(dir.clone(), "s.conf", hour)?;
        saver.save(String::from("volume=1\n"));
        saver.save(String::from("volume=2\n"));
        drop(saver);
        assert_eq!(dir.read("s.conf", 64)?.as_deref(), Some("volume=2\n"));
        Ok(())
    }

    #[test]
    fn a_failed_write_is_reported() -> io::Result<()> {
        let scratch = Scratch::new("saver-failure")?;
        let blocked = scratch.path().join("file");
        fs::write(&blocked, "")?;
        let saver = Saver::start(ConfigDir::at(&blocked), "s.conf", Duration::ZERO)?;
        saver.save(String::from("volume=1\n"));
        let failure = saver.failures.recv_timeout(Duration::from_secs(10));
        assert!(failure.is_ok_and(|text| text.contains("not saved")));
        Ok(())
    }
}
