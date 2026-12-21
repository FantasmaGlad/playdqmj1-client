use crate::player::AudioCommand;

#[derive(Debug, Default)]
pub struct CommandMemory {
    quality: Option<AudioCommand>,
    volume: Option<AudioCommand>,
    archive: Option<AudioCommand>,
    sequence: Option<AudioCommand>,
}

impl CommandMemory {
    pub fn remember(&mut self, command: &AudioCommand) {
        let slot = match command {
            AudioCommand::SetQuality(_) => &mut self.quality,
            AudioCommand::SetMasterVolume(_) => &mut self.volume,
            AudioCommand::LoadSdat(_) => {
                self.sequence = None;
                &mut self.archive
            }
            AudioCommand::Play(_) => &mut self.sequence,
        };
        *slot = Some(command.clone());
    }

    pub fn replay(&self) -> impl Iterator<Item = AudioCommand> {
        [&self.quality, &self.volume, &self.archive, &self.sequence]
            .into_iter()
            .flatten()
            .cloned()
    }
}
