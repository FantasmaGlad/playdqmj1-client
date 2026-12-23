use playdqmj1_core::formats::MessageSections;
use playdqmj1_core::formats::staging::{BattleLooks, EffectTable, WhipEffectTable};
use playdqmj1_core::formats::tables::monster::MonsterSpeciesTable;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageTables<'a> {
    pub effects: EffectTable<'a>,
    pub whips: WhipEffectTable<'a>,
    pub looks: BattleLooks<'a>,
    pub species: MonsterSpeciesTable<'a>,
    pub messages: MessageSections<'a>,
}
