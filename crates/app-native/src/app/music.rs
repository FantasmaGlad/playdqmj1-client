use std::thread;

use playdqmj1_engine::{SequenceJob, SequenceResult};

use super::{AppEvent, NativeApp};

fn prepare(job: SequenceJob, send: impl FnOnce(SequenceResult) + Clone + Send + 'static) {
    let ticket = job.ticket();
    let deliver = send.clone();
    let started = thread::Builder::new()
        .name(String::from("music"))
        .spawn(move || deliver(job.run()));
    if let Err(err) = started {
        send(ticket.refused(format!("thread not started: {err}")));
    }
}

impl NativeApp {
    pub(super) fn prepare_music(&mut self) {
        let Some(job) = self.frontend.session.progress_sequence() else {
            return;
        };
        let events = self.events.clone();
        prepare(job, move |result| {
            drop(events.send_event(AppEvent::Music(result)));
        });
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

    #[test]
    #[ignore = "requires PLAYDQMJ1_ROM_EUR"]
    fn a_music_is_prepared_on_another_thread_and_played_once_ready()
    -> Result<(), Box<dyn core::error::Error>> {
        let rom = PathBuf::from(env::var_os("PLAYDQMJ1_ROM_EUR").ok_or("PLAYDQMJ1_ROM_EUR")?);
        let mut session = Session::new(0);
        session.load_rom(Box::new(fs::read(rom)?))?;
        session.drain_audio_commands();
        assert!(session.select_sequence(1));
        let job = (0..100).find_map(|_| session.progress_sequence());
        let (sender, inbox) = mpsc::channel();
        prepare(job.ok_or("no job")?, move |result| {
            drop(sender.send((thread::current().id(), result)));
        });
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
