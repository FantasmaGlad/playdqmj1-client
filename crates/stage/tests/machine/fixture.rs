use playdqmj1_core::formats::staging::effect::{EFFECT_TABLE_LEN, WHIP_EFFECT_TABLE_LEN};
use playdqmj1_core::formats::staging::{BattleLooks, EffectTable, WhipEffectTable};
use playdqmj1_core::formats::tables::monster::MonsterSpeciesTable;
use playdqmj1_core::formats::{FormatError, MessageSections};
use playdqmj1_core::proto::{Board, Events, ProtoError};
use playdqmj1_core::sim::{FoeView, LogEvent, MonsterView, SideView};
use playdqmj1_stage::{Master, MessageSpeed, Moment, Opening, Script, Stage, StageTables};

pub type Fault = Box<dyn std::error::Error>;

pub const WRITE: u8 = 0xFC;
pub const PAUSE: u8 = 0xE9;
pub const NEXT_PAGE: u8 = 0xFD;
pub const AWAIT_KEY: u8 = 0xFB;
pub const ASK: u8 = 0xEC;
pub const GLYPH: u8 = 0x24;
pub const SPECIES: u16 = 31;
pub const MUSIC: u16 = 56;

const LOOKS: usize = 37 + SPECIES as usize + 1;

pub struct Files {
    effects: Vec<u8>,
    whips: Vec<u8>,
    looks: Vec<u8>,
    messages: Vec<u8>,
    counts: Vec<u8>,
}

impl Files {
    pub fn new(entrance: &[u8]) -> Self {
        let mut messages = [0xFF; 16].to_vec();
        messages.extend(entrance);
        messages.push(0xFF);
        Self::with_messages(messages, 16)
    }

    pub fn without_entrance() -> Self {
        Self::with_messages([0xFF; 16].to_vec(), 15)
    }

    fn with_messages(messages: Vec<u8>, of_entrance: u16) -> Self {
        Self {
            effects: vec![0; EFFECT_TABLE_LEN],
            whips: vec![0; WHIP_EFFECT_TABLE_LEN],
            looks: vec![0; LOOKS * 26],
            messages,
            counts: [1, of_entrance].map(u16::to_le_bytes).concat(),
        }
    }

    pub fn tables(&self) -> Result<StageTables<'_>, FormatError> {
        Ok(StageTables {
            effects: EffectTable::parse(&self.effects)?,
            whips: WhipEffectTable::parse(&self.whips)?,
            looks: BattleLooks::parse(
                &self.looks,
                b"m001\0\0\0\0\0\0\0\0",
                b"m001_00\0\0\0\0\0\0\0\0\0",
                &[0; 12],
            )?,
            species: MonsterSpeciesTable::parse(b"EKT\0\0\0\0\0")?,
            messages: MessageSections::parse(&self.messages, &self.counts)?,
        })
    }
}

pub fn ally(slot: u8, hp: u16) -> MonsterView {
    MonsterView {
        slot,
        species_id: 5,
        level: 5,
        hp,
        max_hp: 28,
        mp: 9,
        max_mp: 12,
        ..MonsterView::default()
    }
}

pub fn foe(slot: u8, alive: bool) -> FoeView {
    FoeView {
        slot,
        species_id: 7,
        alive,
        ..FoeView::default()
    }
}

pub fn board(allies: &[MonsterView], foes: &[FoeView]) -> Result<Board, ProtoError> {
    Board::new(allies, foes, [SideView::default(); 2])
}

pub fn usual_board(hp: u16) -> Result<Board, ProtoError> {
    let foes = [4, 5, 6].map(|slot| foe(slot, true));
    board(&[ally(0, hp), ally(1, 28)], &foes)
}

pub fn opening(board: &Board, setting: u8) -> Result<Opening, Fault> {
    let masters = [Some(Master::Hero), Some(Master::Model(2))];
    let mut opening = Opening::new(*board, masters, "bf001a", Some(MUSIC), 7)?;
    opening.message_speed = MessageSpeed::new(setting).ok_or("setting")?;
    Ok(opening)
}

pub fn script(log: &[LogEvent], after: &Board) -> Result<Script, Fault> {
    let events = Events::new(log, after.viewer())?;
    Ok(Script::new(&events, *after)?)
}

pub fn stage_awaiting_orders(
    board: &Board,
    setting: u8,
    tables: &StageTables<'_>,
) -> Result<Stage, Fault> {
    let mut stage = Stage::open(opening(board, setting)?, tables);
    stage.skip(tables);
    Ok(stage)
}

pub fn steps(stage: &mut Stage, tables: &StageTables<'_>, count: usize) -> Vec<Moment> {
    (0..count).map(|_| *stage.step(tables, false)).collect()
}
