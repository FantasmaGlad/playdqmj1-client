use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use playdqmj1_audio::{
    AudioCommand, AudioPlayer, ExtractError, PreparedSequence, SequenceExtraction,
};
use playdqmj1_core::formats::audio::SdatIndex;

use crate::archive::{Patch, Place, Wave, pack, sbnk, sdat, sdat_with_bank, sseq, swar};
use crate::{
    ADPCM, BASE_KEY, NOISE_KIND, PCM8, PCM16, PSG_KIND, QUALITIES, SAMPLE_RATE, WAVE_KIND, extract,
    held_note, patch, render,
};

fn wave(encoding: u8, loop_start: u16, data: Vec<u8>) -> Wave {
    Wave {
        encoding,
        loops: true,
        timer: 700,
        loop_start,
        data,
    }
}

fn pcm16(samples: &[i16]) -> Wave {
    let data = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    wave(PCM16, 1, data)
}

fn playing(index: u16) -> Patch {
    Patch {
        wave: index,
        ..patch(WAVE_KIND)
    }
}

fn small() -> Result<PreparedSequence, ExtractError> {
    let waves = [pcm16(&[1_000, -1_000, 500, 0]), wave(ADPCM, 1, vec![0; 12])];
    let patches = [playing(0), playing(1), patch(PSG_KIND), patch(NOISE_KIND)];
    let bytecode = [&[0x81, 1, 40, 90, 3][..], &held_note(BASE_KEY)].concat();
    extract(&sdat(&bytecode, &patches, &waves), 0)
}

#[test]
fn only_the_waves_the_bank_names_are_extracted() -> Result<(), ExtractError> {
    let waves = [
        pcm16(&[7; 4_000]),
        pcm16(&[i16::MIN, 0, i16::MAX, 5]),
        pcm16(&[9; 4_000]),
    ];
    let archive = sdat(&held_note(BASE_KEY), &[playing(1), playing(1)], &waves);
    let sequence = extract(&archive, 0)?;
    let (programs, regions, wave, samples) = (2 * 4, 2 * 12, 20, (64 + 4 + 64) * 2);
    let notes = held_note(BASE_KEY).len();
    assert_eq!(
        sequence.byte_len(),
        32 + programs + regions + wave + notes + samples
    );
    assert_eq!(sequence.bytecode(), held_note(BASE_KEY));
    let used = sequence.resolve(1, BASE_KEY).map(|patch| patch.wave);
    assert_eq!(used, Some(0));
    let Some(wave) = used.and_then(|index| sequence.wave(index)) else {
        unreachable!("the bank names one wave");
    };
    assert_eq!((wave.timer, wave.format.source_bits()), (700, 16));
    assert_eq!((wave.loops, wave.loop_start(), wave.len()), (true, 2, 4));
    let start = wave.start as usize;
    let around = &sequence.samples()[start - 1..start + 6];
    let levels: Vec<i16> = around.iter().map(|s| i16::from_le_bytes(*s)).collect();
    assert_eq!(levels, [0, i16::MIN, 0, i16::MAX, 5, i16::MAX, 5]);
    assert_eq!(sequence.wave(1), None);
    Ok(())
}

#[test]
fn split_and_drum_instruments_resolve_like_their_bank() -> Result<(), ExtractError> {
    let voices = [playing(0), playing(1), patch(PSG_KIND)];
    let entries: Vec<u8> = voices.into_iter().flat_map(Patch::entry).collect();
    let split = [&[40, 60, 127, 0, 0, 0, 0, 0][..], &entries].concat();
    let drums = [&[126, 128][..], &entries].concat();
    let archive = sdat_with_bank(
        &held_note(BASE_KEY),
        &[(17, split), (16, drums)],
        &[pcm16(&[1; 4]), pcm16(&[2; 4])],
    );
    let sequence = extract(&archive, 0)?;
    let voice = |program, key| sequence.resolve(program, key).map(|p| (p.kind, p.wave));
    for (key, expected) in [
        (0, (WAVE_KIND, 0)),
        (40, (WAVE_KIND, 0)),
        (41, (WAVE_KIND, 1)),
        (60, (WAVE_KIND, 1)),
        (61, (PSG_KIND, 0)),
        (127, (PSG_KIND, 0)),
    ] {
        assert_eq!(voice(0, key), Some(expected), "{key}");
    }
    assert_eq!(voice(1, 125), None);
    assert_eq!(voice(1, 126), Some((WAVE_KIND, 0)));
    assert_eq!(voice(1, 127), Some((WAVE_KIND, 1)));
    Ok(())
}

#[test]
fn unusable_waves_and_unknown_sequences_are_reported() -> Result<(), ExtractError> {
    let looped_past_its_end = wave(PCM16, 40, vec![0; 8]);
    let waves = [looped_past_its_end, wave(9, 0, vec![0; 8]), pcm16(&[1; 4])];
    let patches = [playing(0), playing(1), playing(2), playing(3)];
    let archive = sdat(&held_note(BASE_KEY), &patches, &waves);
    let sequence = extract(&archive, 0)?;
    assert_eq!(sequence.rejected_waves(), 2);
    assert_eq!(sequence.rejected_instruments(), 0);
    let index = |program| sequence.resolve(program, 0).map(|patch| patch.wave);
    assert_eq!(index(2), Some(0));
    for program in [0, 1, 3] {
        assert!(index(program).is_some_and(|i| sequence.wave(i).is_none()));
    }
    assert_eq!(index(4), None);
    assert_eq!(extract(&archive, 1), Err(ExtractError::UnknownSequence(1)));
    Ok(())
}

fn on_two_archives(first: Vec<u8>, second: Vec<u8>) -> Vec<u8> {
    let record = |archive: u8, wave| {
        let mut record = playing(wave).record();
        record[2] = archive;
        (WAVE_KIND, record)
    };
    let records = [record(0, 0), record(0, 1), record(1, 0)];
    let files = [sseq(&held_note(BASE_KEY)), sbnk(&records), first, second];
    let place = Place {
        archives: 2,
        ..Place::default()
    };
    pack(&files, place)
}

#[test]
fn a_wave_keeps_its_place_after_the_archives_before_its_own() -> Result<(), ExtractError> {
    const FIRST_SAMPLE: usize = 60 + 4 + 12;
    let first = swar(&[pcm16(&[1; 4]), pcm16(&[2; 6])]);
    let start = first.len().next_multiple_of(32);
    assert_ne!(start, first.len());
    let archive = on_two_archives(first, swar(&[pcm16(&[3; 4])]));
    let sequence = extract(&archive, 0)?;
    let address = |program| {
        let patch = sequence.resolve(program, BASE_KEY)?;
        sequence.wave(patch.wave).map(|wave| wave.address as usize)
    };
    assert_eq!(address(0), Some(FIRST_SAMPLE + 4));
    assert_eq!(address(2), Some(start + FIRST_SAMPLE));
    assert_eq!(sequence.rejected_waves(), 0);
    Ok(())
}

#[test]
fn an_archive_that_cannot_be_read_is_counted_once_and_the_next_one_plays()
-> Result<(), ExtractError> {
    let archive = on_two_archives(vec![7; 96], swar(&[pcm16(&[3; 4])]));
    let sequence = extract(&archive, 0)?;
    assert_eq!(sequence.rejected_waves(), 1);
    let wave = |program| {
        let patch = sequence.resolve(program, BASE_KEY)?;
        sequence.wave(patch.wave)
    };
    assert_eq!([0, 1, 2].map(|p| wave(p).is_some()), [false, false, true]);
    Ok(())
}

#[test]
fn a_sequence_without_its_bank_is_reported() -> Result<(), ExtractError> {
    let reported = |has_bank| {
        let place = Place {
            has_bank,
            ..Place::default()
        };
        extract(&placed(place), 0).map(|sequence| sequence.rejected_instruments())
    };
    assert_eq!((reported(true)?, reported(false)?), (0, 1));
    Ok(())
}

#[test]
fn a_wave_that_loops_from_its_end_is_reported() -> Result<(), ExtractError> {
    for encoding in [PCM8, PCM16, ADPCM] {
        for (length, rejected) in [(0, 1), (4, 0)] {
            let waves = [wave(encoding, 4, vec![0; 16 + length])];
            let sequence = extract(&sdat(&held_note(BASE_KEY), &[playing(0)], &waves), 0)?;
            assert_eq!(sequence.rejected_waves(), rejected, "{encoding} {length}");
        }
    }
    Ok(())
}

#[test]
fn a_payload_whose_wave_loops_from_its_end_is_refused() -> Result<(), ExtractError> {
    const LENGTH_AT: usize = 32 + 4 + 12 + 8;
    let waves = [pcm16(&[1, 2, 3, 4])];
    let sequence = extract(&sdat(&held_note(BASE_KEY), &[playing(0)], &waves), 0)?;
    let bytes = sequence.into_bytes();
    for (length, loop_start, accepted) in [(1, 1, true), (2, 0, true), (0, 2, false)] {
        let mut looped = bytes.clone();
        looped[LENGTH_AT] = length;
        looped[LENGTH_AT + 4] = loop_start;
        let sequence = PreparedSequence::from_bytes(looped);
        assert_eq!(sequence.is_some(), accepted, "{loop_start}");
    }
    Ok(())
}

fn placed(place: Place) -> Vec<u8> {
    let files = [sseq(&held_note(BASE_KEY)), sbnk(&[]), swar(&[])];
    pack(&files, place)
}

#[test]
fn a_volume_or_a_player_out_of_range_is_named() {
    let (loud, unknown) = (
        Place {
            volume: 128,
            ..Place::default()
        },
        Place {
            player: 32,
            ..Place::default()
        },
    );
    for place in [loud, unknown] {
        let refused = extract(&placed(place), 0);
        assert_eq!(refused, Err(ExtractError::SequenceOutOfRange(0)));
    }
}

#[test]
fn a_player_missing_from_the_list_leaves_every_voice_open() -> Result<(), String> {
    const INFO: usize = 0x40;
    const PLAYER_LIST: usize = INFO + 0x18;
    let mut archive = placed(Place {
        player: 1,
        voices: 0b11,
        ..Place::default()
    });
    let voices = |archive: &[u8]| extract(archive, 0).map(|sequence| sequence.summary().voices);
    assert_eq!(voices(&archive), Ok(0b11));
    let list = archive[PLAYER_LIST..].first_chunk().copied();
    let list = INFO + u32::from_le_bytes(list.ok_or("no player list")?) as usize;
    archive[list] = 1;
    assert_eq!(voices(&archive), Ok(0));
    Ok(())
}

#[test]
fn a_sequence_crosses_the_worklet_boundary_unchanged() -> Result<(), ExtractError> {
    let sequence = Arc::new(small()?);
    let (tag, payload) = AudioCommand::Play(Arc::clone(&sequence)).into_parts();
    assert_eq!(tag, 2);
    assert_eq!(payload.len(), sequence.byte_len());
    assert_eq!(
        AudioCommand::from_parts(tag, payload),
        Some(AudioCommand::Play(sequence))
    );
    Ok(())
}

#[test]
fn a_replaced_sequence_is_handed_back_once_its_voices_ended() -> Result<(), ExtractError> {
    for quality in QUALITIES {
        let mut player = AudioPlayer::new(SAMPLE_RATE);
        player.apply(AudioCommand::SetQuality(quality));
        let first = Arc::new(small()?);
        assert_eq!(player.apply(AudioCommand::Play(Arc::clone(&first))), None);
        render(&mut player, 1_024);
        let second = AudioCommand::Play(Arc::new(small()?));
        assert_eq!(player.apply(second), None);
        assert_eq!(Arc::strong_count(&first), 2);
        render(&mut player, 1_024);
        let unrelated = AudioCommand::SetQuality(quality);
        assert_eq!(player.apply(unrelated), Some(Arc::clone(&first)));
        assert_eq!(Arc::strong_count(&first), 1);
    }
    Ok(())
}

#[test]
fn a_sequence_without_a_voice_is_handed_back_at_once() -> Result<(), ExtractError> {
    let mut player = AudioPlayer::new(SAMPLE_RATE);
    let silent = Arc::new(extract(&sdat(&[0xFF], &[], &[]), 0)?);
    assert_eq!(player.apply(AudioCommand::Play(Arc::clone(&silent))), None);
    let next = AudioCommand::Play(Arc::new(small()?));
    assert_eq!(player.apply(next), Some(silent));
    Ok(())
}

#[test]
fn damaged_payloads_are_refused_or_play_without_a_panic() -> Result<(), ExtractError> {
    let sequence = small()?;
    let samples = sequence.byte_len() - sequence.samples().len() * 2;
    let bytes = sequence.into_bytes();
    for len in 0..samples {
        assert_eq!(PreparedSequence::from_bytes(bytes[..len].to_vec()), None);
    }
    let mut refused = 0;
    let mut player = AudioPlayer::new(SAMPLE_RATE);
    for at in 0..samples {
        for value in [0, 0x7F, 0x80, 0xFF] {
            let mut damaged = bytes.clone();
            damaged[at] = value;
            let Some(sequence) = PreparedSequence::from_bytes(damaged) else {
                refused += 1;
                continue;
            };
            player.apply(AudioCommand::StopAll);
            player.apply(AudioCommand::Play(Arc::new(sequence)));
            let pcm = render(&mut player, 1_600);
            assert!(pcm.iter().all(|s| (-1.0..=1.0).contains(s)), "{at}");
        }
    }
    assert!(refused > 0);
    Ok(())
}

#[test]
fn a_sequence_extracted_wave_by_wave_has_the_same_bytes() -> Result<(), String> {
    let waves = [
        pcm16(&[1, 2, 3, 4]),
        wave(PCM16, 40, vec![0; 8]),
        wave(ADPCM, 1, vec![7; 12]),
        pcm16(&[9; 40]),
    ];
    let patches = [3, 0, 1, 2, 9, 0].map(playing);
    let archive = sdat(&held_note(BASE_KEY), &patches, &waves);
    let whole = extract(&archive, 0).map_err(|err| err.to_string())?;
    let index = SdatIndex::parse(&archive, archive.len()).map_err(|err| err.to_string())?;
    let read = |range: Range<usize>| archive.get(range).map(Cow::Borrowed);
    let mut extraction =
        SequenceExtraction::start(&index, 0, read).map_err(|err| err.to_string())?;
    let mut steps = 0;
    while !extraction.is_complete() {
        extraction.add_next_wave(&index, read);
        steps += 1;
    }
    assert_eq!(steps, 5);
    extraction.add_next_wave(&index, read);
    let extracted = extraction.finish().map_err(|err| err.to_string())?;
    assert_eq!(extracted.rejected_waves(), 1);
    assert_eq!(extracted.into_bytes(), whole.into_bytes());
    Ok(())
}
