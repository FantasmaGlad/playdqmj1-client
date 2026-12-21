use crate::player::AudioCommand;

#[derive(Debug, Default)]
pub struct CommandMemory {
    quality: Option<AudioCommand>,
    volume: Option<AudioCommand>,
    sequence: Option<AudioCommand>,
}

impl CommandMemory {
    pub fn remember(&mut self, command: &AudioCommand) {
        let slot = match command {
            AudioCommand::SetQuality(_) => &mut self.quality,
            AudioCommand::SetMasterVolume(_) => &mut self.volume,
            AudioCommand::LoadSdat(_) => return,
            AudioCommand::Play(_) => &mut self.sequence,
        };
        *slot = Some(command.clone());
    }

    pub fn replay(&self) -> impl Iterator<Item = AudioCommand> {
        [&self.quality, &self.volume, &self.sequence]
            .into_iter()
            .flatten()
            .cloned()
    }
}
