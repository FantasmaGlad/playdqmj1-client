use core::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    UnknownFighter { slot: u8 },
    MissingModel { slot: u8 },
    MaybeLeft { slot: u8 },
    UnstagedEffect { effect: u8 },
    MissingMessage { section: u8, index: u16 },
    BrokenMessage { section: u8, index: u16 },
    SilentEntrance,
    MissingPosture { slot: u8, posture: u8 },
    MissingEffectFile { file: u16 },
    VitalsDrift { slot: u8 },
    Crowded,
}

impl fmt::Display for Gap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownFighter { slot } => write!(f, "no fighter stands in slot {slot}"),
            Self::MissingModel { slot } => {
                write!(f, "the figure of slot {slot} has no model")
            }
            Self::MaybeLeft { slot } => {
                write!(
                    f,
                    "the board does not say whether the monster of slot {slot} has left"
                )
            }
            Self::UnstagedEffect { effect } => write!(f, "effect {effect} has no staging"),
            Self::MissingMessage { section, index } => {
                write!(
                    f,
                    "section {section} of the messages holds no entry {index}"
                )
            }
            Self::BrokenMessage { section, index } => {
                write!(
                    f,
                    "entry {index} of section {section} is cut short or pauses too often"
                )
            }
            Self::SilentEntrance => f.write_str("no line is known for a battle without a master"),
            Self::MissingPosture { slot, posture } => {
                write!(f, "the fighter of slot {slot} has no posture {posture}")
            }
            Self::MissingEffectFile { file } => write!(f, "effect file {file} has no length"),
            Self::VitalsDrift { slot } => {
                write!(f, "the events of slot {slot} do not add up to its board")
            }
            Self::Crowded => f.write_str("a step holds more items than a moment carries"),
        }
    }
}
