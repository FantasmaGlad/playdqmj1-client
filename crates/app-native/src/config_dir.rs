use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{env, process, thread};

use crate::window::APPLICATION_ID;

const REFUSED_COPIES: usize = 9;
const LOCK_CHECK: Duration = Duration::from_millis(20);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigDir(PathBuf);

impl ConfigDir {
    pub fn locate() -> Option<Self> {
        Self::on(env::consts::OS, |name| env::var_os(name))
    }

    fn on(system: &str, variable: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let folder = |name| {
            variable(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let path = match system {
            "windows" => folder("APPDATA")?.join("PlayDQMJ1"),
            "macos" => folder("HOME")?
                .join("Library/Application Support")
                .join(APPLICATION_ID),
            _ => folder("XDG_CONFIG_HOME")
                .or_else(|| folder("HOME").map(|home| home.join(".config")))?
                .join("playdqmj1"),
        };
        Some(Self(path))
    }

    #[cfg(test)]
    pub fn at(path: &Path) -> Self {
        Self(path.to_owned())
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn read(&self, name: &str, max_bytes: usize) -> io::Result<Option<String>> {
        let path = self.file(name);
        let refuse = |reason: String| Err(io::Error::new(io::ErrorKind::InvalidData, reason));
        match fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => return refuse(String::from("not a regular file")),
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err),
        }
        let mut bytes = Vec::new();
        File::open(&path)?
            .take(max_bytes as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > max_bytes {
            return refuse(format!("larger than {max_bytes} bytes"));
        }
        String::from_utf8(bytes)
            .map(Some)
            .or_else(|err| refuse(err.to_string()))
    }

    pub fn set_aside(&self, name: &str) -> io::Result<PathBuf> {
        for copy in 1..=REFUSED_COPIES {
            let kept = self.file(&match copy {
                1 => format!("{name}.refused"),
                _ => format!("{name}.refused.{copy}"),
            });
            match File::create_new(&kept) {
                Ok(_) => {}
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
            if let Err(err) = fs::rename(self.file(name), &kept) {
                drop(fs::remove_file(&kept));
                return Err(err);
            }
            return Ok(kept);
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{REFUSED_COPIES} refused files are already kept"),
        ))
    }

    pub fn lock(&self, name: &str, patience: Duration) -> io::Result<Lock> {
        create_private_dir(&self.0)?;
        let file = File::create(self.file(&format!(".{name}.lock")))?;
        Lock::take(file, patience, File::try_lock)
    }

    pub fn write(&self, name: &str, text: &str) -> io::Result<PathBuf> {
        create_private_dir(&self.0)?;
        let path = self.file(name);
        let temporary = self.file(&format!(".{name}.{}.tmp", process::id()));
        let replaced = write_synced(&temporary, text).and_then(|()| fs::rename(&temporary, &path));
        if let Err(err) = replaced {
            drop(fs::remove_file(&temporary));
            return Err(err);
        }
        sync_dir(&self.0)?;
        Ok(path)
    }
}

#[derive(Debug)]
pub struct Lock {
    file: File,
    pub missing: Option<io::Error>,
}

impl Lock {
    fn take(
        file: File,
        patience: Duration,
        attempt: impl Fn(&File) -> Result<(), TryLockError>,
    ) -> io::Result<Self> {
        let missing = acquired(patience, || attempt(&file))?;
        Ok(Self { file, missing })
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        drop(self.file.unlock());
    }
}

fn acquired(
    patience: Duration,
    attempt: impl Fn() -> Result<(), TryLockError>,
) -> io::Result<Option<io::Error>> {
    let start = Instant::now();
    loop {
        match attempt() {
            Ok(()) => return Ok(None),
            Err(TryLockError::Error(err)) => return Ok(Some(err)),
            Err(TryLockError::WouldBlock) if start.elapsed() >= patience => {
                let reason = "another PlayDQMJ1 holds them";
                return Err(io::Error::new(io::ErrorKind::TimedOut, reason));
            }
            Err(TryLockError::WouldBlock) => thread::sleep(LOCK_CHECK.min(patience)),
        }
    }
}

fn write_synced(path: &Path, text: &str) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

#[cfg(unix)]
fn create_private_dir(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;

    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

#[cfg(not(unix))]
fn create_private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

#[cfg(unix)]
fn sync_dir(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "same signature as the unix call")]
const fn sync_dir(_: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    #[cfg(unix)]
    #[test]
    fn each_system_has_its_own_folder_and_a_relative_one_is_refused() {
        let on = |system: &str, set: &[(&str, &str)]| {
            let found = ConfigDir::on(system, |name| {
                let value = set.iter().find(|(key, _)| *key == name);
                value.map(|(_, value)| OsString::from(value))
            });
            found.map(|dir| dir.0.display().to_string())
        };
        let home = ("HOME", "/home/p");
        for (system, set, expected) in [
            ("linux", &[home][..], Some("/home/p/.config/playdqmj1")),
            (
                "linux",
                &[home, ("XDG_CONFIG_HOME", "/cfg")],
                Some("/cfg/playdqmj1"),
            ),
            (
                "linux",
                &[home, ("XDG_CONFIG_HOME", "cfg")],
                Some("/home/p/.config/playdqmj1"),
            ),
            (
                "macos",
                &[home],
                Some("/home/p/Library/Application Support/wiki.dqmj1.PlayDQMJ1"),
            ),
            ("windows", &[("APPDATA", "/data")], Some("/data/PlayDQMJ1")),
            ("windows", &[home], None),
            ("linux", &[], None),
        ] {
            assert_eq!(on(system, set).as_deref(), expected, "{system} {set:?}");
        }
    }

    #[test]
    fn a_write_replaces_the_file_and_leaves_nothing_else() -> io::Result<()> {
        let scratch = Scratch::new("config-write")?;
        let dir = ConfigDir::at(&scratch.path().join("a/b"));
        assert_eq!(dir.read("s.conf", 8)?, None);
        for text in ["one\n", "two\n"] {
            dir.write("s.conf", text)?;
            assert_eq!(dir.read("s.conf", 8)?.as_deref(), Some(text));
        }
        assert_eq!(fs::read_dir(&dir.0)?.count(), 1);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_new_folder_is_open_to_its_owner_only() -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;

        let scratch = Scratch::new("config-mode")?;
        let dir = ConfigDir::at(&scratch.path().join("a"));
        dir.write("s.conf", "one\n")?;
        let mode = fs::metadata(&dir.0)?.permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        Ok(())
    }

    #[test]
    fn a_large_binary_or_misplaced_file_is_refused_with_its_reason() -> io::Result<()> {
        let scratch = Scratch::new("config-read")?;
        let dir = ConfigDir::at(scratch.path());
        let reason = |name: &str| dir.read(name, 4).map_err(|err| err.to_string());
        fs::write(dir.file("fits"), "1234")?;
        assert_eq!(reason("fits"), Ok(Some(String::from("1234"))));
        fs::write(dir.file("large"), "12345")?;
        assert_eq!(reason("large"), Err(String::from("larger than 4 bytes")));
        fs::write(dir.file("binary"), [0xFF, 0xFE])?;
        assert!(reason("binary").is_err());
        fs::create_dir(dir.file("folder"))?;
        assert_eq!(reason("folder"), Err(String::from("not a regular file")));
        assert!(dir.write("folder", "text").is_err());
        assert_eq!(fs::read_dir(scratch.path())?.count(), 4);
        Ok(())
    }

    #[test]
    fn a_lock_is_awaited_for_a_bounded_time_and_a_missing_one_is_named() {
        let attempts = std::cell::Cell::new(0);
        let count = || attempts.replace(attempts.get() + 1);
        let taken = acquired(Duration::MAX, || match count() {
            0 | 1 => Err(TryLockError::WouldBlock),
            _ => Ok(()),
        });
        assert!(matches!(taken, Ok(None)), "{taken:?}");
        assert_eq!(attempts.get(), 3);
        let held = acquired(Duration::ZERO, || Err(TryLockError::WouldBlock));
        let kind = held.map_err(|err| err.kind()).err();
        assert_eq!(kind, Some(io::ErrorKind::TimedOut));
        let absent = || Err(TryLockError::Error(io::Error::other("no lock service")));
        let missing = acquired(Duration::ZERO, absent).ok().flatten();
        assert_eq!(
            missing.map(|err| err.to_string()).as_deref(),
            Some("no lock service")
        );
    }

    #[test]
    fn a_lock_that_the_folder_cannot_give_says_why() -> io::Result<()> {
        let scratch = Scratch::new("config-no-lock")?;
        let file = || File::create(scratch.path().join("lock"));
        let absent = |_: &File| Err(TryLockError::Error(io::Error::other("no lock service")));
        let lock = Lock::take(file()?, Duration::ZERO, absent)?;
        let told = lock.missing.as_ref().map(io::Error::to_string);
        assert_eq!(told.as_deref(), Some("no lock service"));
        assert!(
            Lock::take(file()?, Duration::ZERO, |_| Ok(()))?
                .missing
                .is_none()
        );
        Ok(())
    }

    #[test]
    fn a_refused_file_never_replaces_one_already_kept() -> io::Result<()> {
        let scratch = Scratch::new("config-aside")?;
        let dir = ConfigDir::at(scratch.path());
        for copy in 1..=REFUSED_COPIES {
            dir.write("s.conf", &copy.to_string())?;
            dir.set_aside("s.conf")?;
        }
        dir.write("s.conf", "last")?;
        assert!(dir.set_aside("s.conf").is_err());
        assert_eq!(dir.read("s.conf", 8)?.as_deref(), Some("last"));
        assert_eq!(dir.read("s.conf.refused", 8)?.as_deref(), Some("1"));
        for copy in 2..=REFUSED_COPIES {
            let kept = dir.read(&format!("s.conf.refused.{copy}"), 8)?;
            assert_eq!(kept, Some(copy.to_string()));
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_reader_never_sees_a_file_half_written() -> io::Result<()> {
        let scratch = Scratch::new("config-atomic")?;
        let dir = ConfigDir::at(scratch.path());
        dir.write("s.conf", "one\n")?;
        let mut opened = File::open(dir.file("s.conf"))?;
        dir.write("s.conf", "two\n")?;
        let mut text = String::new();
        opened.read_to_string(&mut text)?;
        assert_eq!(text, "one\n");
        Ok(())
    }

    #[test]
    fn a_lock_ends_with_its_owner_although_a_child_process_still_shares_its_file() -> io::Result<()>
    {
        let scratch = Scratch::new("config-shared-lock")?;
        let dir = ConfigDir::at(scratch.path());
        let held = dir.lock("s.conf", Duration::ZERO)?;
        let inherited = held.file.try_clone()?;
        assert!(dir.lock("s.conf", Duration::ZERO).is_err());
        drop(held);
        assert!(dir.lock("s.conf", Duration::ZERO)?.missing.is_none());
        drop(inherited);
        Ok(())
    }
}
