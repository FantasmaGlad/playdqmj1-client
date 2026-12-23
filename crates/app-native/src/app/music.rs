use std::{io, thread};

use playdqmj1_engine::{SequenceJob, SequenceResult};

use super::{AppEvent, NativeApp};

type Work = Box<dyn FnOnce() + Send>;

fn on_a_thread(work: Work) -> io::Result<()> {
    let thread = thread::Builder::new().name(String::from("music"));
    thread.spawn(work).map(drop)
}

fn prepare(
    job: SequenceJob,
    send: impl FnOnce(SequenceResult) + Clone + Send + 'static,
    start: impl FnOnce(Work) -> io::Result<()>,
) {
    let ticket = job.ticket();
    let deliver = send.clone();
    if let Err(err) = start(Box::new(move || deliver(job.run()))) {
        send(ticket.refused(format!("thread not started: {err}")));
    }
}

impl NativeApp {
    pub(super) fn prepare_music(&mut self) {
        let Some(job) = self.frontend.session.progress_sequence() else {
            return;
        };
        let events = self.events.clone();
        let send = move |result| drop(events.send_event(AppEvent::Music(result)));
        prepare(job, send, on_a_thread);
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::Duration;
    use std::{env, fs, thread};

    use playdqmj1_audio::AudioCommand;
    use playdqmj1_engine::Session;

    use super::*;

    fn chosen() -> Result<(Session, SequenceJob), Box<dyn core::error::Error>> {
        let rom = PathBuf::from(env::var_os("PLAYDQMJ1_ROM_EUR").ok_or("PLAYDQMJ1_ROM_EUR")?);
        let mut session = Session::new(0);
        session.load_rom(Box::new(fs::read(rom)?))?;
        session.drain_audio_commands();
        assert!(session.select_sequence(1));
        let job = (0..100).find_map(|_| session.progress_sequence());
        Ok((session, job.ok_or("no job")?))
    }

    #[test]
    #[ignore = "requires PLAYDQMJ1_ROM_EUR"]
    fn a_music_without_a_thread_is_refused_with_its_cause()
    -> Result<(), Box<dyn core::error::Error>> {
        let (mut session, job) = chosen()?;
        let (sender, inbox) = mpsc::channel();
        let none = |_| Err(io::Error::other("no thread left"));
        prepare(job, move |result| drop(sender.send(result)), none);
        session.finish_sequence(inbox.try_recv()?);
        let line = session.log.lines().next_back().unwrap_or_default();
        assert!(
            line.contains("thread not started: no thread left"),
            "{line}"
        );
        Ok(())
    }

    #[test]
    #[ignore = "requires PLAYDQMJ1_ROM_EUR"]
    fn a_music_is_prepared_on_another_thread_and_played_once_ready()
    -> Result<(), Box<dyn core::error::Error>> {
        let (mut session, job) = chosen()?;
        let (sender, inbox) = mpsc::channel();
        let send = move |result| drop(sender.send((thread::current().id(), result)));
        prepare(job, send, on_a_thread);
        assert!(session.next_audio_command().is_none());
        let (thread, result) = inbox.recv_timeout(Duration::from_secs(60))?;
        assert_ne!(thread, thread::current().id());
        session.finish_sequence(result);
        let commands = [session.next_audio_command(), session.next_audio_command()];
        assert!(
            matches!(
                commands,
                [Some(AudioCommand::StopAll), Some(AudioCommand::Play(_))]
            ),
            "{commands:?}"
        );
        Ok(())
    }
}
