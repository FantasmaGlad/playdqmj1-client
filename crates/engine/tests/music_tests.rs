use std::borrow::Cow;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use playdqmj1_audio::AudioCommand;
use playdqmj1_engine::{RomSource, SequenceJob, Session};

const LARGEST_STEP: usize = 1 << 20;

#[derive(Debug, Clone, Default)]
struct Reads {
    bytes: Rc<Cell<usize>>,
    refused: Rc<Cell<bool>>,
}

#[derive(Debug)]
struct Watched(Vec<u8>, Reads);

impl RomSource for Watched {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn read(&self, range: Range<usize>) -> Option<Cow<'_, [u8]>> {
        let bytes = self.0.get(range).filter(|_| !self.1.refused.get())?;
        self.1.bytes.set(self.1.bytes.get() + bytes.len());
        Some(Cow::Borrowed(bytes))
    }
}

fn session() -> Result<(Session, Reads), String> {
    let path = std::env::var("PLAYDQMJ1_ROM_EUR").map_err(|err| err.to_string())?;
    let rom = std::fs::read(path).map_err(|err| err.to_string())?;
    let reads = Reads::default();
    let mut session = Session::new(0);
    session
        .load_rom(Box::new(Watched(rom, reads.clone())))
        .map_err(|err| err.to_string())?;
    session.log.clear();
    Ok((session, reads))
}

fn job(session: &mut Session, reads: &Reads) -> Result<(SequenceJob, usize), String> {
    for steps in 1..=8 {
        let before = reads.bytes.get();
        let job = session.progress_sequence();
        let read = reads.bytes.get() - before;
        assert!(read < LARGEST_STEP, "step {steps} reads {read} bytes");
        if let Some(job) = job {
            return Ok((job, steps));
        }
    }
    Err(String::from("no job after eight steps"))
}

fn played(session: &mut Session) -> Vec<Option<u16>> {
    let commands = core::iter::from_fn(|| session.next_audio_command());
    commands
        .filter_map(|command| match command {
            AudioCommand::StopAll => Some(None),
            AudioCommand::Play(sequence) => Some(Some(sequence.sequence_id())),
            _ => None,
        })
        .collect()
}

#[test]
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn a_music_is_copied_by_bounded_steps_and_prepared_apart_from_the_session() -> Result<(), String> {
    let (mut session, reads) = session()?;
    played(&mut session);
    for index in 0..session.sequences().len() {
        assert!(session.select_sequence(index));
        let (job, steps) = job(&mut session, &reads)?;
        assert_eq!(steps, 1);
        let before = reads.bytes.get();
        let result = std::thread::spawn(move || job.run())
            .join()
            .map_err(|_| "the preparation failed")?;
        assert_eq!(reads.bytes.get(), before);
        assert_eq!(played(&mut session), []);
        session.finish_sequence(result);
        let id = u16::try_from(session.sequences()[index].0).map_err(|err| err.to_string())?;
        assert_eq!(played(&mut session), [None, Some(id)]);
        assert!(session.progress_sequence().is_none());
    }
    assert_eq!(session.log.lines().next(), None);
    Ok(())
}

#[test]
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn a_music_prepared_too_late_is_never_played() -> Result<(), String> {
    let (mut session, reads) = session()?;
    played(&mut session);
    let (late, _) = job(&mut session, &reads)?;
    assert!(session.select_sequence(1));
    session.finish_sequence(late.run());
    assert_eq!(played(&mut session), []);
    let (last, _) = job(&mut session, &reads)?;
    session.finish_sequence(last.run());
    assert_eq!(played(&mut session).len(), 2);
    assert_eq!(session.sequence_index(), Some(1));
    Ok(())
}

#[test]
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn a_refused_music_leaves_the_one_that_plays_and_says_so() -> Result<(), String> {
    let (mut session, reads) = session()?;
    session.drain_audio_commands();
    assert_eq!(session.sequence_index(), Some(0));
    reads.refused.set(true);
    assert!(session.select_sequence(1));
    assert_eq!(session.drain_audio_commands().len(), 0);
    assert_eq!(session.sequence_index(), Some(0));
    let id = session.sequences()[1].0;
    let line = session.log.lines().next_back().unwrap_or_default();
    assert!(
        line.starts_with(&format!("sequence {id} rejected: ")),
        "{line}"
    );
    reads.refused.set(false);
    assert!(session.select_sequence(2));
    let (refused, _) = job(&mut session, &reads)?;
    session.finish_sequence(refused.ticket().refused("no thread"));
    assert_eq!(session.sequence_index(), Some(0));
    assert_eq!(played(&mut session), []);
    Ok(())
}
