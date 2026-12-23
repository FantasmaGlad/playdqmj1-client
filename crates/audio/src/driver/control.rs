use super::Driver;
use super::fade::Fade;
use super::player::{PLAYERS, Setup};
use super::slots::SlotList;
use super::tables::{LINEAR_DB, SILENCE_DB};
use crate::prepared::{PreparedSequence, Summary};

pub const SEQUENCE_PLAYERS: u8 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Handle {
    order: u32,
    player: u8,
    priority: u8,
    volume: u8,
    starting: bool,
    stopping: bool,
    paused: bool,
    fade: Fade,
    sent: i16,
}

impl Handle {
    const fn new(summary: &Summary, order: u32) -> Self {
        Self {
            order,
            player: summary.player,
            priority: summary.player_priority,
            volume: summary.volume,
            starting: true,
            stopping: false,
            paused: false,
            fade: Fade::opening(),
            sent: 0,
        }
    }

    fn attenuation(&self) -> i16 {
        let volume = i32::from(LINEAR_DB[usize::from(self.volume & 0x7F)]);
        (volume + self.fade.decibels()).max(i32::from(i16::MIN)) as i16
    }
}

#[derive(Debug, Clone)]
pub struct Control {
    handles: [Option<Handle>; PLAYERS],
    free: SlotList,
    by_priority: SlotList,
    played: u32,
}

impl Default for Control {
    fn default() -> Self {
        Self::new()
    }
}

impl Control {
    pub fn new() -> Self {
        let mut free = SlotList::new();
        for rank in 0..PLAYERS {
            free.push(rank as u8);
        }
        Self {
            handles: [None; PLAYERS],
            free,
            by_priority: SlotList::new(),
            played: 0,
        }
    }

    pub fn newest(&self, driver: &Driver) -> Option<u8> {
        let handles = self.handles.iter().enumerate();
        let playing = handles.filter_map(|(rank, handle)| {
            let order = handle.as_ref()?.order;
            Some((order, driver.slot(rank)?))
        });
        playing.max().map(|(_, slot)| slot)
    }

    pub fn playing(&self) -> u32 {
        let players = self.handles.iter().flatten();
        players.fold(0, |mask, handle| mask | 1 << (handle.player & 31))
    }

    pub fn priorities(&self) -> [u8; SEQUENCE_PLAYERS as usize] {
        let mut priorities = [0; SEQUENCE_PLAYERS as usize];
        for handle in self.handles.iter().flatten() {
            priorities[usize::from(handle.player & 31)] = handle.priority;
        }
        priorities
    }

    fn rank_of(&self, player: u8) -> Option<usize> {
        self.handles
            .iter()
            .position(|handle| handle.is_some_and(|handle| handle.player == player))
    }

    fn priority_of(&self, rank: usize) -> u8 {
        self.handles[rank].map_or(0, |handle| handle.priority)
    }

    pub fn play(&mut self, driver: &mut Driver, slot: u8, sequence: &PreparedSequence) -> bool {
        let summary = sequence.summary();
        let priority = summary.player_priority;
        if let Some(rank) = self.rank_of(summary.player) {
            if priority < self.priority_of(rank) {
                return false;
            }
            self.halt(driver, rank);
        }
        let Some(rank) = self.take_rank(driver, priority) else {
            return false;
        };
        self.played = self.played.wrapping_add(1);
        self.handles[rank] = Some(Handle::new(&summary, self.played));
        self.enlist(rank);
        let setup = Setup {
            slot,
            voices: summary.voices,
            priority: summary.voice_priority,
        };
        driver.prepare(rank, setup, sequence);
        true
    }

    fn take_rank(&mut self, driver: &mut Driver, priority: u8) -> Option<usize> {
        if self.free.first().is_none() {
            let weakest = self.by_priority.first()?;
            if priority < self.priority_of(weakest) {
                return None;
            }
            self.halt(driver, weakest);
        }
        let rank = self.free.first()?;
        self.free.remove(rank as u8);
        Some(rank)
    }

    fn enlist(&mut self, rank: usize) {
        let priority = self.priority_of(rank);
        let list = self.by_priority.as_slice();
        let at = list
            .iter()
            .position(|&other| priority < self.priority_of(usize::from(other)))
            .unwrap_or(list.len());
        self.by_priority.insert(at, rank as u8);
    }

    fn forget(&mut self, rank: usize) {
        self.handles[rank] = None;
        self.by_priority.remove(rank as u8);
        self.free.push(rank as u8);
    }

    fn halt(&mut self, driver: &mut Driver, rank: usize) {
        if self.handles[rank].is_some_and(|handle| handle.stopping) {
            driver.attenuate(rank, SILENCE_DB as i16);
        }
        driver.stop(rank);
        self.forget(rank);
    }

    pub fn stop(&mut self, driver: &mut Driver, player: u8, frames: u16) {
        let Some(rank) = self.rank_of(player) else {
            return;
        };
        if frames == 0 {
            self.halt(driver, rank);
            return;
        }
        if let Some(handle) = &mut self.handles[rank] {
            handle.fade.turn_to(0, frames);
            handle.priority = 0;
            handle.stopping = true;
        }
        self.by_priority.remove(rank as u8);
        self.enlist(rank);
    }

    pub fn stop_all(&mut self, driver: &mut Driver) {
        for rank in 0..PLAYERS {
            if self.handles[rank].is_some() {
                self.halt(driver, rank);
            }
        }
    }

    pub fn fade(&mut self, player: u8, volume: u8, frames: u16) {
        let handle = self
            .rank_of(player)
            .and_then(|rank| self.handles[rank].as_mut());
        if let Some(handle) = handle.filter(|handle| !handle.stopping) {
            handle.fade.turn_to(volume, frames);
        }
    }

    pub fn pause(&mut self, driver: &mut Driver, player: u8, paused: bool) {
        let Some(rank) = self.rank_of(player) else {
            return;
        };
        if let Some(handle) = self.handles[rank].as_mut().filter(|h| h.paused != paused) {
            handle.paused = paused;
            driver.pause(rank, paused);
        }
    }

    pub fn frame(&mut self, driver: &mut Driver) {
        for &rank in self.by_priority.clone().as_slice() {
            let rank = usize::from(rank);
            if !driver.is_active(rank) {
                self.forget(rank);
                continue;
            }
            let Some(handle) = &mut self.handles[rank] else {
                continue;
            };
            handle.fade.advance();
            let attenuation = handle.attenuation();
            if attenuation != handle.sent {
                handle.sent = attenuation;
                driver.attenuate(rank, attenuation);
            }
            if core::mem::take(&mut handle.starting) {
                driver.start(rank);
            }
            if handle.stopping && handle.fade.is_over() {
                self.halt(driver, rank);
            }
        }
    }
}
