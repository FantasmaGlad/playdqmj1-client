use std::borrow::Cow;
use std::sync::Arc;

use playdqmj1_audio::prepared::{StreamHead, WaveFormat};
use playdqmj1_audio::{
    AudioCommand, AudioPlayer, AudioQuality, ExtractError, PreparedStream, Retired, extract_stream,
};
use playdqmj1_core::formats::FormatError;
use playdqmj1_core::formats::audio::Sdat;
use playdqmj1_core::formats::audio::wave::decode_ima_adpcm;
use playdqmj1_core::nds::Rom;

use crate::archive::{StreamPlace, Strm, stream_archive};
use crate::game::STREAM_VOICES;
use crate::mixing::channel;
use crate::spectrum::largest_step;
use crate::trace::digest;
use crate::{ADPCM, PCM8, PCM16, QUALITIES, SAMPLE_RATE, extract_first_stream, render};

const CLOCK: u16 = 23;
const SETTLED: usize = 4_096;
const EUR_STREAMS: &str = include_str!("eur_streams.txt");

pub const fn on(player: u8, priority: u8) -> StreamPlace {
    StreamPlace {
        volume: 127,
        priority,
        player,
    }
}

fn strm(encoding: u8, blocks: Vec<(usize, Vec<Vec<u8>>)>) -> Strm {
    Strm {
        encoding,
        loops: false,
        clock: CLOCK,
        loop_start: 0,
        blocks,
    }
}

pub fn held(channels: &[i8], samples: usize) -> Strm {
    let block = channels
        .iter()
        .map(|level| vec![level.cast_unsigned(); samples]);
    strm(PCM8, vec![(samples, block.collect())])
}

pub fn prepared(strm: &Strm, place: StreamPlace) -> Result<Arc<PreparedStream>, String> {
    let archive = stream_archive(strm.file(), place, &STREAM_VOICES);
    let stream = extract_first_stream(&archive).map_err(|e| e.to_string())?;
    Ok(Arc::new(stream))
}

fn samples_of(stream: &PreparedStream, channel: u16) -> Vec<i16> {
    let span = stream.span(channel).map(|s| s.start..s.start + s.len);
    let samples = stream.samples().get(span.unwrap_or_default());
    let samples = samples.unwrap_or_default().iter();
    samples.map(|sample| i16::from_le_bytes(*sample)).collect()
}

fn playing(player: &AudioPlayer) -> Option<u32> {
    player.report().metrics.map(|m| m.stream_players)
}

fn player_of(quality: AudioQuality) -> AudioPlayer {
    let mut player = AudioPlayer::new(SAMPLE_RATE);
    player.apply(AudioCommand::SetQuality(quality));
    player
}

#[test]
fn the_blocks_of_a_stream_join_channel_by_channel() -> Result<(), String> {
    let bytes = |seed: usize, len: usize| -> Vec<u8> {
        (0..len).map(|i| (i * 37 + seed * 101) as u8).collect()
    };
    let adpcm = |seed: usize, len: usize| [&[seed as u8, 3, 9, 0][..], &bytes(seed, len)].concat();
    let pcm8 = |raw: &[u8]| -> Vec<i16> {
        let samples = raw.iter().map(|b| i16::from(b.cast_signed()) << 8);
        samples.collect()
    };
    let pcm16 = |raw: &[u8]| -> Vec<i16> {
        let samples = raw.as_chunks().0.iter();
        samples.map(|sample| i16::from_le_bytes(*sample)).collect()
    };
    let decoded = |raw: &[u8]| decode_ima_adpcm(raw).unwrap_or_default();
    let blocks = |encoding| -> Vec<(usize, Vec<Vec<u8>>)> {
        let block = |seed: usize, samples: usize| match encoding {
            PCM8 => bytes(seed, samples),
            PCM16 => bytes(seed, samples * 2),
            _ => adpcm(seed, samples.div_ceil(2)),
        };
        [(0, 96), (1, 96), (2, 33)]
            .map(|(rank, samples)| {
                let channels = vec![block(rank * 2, samples), block(rank * 2 + 1, samples)];
                (samples, channels)
            })
            .to_vec()
    };
    for encoding in [PCM8, PCM16, ADPCM] {
        let strm = strm(encoding, blocks(encoding));
        let stream = prepared(&strm, on(0, 64))?;
        let head = stream.head();
        assert_eq!((head.len, head.period), (225, 736));
        assert_eq!(head.voices, [Some(12), Some(13)]);
        for channel in 0..2 {
            let expected: Vec<i16> = strm
                .blocks
                .iter()
                .flat_map(|(samples, channels)| {
                    let raw = &channels[channel];
                    let mut block = match encoding {
                        PCM8 => pcm8(raw),
                        PCM16 => pcm16(raw),
                        _ => decoded(raw),
                    };
                    block.truncate(*samples);
                    block
                })
                .collect();
            assert_eq!(samples_of(&stream, channel as u16), expected, "{encoding}");
        }
    }
    Ok(())
}

#[test]
fn a_stereo_stream_keeps_its_first_channel_on_a_player_of_one_voice() -> Result<(), String> {
    let stream = prepared(&held(&[64, -32], 50), on(2, 64))?;
    assert_eq!(stream.head().voices, [Some(15), None]);
    assert_eq!(samples_of(&stream, 0), [0x4000; 50]);
    assert_eq!(stream.span(1), None);
    let mono = prepared(&held(&[64], 50), on(0, 64))?;
    assert_eq!(mono.head().voices, [Some(12), None]);
    Ok(())
}

#[test]
fn a_stream_sounds_on_its_sides_at_its_level() -> Result<(), String> {
    for quality in QUALITIES {
        let tolerance = match quality {
            AudioQuality::Classic => 1.0 / 512.0,
            AudioQuality::High | AudioQuality::Ultra => 1.0 / 65_536.0,
        };
        for (channels, volume, expected) in [
            (&[64, -32][..], 127, [0.5, -0.25]),
            (&[64], 127, [0.25, 0.25]),
            (&[64, -32], 64, [0.25, -0.125]),
        ] {
            let mut place = on(0, 64);
            place.volume = volume;
            let stream = prepared(&held(channels, 6_000), place)?;
            let mut player = player_of(quality);
            assert_eq!(player.apply(AudioCommand::PlayStream(stream)), None);
            render(&mut player, SETTLED);
            for frame in render(&mut player, 64).as_chunks::<2>().0 {
                for (level, expected) in frame.iter().zip(expected) {
                    let error = (level - expected).abs();
                    assert!(error <= tolerance, "{quality:?} {volume}: {level}");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn a_looped_stream_repeats_from_its_loop_start() -> Result<(), String> {
    let segments = [64i8, -64, 32].map(|level| vec![level.cast_unsigned(); 501]);
    let looped = Strm {
        loops: true,
        loop_start: 501,
        ..strm(PCM8, vec![(1_503, vec![segments.concat()])])
    };
    for quality in QUALITIES {
        let mut player = player_of(quality);
        let stream = prepared(&looped, on(1, 64))?;
        player.apply(AudioCommand::PlayStream(stream));
        let mut rendered = 0;
        for segment in 0..40 {
            let expected = [0.25, -0.25, 0.125][match segment {
                0 => 0,
                later => 2 - later % 2,
            }];
            let middle = (segment * 501 + 250) * 1_472 * 48_000 / 33_513_982;
            let level = render(&mut player, middle - rendered)
                .last()
                .copied()
                .unwrap_or_default();
            rendered = middle;
            let error = (level - expected).abs();
            assert!(error < 0.002, "{quality:?} {segment}: {level}");
        }
        assert_eq!(playing(&player), Some(2));
    }
    Ok(())
}

#[test]
fn a_stream_leaves_its_voices_at_the_game_frame_that_follows_its_buffer() -> Result<(), String> {
    for (encoding, samples, game_frames) in [
        (PCM8, 1, 6),
        (PCM8, 2_048, 6),
        (PCM8, 2_049, 7),
        (PCM8, 3_000, 9),
        (PCM8, 3_073, 10),
        (PCM16, 100, 3),
        (PCM16, 1_025, 4),
        (ADPCM, 1_024, 3),
    ] {
        let bytes = match encoding {
            PCM8 => samples,
            PCM16 => samples * 2,
            _ => 4 + samples / 2,
        };
        let stream = prepared(
            &strm(encoding, vec![(samples, vec![vec![0; bytes]])]),
            on(2, 64),
        )?;
        let mut player = player_of(AudioQuality::Classic);
        player.apply(AudioCommand::PlayStream(stream));
        render(&mut player, game_frames * 560_190 * 48_000 / 33_513_982);
        assert_eq!(playing(&player), Some(4), "{encoding} {samples}");
        render(&mut player, 2);
        assert_eq!(playing(&player), Some(0), "{encoding} {samples}");
    }
    Ok(())
}

#[test]
fn a_stream_fades_stops_and_obeys_a_global_stop() -> Result<(), String> {
    let looped = Strm {
        loops: true,
        ..held(&[64], 600)
    };
    let mut player = player_of(AudioQuality::High);
    let level = |player: &mut AudioPlayer| render(player, SETTLED)[SETTLED * 2 - 1];
    player.apply(AudioCommand::PlayStream(prepared(&looped, on(1, 64))?));
    assert!((level(&mut player) - 0.25).abs() < 1e-4);
    let fade = |volume| AudioCommand::FadeStream {
        player: 1,
        volume,
        frames: 2,
    };
    player.apply(fade(64));
    assert!((level(&mut player) - 0.125).abs() < 1e-4);
    player.apply(fade(127));
    assert!((level(&mut player) - 0.25).abs() < 1e-4);
    let stop = |frames| AudioCommand::StopStream { player: 1, frames };
    player.apply(stop(20));
    level(&mut player);
    assert_eq!(playing(&player), Some(2));
    player.apply(fade(127));
    render(&mut player, 15 * 803);
    assert_eq!(playing(&player), Some(0));
    assert_eq!(level(&mut player).to_bits(), 0);
    player.apply(AudioCommand::PlayStream(prepared(&looped, on(0, 64))?));
    player.apply(AudioCommand::PlayStream(prepared(&looped, on(2, 64))?));
    level(&mut player);
    assert_eq!(playing(&player), Some(5));
    player.apply(AudioCommand::StopAll);
    assert_eq!(playing(&player), Some(0));
    level(&mut player);
    assert_eq!(level(&mut player).to_bits(), 0);
    Ok(())
}

#[test]
fn a_stream_cut_short_fades_over_two_milliseconds_in_ultra_only() -> Result<(), String> {
    for (quality, quietest, loudest) in [
        (AudioQuality::Classic, 0.12, 0.25),
        (AudioQuality::High, 0.249, 0.251),
        (AudioQuality::Ultra, 0.0, 0.25 / 119.0),
    ] {
        let stream = prepared(&held(&[64], 9_000), on(1, 64))?;
        let mut player = player_of(quality);
        player.apply(AudioCommand::PlayStream(stream));
        render(&mut player, SETTLED);
        player.apply(AudioCommand::StopStream {
            player: 1,
            frames: 0,
        });
        let left = channel(&render(&mut player, SETTLED), 0);
        assert!((left[0] - 0.25).abs() < 0.002);
        assert_eq!(left[SETTLED - 1].to_bits(), 0);
        let step = largest_step(&left);
        assert!((quietest..=loudest).contains(&step), "{quality:?}: {step}");
    }
    Ok(())
}

#[test]
fn a_weaker_stream_and_a_taken_voice_are_refused_handed_back_and_counted() -> Result<(), String> {
    let mut player = AudioPlayer::new(SAMPLE_RATE);
    let strong = prepared(&held(&[64], 4_000), on(0, 64))?;
    player.apply(AudioCommand::PlayStream(Arc::clone(&strong)));
    for (refused, place) in (1..).zip([on(0, 63), on(3, 127)]) {
        let weak = prepared(&held(&[32], 4_000), place)?;
        let command = AudioCommand::PlayStream(Arc::clone(&weak));
        assert_eq!(player.apply(command), None);
        assert_eq!(player.report().rejected_commands, refused);
        assert_eq!(player.take_retired(), Some(Retired::Stream(weak)));
        assert_eq!(player.take_retired(), None);
        assert_eq!(playing(&player), Some(1));
    }
    let next = prepared(&held(&[32], 4_000), on(0, 64))?;
    player.apply(AudioCommand::PlayStream(next));
    assert_eq!(player.take_retired(), Some(Retired::Stream(strong)));
    assert_eq!(player.report().rejected_commands, 2);
    Ok(())
}

#[test]
fn every_stream_is_handed_back_once_and_none_is_refused_for_want_of_room() -> Result<(), String> {
    let template = prepared(&held(&[64, -64], 3_000), on(0, 64))?;
    let channels = [samples_of(&template, 0), samples_of(&template, 1)];
    for quality in QUALITIES {
        let mut player = player_of(quality);
        let (mut handed_back, mut requested) = (0, Vec::new());
        for request in 0..400u16 {
            let owner = (request * 7 % 4) as u8;
            let first = owner * 4 + (request / 4 % 4) as u8;
            let head = StreamHead {
                player: owner,
                voices: [Some(first), Some(owner * 4 + (first + 1) % 4)],
                ..*template.head()
            };
            let stream = PreparedStream::encode(&head, &channels).map(Arc::new);
            let stream = stream.ok_or("the header is refused")?;
            requested.push(Arc::clone(&stream));
            player.apply(AudioCommand::PlayStream(stream));
            while player.take_retired().is_some() {
                handed_back += 1;
            }
            render(&mut player, usize::from(request % 5) * 40);
        }
        assert_eq!(player.report().rejected_commands, 0);
        assert_eq!(playing(&player), Some(15));
        player.apply(AudioCommand::StopAll);
        render(&mut player, SETTLED);
        while player.take_retired().is_some() {
            handed_back += 1;
        }
        assert_eq!(handed_back, requested.len());
        assert!(requested.iter().all(|s| Arc::strong_count(s) == 1));
    }
    Ok(())
}

#[test]
fn a_damaged_stream_payload_is_refused_or_plays_without_a_panic() -> Result<(), String> {
    const HEADER: usize = 24;
    let looped = Strm {
        loops: true,
        loop_start: 20,
        ..held(&[64, -64], 90)
    };
    let stream = prepared(&looped, on(0, 64))?;
    let bytes = Arc::unwrap_or_clone(stream).into_bytes();
    for len in (0..HEADER).chain([bytes.len() - 1, bytes.len() - 2]) {
        assert_eq!(PreparedStream::from_bytes(bytes[..len].to_vec()), None);
    }
    for (loop_start, accepted) in [(89, true), (90, false), (91, false)] {
        let mut looped = bytes.clone();
        looped[HEADER - 4] = loop_start;
        let stream = PreparedStream::from_bytes(looped);
        assert_eq!(stream.is_some(), accepted, "{loop_start}");
    }
    let longer = [&bytes[..], &[0, 0]].concat();
    assert_eq!(PreparedStream::from_bytes(longer), None);
    let mut accepted = 0;
    for at in 0..HEADER {
        for value in [0, 1, 0x7F, 0x80, 0xFF] {
            let mut damaged = bytes.clone();
            damaged[at] = value;
            let Some(stream) = PreparedStream::from_bytes(damaged) else {
                continue;
            };
            accepted += 1;
            for quality in QUALITIES {
                let mut player = player_of(quality);
                player.apply(AudioCommand::PlayStream(Arc::new(stream.clone())));
                let pcm = render(&mut player, 1_600);
                assert!(pcm.iter().all(|s| (-1.0..=1.0).contains(s)), "{at}");
            }
        }
    }
    assert!((30..HEADER * 5).contains(&accepted), "{accepted}");
    Ok(())
}

#[test]
fn a_header_out_of_its_samples_is_refused_before_any_room_is_taken() -> Result<(), String> {
    let stream = prepared(&held(&[64, -64], 90), on(0, 64))?;
    let channels = [samples_of(&stream, 0), samples_of(&stream, 1)];
    let with_len = |len| StreamHead {
        len,
        ..*stream.head()
    };
    for (len, accepted) in [(0, false), (1, true), (90, true), (91, false)] {
        let encoded = PreparedStream::encode(&with_len(len), &channels);
        assert_eq!(encoded.is_some(), accepted, "{len}");
    }
    let endless = PreparedStream::encode(&with_len(u32::MAX), &channels);
    assert_eq!(endless, None);
    for (loop_start, accepted) in [(0, true), (89, true), (90, false), (91, false)] {
        let looped = StreamHead {
            loop_start: Some(loop_start),
            ..with_len(90)
        };
        let encoded = PreparedStream::encode(&looped, &channels);
        assert_eq!(encoded.is_some(), accepted, "{loop_start}");
    }
    let alone = PreparedStream::encode(&with_len(90), &channels[..1]);
    assert_eq!(alone, None);
    Ok(())
}

#[test]
fn an_unreadable_stream_file_is_named() -> Result<(), String> {
    let file = held(&[64], 90).file();
    let refusal = |file: Vec<u8>, place: StreamPlace| {
        extract_first_stream(&stream_archive(file, place, &STREAM_VOICES)).err()
    };
    assert_eq!(refusal(file.clone(), on(0, 64)), None);
    let damaged = |at: usize, value: &[u8]| {
        let mut damaged = file.clone();
        damaged[at..at + value.len()].copy_from_slice(value);
        refusal(damaged, on(0, 64))
    };
    let endless = u32::MAX.to_le_bytes();
    for (at, value) in [
        (0, b"SWAR"),
        (0x10, b"DATA"),
        (0x18, &[7, 0, 1, 0]),
        (0x18, &[0, 0, 0, 0]),
        (0x1C, &[0, 0, 0, 8]),
        (0x28, &endless),
        (0x2C, &endless),
        (0x38, &endless),
        (0x3C, &[0; 4]),
        (0x3C, &endless),
    ] {
        let refused = damaged(at, value);
        let named = matches!(refused, Some(ExtractError::Format(_)));
        assert!(named, "{at:#x} {value:?}: {refused:?}");
    }
    for blocks in [2, u32::MAX] {
        let mut hollow = file.clone();
        hollow[0x2C..0x30].copy_from_slice(&blocks.to_le_bytes());
        hollow[0x34..0x38].fill(0);
        if blocks == 2 {
            hollow[0x30..0x34].fill(0);
        }
        let refused = refusal(hollow, on(0, 64));
        let named = matches!(
            refused,
            Some(ExtractError::Format(FormatError::InvalidBlock {
                format: "STRM_blocks",
                ..
            }))
        );
        assert!(named, "{blocks}: {refused:?}");
    }
    let unknown_step = strm(ADPCM, vec![(8, vec![vec![0, 0, 89, 0, 1, 2, 3, 4]])]);
    let refused = refusal(unknown_step.file(), on(0, 64));
    assert!(matches!(refused, Some(ExtractError::Format(_))));
    let out_of_range = Some(ExtractError::StreamOutOfRange(0));
    assert_eq!(damaged(0x18, &[0, 1, 1, 0]), None);
    assert_eq!(damaged(0x1C, &[0; 4]), out_of_range);
    assert_eq!(damaged(0x2C, &[0; 4]), out_of_range);
    for len in 0..0x68 {
        assert!(refusal(file[..len].to_vec(), on(0, 64)).is_some(), "{len}");
    }
    assert_eq!(
        refusal(file.clone(), on(4, 64)),
        Some(ExtractError::NoStreamPlayer(4))
    );
    let mut loud = on(0, 64);
    loud.volume = 128;
    assert_eq!(refusal(file.clone(), loud), out_of_range);
    let both = held(&[64, 64], 90).file();
    let on_one_voice = stream_archive(both, on(0, 64), &[&[12, 12]]);
    assert_eq!(extract_first_stream(&on_one_voice).err(), out_of_range);
    let archive = stream_archive(file, on(0, 64), &STREAM_VOICES);
    let sdat = Sdat::parse(&archive).map_err(|e| e.to_string())?;
    let absent = extract_stream(sdat.index(), 1, |range| {
        archive.get(range).map(Cow::Borrowed)
    });
    assert_eq!(absent.err(), Some(ExtractError::UnknownStream(1)));
    Ok(())
}

#[test]
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn every_stream_of_the_game_holds_the_samples_of_the_console() -> Result<(), String> {
    let path = std::env::var_os("PLAYDQMJ1_ROM_EUR").ok_or("PLAYDQMJ1_ROM_EUR is not set")?;
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let rom = Rom::parse(&bytes).map_err(|e| e.to_string())?;
    let archive = rom
        .nitrofs()
        .file_by_path(rom.profile().sdat_path)
        .ok_or("the ROM has no sound archive")?
        .map_err(|e| e.to_string())?;
    let sounds = Sdat::parse(archive).map_err(|e| e.to_string())?;
    let (mut formats, mut stereo, mut looped) = ([0; 3], 0, 0);
    for line in EUR_STREAMS.lines() {
        let mut fields = line.split_whitespace();
        let mut number = || fields.next().and_then(|field| field.parse::<usize>().ok());
        let (index, len) = number().zip(number()).ok_or(line)?;
        let stream = extract_stream(sounds.index(), index, |range| {
            archive.get(range).map(Cow::Borrowed)
        })
        .map_err(|e| format!("stream {index}: {e}"))?;
        let head = stream.head();
        assert_eq!(head.len as usize, len, "stream {index}");
        let expected: Vec<&str> = fields.collect();
        let channels = 0..head.voices.iter().flatten().count() as u16;
        let digests = channels.map(|channel| {
            let samples = samples_of(&stream, channel);
            let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
            digest(&bytes)
        });
        assert_eq!(digests.collect::<Vec<_>>(), expected, "stream {index}");
        formats[usize::from(head.format.code())] += 1;
        stereo += usize::from(head.voices[1].is_some());
        looped += usize::from(head.loop_start.is_some());
        assert!(!matches!(head.format, WaveFormat::Pcm16), "stream {index}");
    }
    assert_eq!((formats, stereo, looped), ([207, 0, 1], 49, 10));
    Ok(())
}
