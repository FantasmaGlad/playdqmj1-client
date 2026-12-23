use playdqmj1_core::formats::MessageSections;
use playdqmj1_core::formats::staging::{BattleLooks, EffectTable, WhipEffectTable};
use playdqmj1_core::formats::tables::ai::AiTables;
use playdqmj1_core::formats::tables::growth::{DamageItemTable, DamageTable};
use playdqmj1_core::formats::tables::item::ItemTable;
use playdqmj1_core::formats::tables::monster::MonsterSpeciesTable;
use playdqmj1_core::formats::tables::skill::TokugiTable;
use playdqmj1_core::nds::Rom;
use playdqmj1_core::proto::{Board, Events};
use playdqmj1_core::sim::{
    ActionKind, BattleLog, BattleMode, BattleOrder, BattlePrng, BattleRules, BattleState,
    FighterSpec, Inventory, ItemStack, PrngState, SkillList, TeamSpec, Traits, item_slot,
    resolve_turn, validate_order,
};
use playdqmj1_stage::{Phase, Script, Stage, StageTables};

use crate::draws::Draws;
use crate::fixture::{Fault, opening};

const SLOTS: [u8; 6] = [0, 1, 2, 4, 5, 6];
const BATTLES: u32 = 200;
const TURNS: usize = 40;

fn table<'a>(rom: &Rom<'a>, name: &str) -> Result<&'a [u8], Fault> {
    Ok(rom.nitrofs().file_by_path(name).ok_or(name)??)
}

fn rules<'a>(rom: &Rom<'a>) -> Result<BattleRules<'a>, Fault> {
    let minds = AiTables::parse(
        table(rom, "AI_ActionTBL.bin")?,
        table(rom, "AI_CorrectTbl.bin")?,
        table(rom, "AI_IntelTBL.bin")?,
        table(rom, "AI_PatternTbl.bin")?,
        table(rom, "AI_TargetSelectAllyTbl.bin")?,
        table(rom, "AI_TargetSelectEnemyTbl.bin")?,
        table(rom, "AI_TargetSelectItemTbl.bin")?,
    )?;
    let rules = BattleRules::new(
        DamageTable::parse(table(rom, "DamageTbl.bin")?)?,
        TokugiTable::parse(table(rom, "TokugiDataTbl.bin")?)?,
        &minds,
    )?;
    Ok(rules.with_items(
        DamageItemTable::parse(table(rom, "DamageItemTbl.bin")?)?,
        ItemTable::parse(table(rom, "ItemTbl.bin")?)?,
    ))
}

fn stage_tables<'a>(rom: &Rom<'a>) -> Result<StageTables<'a>, Fault> {
    let texts = rom.profile().texts.ok_or("text tables")?;
    let counts = rom.arm9_table(texts.battle_sections)?;
    Ok(StageTables {
        effects: EffectTable::parse(table(rom, "BtlEfcTbl.bin")?)?,
        whips: WhipEffectTable::parse(table(rom, "BtlEfcTblWhip.bin")?)?,
        looks: BattleLooks::parse(
            table(rom, "BtlChrTbl.bin")?,
            table(rom, "ModelTbl.bin")?,
            table(rom, "MotionTbl.bin")?,
            table(rom, "BtlChrTimeTbl.bin")?,
        )?,
        species: MonsterSpeciesTable::parse(table(rom, "EnmyKindTbl.bin")?)?,
        messages: MessageSections::parse(table(rom, "message1.binE")?, counts)?,
    })
}

fn battle(draws: &mut Draws) -> Result<BattleState, Fault> {
    let mut fighters = Vec::new();
    for species_id in [144, 5, 240, 104, 98, 23] {
        let mut skills: Vec<_> = (0..20).map(|_| draws.below(231) as u8 + 1).collect();
        skills.sort_unstable();
        skills.dedup();
        fighters.push(FighterSpec {
            species_id,
            max_hp: 120,
            max_mp: 60,
            attack: 90,
            defense: 60,
            agility: 40 + draws.below(80) as u16,
            wisdom: 60,
            traits: Traits::from_bits(Traits::bit(draws.below(27) as u8)).ok_or("trait")?,
            skills: SkillList::new(&skills)?,
            ..FighterSpec::default()
        });
    }
    let stock = [1, 6, 8, 9].map(|item_id| ItemStack { item_id, count: 9 });
    let items = Inventory::new(&stock)?;
    let (first, second) = fighters.split_at(3);
    let teams = [first, second].map(|fighters| TeamSpec { fighters, items });
    let seed = PrngState::new(draws.below(1 << 16), draws.below(1 << 16));
    let prng = BattlePrng::new(seed, PrngState::default());
    Ok(BattleState::start(BattleMode::Arena, prng, teams)?)
}

fn orders(state: &BattleState, rules: &BattleRules<'_>, draws: &mut Draws) -> Vec<BattleOrder> {
    let mut orders = Vec::new();
    for actor in SLOTS.into_iter().chain([0, 1].map(item_slot)) {
        let picked = (0..40).find_map(|_| {
            let kind = match (actor % 4, draws.below(5)) {
                (3, _) => ActionKind::Item([1, 6, 8, 9][draws.below(4) as usize]),
                (_, 0) => ActionKind::Attack,
                _ => ActionKind::from_skill(draws.below(231) as u8 + 1),
            };
            let target = SLOTS[draws.below(6) as usize];
            let order = BattleOrder {
                actor,
                target,
                kind,
            };
            validate_order(state, &order, rules).ok().map(|()| order)
        });
        let strike = |target| BattleOrder {
            actor,
            target,
            kind: ActionKind::Attack,
        };
        let mut strikes = SLOTS.into_iter().map(strike);
        let picked =
            picked.or_else(|| strikes.find(|order| validate_order(state, order, rules).is_ok()));
        orders.extend(picked);
    }
    orders
}

fn board_of(state: &BattleState, viewer: u8) -> Result<Board, Fault> {
    let (own, others): (Vec<u8>, Vec<u8>) = SLOTS.iter().partition(|&&slot| slot / 4 == viewer);
    let allies: Vec<_> = own
        .iter()
        .filter_map(|&slot| state.monster_view(slot))
        .collect();
    let foes: Vec<_> = others
        .iter()
        .filter_map(|&slot| state.foe_view(slot))
        .collect();
    let side = |side| state.side_view(side).ok_or("side");
    Ok(Board::new(&allies, &foes, [side(0)?, side(1)?])?)
}

#[test]
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn the_events_of_whole_battles_add_up_to_their_boards() -> Result<(), Fault> {
    let path = std::env::var_os("PLAYDQMJ1_ROM_EUR").ok_or("PLAYDQMJ1_ROM_EUR")?;
    let bytes = std::fs::read(path)?;
    let rom = Rom::parse(&bytes)?;
    let (rules, tables) = (rules(&rom)?, stage_tables(&rom)?);
    let (mut events, mut over) = (0, 0);
    for seed in 0..BATTLES {
        let mut draws = Draws(seed);
        let mut fight = battle(&mut draws)?;
        let viewers = [0, 1, 2];
        let mut stages = Vec::new();
        for viewer in viewers {
            let mut stage = Stage::open(opening(&board_of(&fight, viewer)?, 1)?, &tables);
            assert_eq!(stage.moment().gaps.iter().count(), 0);
            assert_eq!(stage.skip(&tables).step, 26);
            stages.push(stage);
        }
        for turn in 0..TURNS {
            let orders = orders(&fight, &rules, &mut draws);
            let mut log = BattleLog::new();
            resolve_turn(&mut fight, &orders, &rules, &mut log)?;
            events += log.as_slice().len();
            for (viewer, stage) in viewers.into_iter().zip(&mut stages) {
                let shown = Events::new(log.as_slice(), viewer)?;
                let mut started = false;
                stage.play(Script::new(&shown, board_of(&fight, viewer)?)?)?;
                while matches!(stage.moment().phase, Phase::Action | Phase::Closing) || !started {
                    let moment = if turn % 2 == 0 {
                        stage.step(&tables, false)
                    } else {
                        stage.skip(&tables)
                    };
                    started = true;
                    let gaps: Vec<_> = moment.gaps.iter().collect();
                    assert!(
                        gaps.is_empty(),
                        "{seed}, {viewer}: {gaps:?} in {:?}",
                        log.as_slice()
                    );
                }
                for slot in SLOTS {
                    let stands = fight.foe_view(slot).ok_or("slot")?.alive;
                    let actor = stage.moment().actors[usize::from(slot)].ok_or("actor")?;
                    assert_eq!(actor.opacity > 0, stands, "{seed}, {viewer}: {slot}");
                }
            }
            if fight.winner().is_some() {
                over += 1;
                assert!(
                    stages
                        .iter()
                        .all(|stage| stage.moment().phase == Phase::Over)
                );
                break;
            }
        }
    }
    assert!(events > 5_000 && over > 20, "{events} events, {over} ends");
    Ok(())
}
