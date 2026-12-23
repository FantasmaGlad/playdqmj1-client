use core::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use playdqmj1_core::nds::digest::RomHasher;
use playdqmj1_engine::rom_store::{RomSizeError, check_rom_size};

const SLICE_BYTES: usize = 4 << 20;

#[derive(Debug)]
pub struct RomFile {
    pub path: PathBuf,
    pub bytes: Arc<Vec<u8>>,
}

#[derive(Debug)]
pub enum ReadError {
    Io(io::Error),
    NotAFile,
    Size(RomSizeError),
    Memory(u64),
    Superseded,
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "{err}"),
            Self::NotAFile => f.write_str("not a regular file"),
            Self::Size(err) => write!(f, "{err}"),
            Self::Memory(size) => write!(f, "not enough memory for {size} bytes"),
            Self::Superseded => f.write_str("another ROM was chosen"),
        }
    }
}

impl core::error::Error for ReadError {}

impl From<io::Error> for ReadError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

pub fn describe(path: &Path, err: &ReadError) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    format!("{err} ({})", name.display())
}

pub fn read_rom(
    path: &Path,
    mut progress: impl FnMut(u64, u64) -> bool,
) -> Result<RomFile, ReadError> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(ReadError::NotAFile);
    }
    let size = metadata.len();
    check_rom_size(size).map_err(ReadError::Size)?;
    let mut file = File::open(path)?;
    let mut bytes = Vec::new();
    usize::try_from(size)
        .ok()
        .and_then(|len| bytes.try_reserve_exact(len).ok())
        .ok_or(ReadError::Memory(size))?;
    while (bytes.len() as u64) < size {
        if !progress(bytes.len() as u64, size) {
            return Err(ReadError::Superseded);
        }
        let left = size - bytes.len() as u64;
        let read = (&mut file)
            .take(left.min(SLICE_BYTES as u64))
            .read_to_end(&mut bytes)?;
        if read == 0 {
            return Err(ReadError::Io(io::ErrorKind::UnexpectedEof.into()));
        }
    }
    Ok(RomFile {
        path: path.to_owned(),
        bytes: Arc::new(bytes),
    })
}

pub fn digest(bytes: &[u8], mut wanted: impl FnMut() -> bool) -> Option<[u8; 32]> {
    let mut hasher = RomHasher::new();
    for slice in bytes.chunks(SLICE_BYTES) {
        if !wanted() {
            return None;
        }
        hasher.update(slice);
    }
    Some(hasher.finalize())
}

#[derive(Debug)]
pub enum RomEvent {
    Progress { done: u64, total: u64 },
    Read(RomFile),
    Digest([u8; 32]),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket(u32);

#[derive(Debug, Default)]
pub struct RomReader {
    latest: Arc<AtomicU32>,
    mounted: Arc<AtomicU32>,
}

impl RomReader {
    pub fn read(
        &self,
        path: PathBuf,
        send: impl Fn(Ticket, RomEvent) + Send + 'static,
    ) -> io::Result<()> {
        let ticket = Ticket(self.latest.fetch_add(1, Ordering::Relaxed).wrapping_add(1));
        let (latest, mounted) = (Arc::clone(&self.latest), Arc::clone(&self.mounted));
        let work = move || {
            let is_latest = || latest.load(Ordering::Relaxed) == ticket.0;
            let read = read_rom(&path, |done, total| {
                send(ticket, RomEvent::Progress { done, total });
                is_latest()
            });
            match read {
                Ok(rom) => {
                    let bytes = Arc::clone(&rom.bytes);
                    send(ticket, RomEvent::Read(rom));
                    let is_mounted = || mounted.load(Ordering::Relaxed) == ticket.0;
                    if let Some(digest) = digest(&bytes, || is_latest() || is_mounted()) {
                        send(ticket, RomEvent::Digest(digest));
                    }
                }
                Err(ReadError::Superseded) => {}
                Err(err) => send(ticket, RomEvent::Failed(describe(&path, &err))),
            }
        };
        thread::Builder::new()
            .name(String::from("rom reader"))
            .spawn(work)
            .map(drop)
    }

    pub fn is_latest(&self, ticket: Ticket) -> bool {
        self.latest.load(Ordering::Relaxed) == ticket.0
    }

    pub fn mount(&self, ticket: Ticket) {
        self.mounted.store(ticket.0, Ordering::Relaxed);
    }

    pub fn is_mounted(&self, ticket: Ticket) -> bool {
        self.mounted.load(Ordering::Relaxed) == ticket.0
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use playdqmj1_core::nds::digest::sha256;
    use playdqmj1_engine::rom_store::MAX_ROM_BYTES;

    use super::*;
    use crate::scratch::Scratch;

    #[test]
    fn a_file_is_read_whole_with_its_progress_and_digest() -> Result<(), Box<dyn core::error::Error>>
    {
        let scratch = Scratch::new("rom-read")?;
        let path = scratch.path().join("rom.nds");
        let content: Vec<u8> = (0..SLICE_BYTES + 7).map(|i| i as u8).collect();
        fs::write(&path, &content)?;
        let mut steps = Vec::new();
        let rom = read_rom(&path, |done, total| {
            steps.push((done, total));
            true
        })?;
        let total = content.len() as u64;
        assert_eq!(steps, [(0, total), (SLICE_BYTES as u64, total)]);
        assert_eq!(digest(&rom.bytes, || true), Some(sha256(&content)));
        assert_eq!(digest(&rom.bytes, || false), None);
        assert!(*rom.bytes == content);
        Ok(())
    }

    #[test]
    fn the_size_and_the_kind_are_checked_before_the_file_is_opened()
    -> Result<(), Box<dyn core::error::Error>> {
        let scratch = Scratch::new("rom-refused")?;
        let refused = |path: &Path| match read_rom(path, |_, _| true) {
            Ok(_) => String::from("read"),
            Err(err) => describe(path, &err),
        };
        let path = scratch.path().join("large.nds");
        File::create(&path)?.set_len(MAX_ROM_BYTES + 1)?;
        assert_eq!(
            refused(&path),
            "ROM size 536870913 is outside 1 to 536870912 bytes (large.nds)"
        );
        File::create(&path)?;
        assert_eq!(
            refused(&path),
            "ROM size 0 is outside 1 to 536870912 bytes (large.nds)"
        );
        let directory = refused(scratch.path());
        assert!(directory.starts_with("not a regular file"), "{directory}");
        let missing = refused(&scratch.path().join("missing.nds"));
        assert!(missing.ends_with("(missing.nds)"), "{missing}");
        Ok(())
    }

    #[test]
    fn a_file_cut_while_it_is_read_is_refused() -> Result<(), Box<dyn core::error::Error>> {
        let scratch = Scratch::new("rom-cut")?;
        let path = scratch.path().join("rom.nds");
        fs::write(&path, [7; 9])?;
        let file = File::options().write(true).open(&path)?;
        let read = read_rom(&path, |_, _| file.set_len(0).is_ok());
        let cut = read.err().map(|err| match err {
            ReadError::Io(err) => err.kind(),
            err => unreachable!("{err}"),
        });
        assert_eq!(cut, Some(io::ErrorKind::UnexpectedEof));
        Ok(())
    }

    #[test]
    fn the_last_chosen_file_wins() -> Result<(), Box<dyn core::error::Error>> {
        let scratch = Scratch::new("rom-latest")?;
        let first = scratch.path().join("first.nds");
        let last = scratch.path().join("last.nds");
        fs::write(&first, vec![1; SLICE_BYTES * 2])?;
        fs::write(&last, [2; 3])?;
        let reader = RomReader::default();
        let (events, inbox) = mpsc::channel();
        let (resume, paused) = mpsc::channel::<()>();
        let slow = events.clone();
        reader.read(first, move |ticket, event| {
            drop(slow.send((ticket, event)));
            let _ = paused.recv();
        })?;
        let (stale, _) = inbox.recv_timeout(Duration::from_secs(10))?;
        assert!(reader.is_latest(stale));
        reader.read(last, move |ticket, event| {
            drop(events.send((ticket, event)));
        })?;
        drop(resume);
        let received: Vec<(Ticket, RomEvent)> = inbox.iter().collect();
        assert!(received.iter().all(|(ticket, _)| *ticket != stale));
        assert!(!reader.is_latest(stale));
        let [
            ..,
            (ticket, RomEvent::Read(rom)),
            (_, RomEvent::Digest(digest)),
        ] = received.as_slice()
        else {
            return Err("the last file must be read, then its digest".into());
        };
        assert!(reader.is_latest(*ticket));
        assert_eq!(*rom.bytes, [2; 3]);
        assert_eq!(*digest, sha256(&[2; 3]));
        Ok(())
    }

    #[test]
    fn a_digest_is_computed_only_for_the_last_file_or_the_mounted_one()
    -> Result<(), Box<dyn core::error::Error>> {
        let scratch = Scratch::new("rom-superseded")?;
        let (first, last) = (scratch.path().join("first"), scratch.path().join("last"));
        fs::write(&first, vec![1; SLICE_BYTES + 1])?;
        fs::write(&last, [2; 3])?;
        for is_mounted in [false, true] {
            let reader = RomReader::default();
            let (events, inbox) = mpsc::channel();
            let (resume, paused) = mpsc::channel::<()>();
            reader.read(first.clone(), move |ticket, event| {
                let is_read = matches!(event, RomEvent::Read(_));
                drop(events.send((ticket, event)));
                if is_read {
                    let _ = paused.recv();
                }
            })?;
            let ticket = loop {
                if let (ticket, RomEvent::Read(_)) = inbox.recv_timeout(Duration::from_secs(10))? {
                    break ticket;
                }
            };
            if is_mounted {
                reader.mount(ticket);
            }
            reader.read(last.clone(), |_, _| {})?;
            drop(resume);
            let digests = inbox.iter();
            let digests = digests.filter(|(_, event)| matches!(event, RomEvent::Digest(_)));
            assert_eq!(digests.count(), usize::from(is_mounted));
        }
        Ok(())
    }
}
