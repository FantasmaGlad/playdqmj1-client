use alloc::vec::Vec;
use core::fmt;

use playdqmj1_core::proto::{Board, Events, ShownEvent};
use playdqmj1_core::sim::{MAX_LOG_EVENTS, Outline, SIDE_SLOTS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptError {
    TooManyEvents,
    HiddenEvent { rank: usize },
    OtherViewer { rank: usize },
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyEvents => write!(f, "a turn holds more than {MAX_LOG_EVENTS} events"),
            Self::HiddenEvent { rank } => {
                write!(
                    f,
                    "event {rank} tells what the viewer of the board must not see"
                )
            }
            Self::OtherViewer { rank } => {
                write!(
                    f,
                    "event {rank} hides from the viewer of the board what is its own"
                )
            }
        }
    }
}

impl core::error::Error for ScriptError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    events: Vec<ShownEvent>,
    after: Board,
}

impl Script {
    pub fn new(events: &Events<'_>, after: Board) -> Result<Self, ScriptError> {
        let viewer = after.viewer();
        let mut held = Vec::new();
        for (rank, event) in events.iter().enumerate() {
            if rank == MAX_LOG_EVENTS {
                return Err(ScriptError::TooManyEvents);
            }
            check_viewer(event, viewer, rank)?;
            held.push(event);
        }
        Ok(Self {
            events: held,
            after,
        })
    }

    pub fn events(&self) -> &[ShownEvent] {
        &self.events
    }

    pub const fn after(&self) -> &Board {
        &self.after
    }
}

fn check_viewer(event: ShownEvent, viewer: u8, rank: usize) -> Result<(), ScriptError> {
    match event {
        ShownEvent::Told(told) if ShownEvent::of(told, viewer) != Some(event) => {
            Err(ScriptError::HiddenEvent { rank })
        }
        ShownEvent::Outlined(outline) if owner(outline) / SIDE_SLOTS == usize::from(viewer) => {
            Err(ScriptError::OtherViewer { rank })
        }
        ShownEvent::Told(_) | ShownEvent::Outlined(_) => Ok(()),
    }
}

fn owner(outline: Outline) -> usize {
    match outline {
        Outline::Healed { target: slot, .. }
        | Outline::MpRestored { target: slot, .. }
        | Outline::ItemUsed { actor: slot, .. } => slot.into(),
    }
}
