use alloc::borrow::ToOwned;
use alloc::string::String;
use core::fmt;

use playdqmj1_core::formats::staging::scenery::SCENERY_NAME_LEN;
use playdqmj1_core::proto::Board;
use playdqmj1_core::sim::{MAX_SLOTS, SIDE_SLOTS, item_slot};

use crate::pace::MessageSpeed;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpeningError {
    EmptySide { side: u8 },
    InvalidScenery,
}

impl fmt::Display for OpeningError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySide { side } => write!(f, "side {side} brings no monster"),
            Self::InvalidScenery => write!(
                f,
                "the name of a scenery is 1 to {} visible ASCII signs",
                SCENERY_NAME_LEN - 1
            ),
        }
    }
}

impl core::error::Error for OpeningError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Master {
    Hero,
    Model(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Figure {
    Master(Master),
    Species(u16),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    board: Board,
    masters: [Option<Master>; 2],
    scenery: String,
    pub music: Option<u16>,
    pub message_speed: MessageSpeed,
    pub camera_seed: u32,
}

impl Opening {
    pub fn new(
        board: Board,
        masters: [Option<Master>; 2],
        scenery: &str,
        music: Option<u16>,
        camera_seed: u32,
    ) -> Result<Self, OpeningError> {
        for side in [0, 1] {
            if !species(&board).any(|(slot, _)| usize::from(slot) / SIDE_SLOTS == side.into()) {
                return Err(OpeningError::EmptySide { side });
            }
        }
        let named = (1..SCENERY_NAME_LEN).contains(&scenery.len());
        if !named || !scenery.bytes().all(|sign| sign.is_ascii_graphic()) {
            return Err(OpeningError::InvalidScenery);
        }
        Ok(Self {
            board,
            masters,
            scenery: scenery.to_owned(),
            music,
            message_speed: MessageSpeed::default(),
            camera_seed,
        })
    }

    pub const fn board(&self) -> &Board {
        &self.board
    }

    pub fn scenery(&self) -> &str {
        &self.scenery
    }

    pub(crate) fn is_the_battle_of(&self, board: &Board) -> bool {
        board.viewer() == self.board.viewer() && species(board).eq(species(&self.board))
    }

    pub fn figures(&self) -> [Option<Figure>; MAX_SLOTS] {
        let mut figures = [None; MAX_SLOTS];
        let masters = [0, 1].map(item_slot).into_iter().zip(self.masters);
        let masters = masters.filter_map(|(slot, master)| Some((slot, Figure::Master(master?))));
        for (slot, figure) in species(&self.board).chain(masters) {
            if let Some(place) = figures.get_mut(usize::from(slot)) {
                *place = Some(figure);
            }
        }
        figures
    }
}

fn species(board: &Board) -> impl Iterator<Item = (u8, Figure)> + '_ {
    let allies = board
        .allies()
        .iter()
        .map(|view| (view.slot, view.species_id));
    let foes = board.foes().iter().map(|view| (view.slot, view.species_id));
    allies
        .chain(foes)
        .map(|(slot, species)| (slot, Figure::Species(species)))
}
