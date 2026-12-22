use core::fmt;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

pub const HELP: &str = "\
usage: playdqmj1 [ROM] [--fullscreen]
       playdqmj1 --probe ROM
       playdqmj1 --version | --help

  ROM            Dragon Quest Monsters: Joker cartridge image (.nds) to open
  --fullscreen   start in full screen
  --probe ROM    load the image without a window and print its report as JSON
  --version      print the version and its source revision
  --help         print this help

exit status:
  0  success
  1  the image, the window or the graphics device failed
  2  the command line was refused";

const FULLSCREEN: &str = "--fullscreen";
const PROBE: &str = "--probe";
const VERSION: &str = "--version";
const SHOW_HELP: &str = "--help";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Play {
        rom: Option<PathBuf>,
        fullscreen: bool,
    },
    Probe(PathBuf),
    Version,
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageError {
    UnknownOption(OsString),
    Repeated(&'static str),
    MissingRom,
    SecondRom(OsString),
    NotAlone(&'static str),
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownOption(option) => write!(f, "unknown option '{}'", option.display()),
            Self::Repeated(option) => write!(f, "{option} is given twice"),
            Self::MissingRom => write!(f, "{PROBE} needs a ROM path"),
            Self::SecondRom(path) => write!(f, "unexpected second ROM '{}'", path.display()),
            Self::NotAlone(option) => write!(f, "{option} takes no other argument"),
        }
    }
}

impl core::error::Error for UsageError {}

#[derive(Debug, Default)]
struct Arguments {
    rom: Option<PathBuf>,
    probe: Option<PathBuf>,
    fullscreen: bool,
    version: bool,
    help: bool,
}

fn is_option(arg: &OsStr) -> bool {
    arg.as_encoded_bytes().starts_with(b"-")
}

const fn raise(flag: &mut bool, name: &'static str) -> Result<(), UsageError> {
    if *flag {
        return Err(UsageError::Repeated(name));
    }
    *flag = true;
    Ok(())
}

impl Arguments {
    fn read(args: impl IntoIterator<Item = OsString>) -> Result<Self, UsageError> {
        let mut parsed = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some(FULLSCREEN) => raise(&mut parsed.fullscreen, FULLSCREEN)?,
                Some(VERSION) => raise(&mut parsed.version, VERSION)?,
                Some(SHOW_HELP) => raise(&mut parsed.help, SHOW_HELP)?,
                Some(PROBE) if parsed.probe.is_some() => return Err(UsageError::Repeated(PROBE)),
                Some(PROBE) => {
                    let rom = args.next().filter(|rom| !is_option(rom));
                    parsed.probe = Some(rom.ok_or(UsageError::MissingRom)?.into());
                }
                _ if is_option(&arg) => return Err(UsageError::UnknownOption(arg)),
                _ if parsed.rom.is_some() => return Err(UsageError::SecondRom(arg)),
                _ => parsed.rom = Some(arg.into()),
            }
        }
        Ok(parsed)
    }

    fn command(self) -> Result<Command, UsageError> {
        let play = self.rom.is_some() || self.fullscreen;
        let (option, command) = match (self.help, self.version, self.probe) {
            (true, false, None) => (SHOW_HELP, Command::Help),
            (false, true, None) => (VERSION, Command::Version),
            (false, false, Some(rom)) => (PROBE, Command::Probe(rom)),
            (false, false, None) => {
                return Ok(Command::Play {
                    rom: self.rom,
                    fullscreen: self.fullscreen,
                });
            }
            (true, _, _) => return Err(UsageError::NotAlone(SHOW_HELP)),
            (false, true, Some(_)) => return Err(UsageError::NotAlone(VERSION)),
        };
        if play {
            return Err(UsageError::NotAlone(option));
        }
        Ok(command)
    }
}

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command, UsageError> {
    Arguments::read(args)?.command()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Command, UsageError> {
        parse(args.iter().map(OsString::from))
    }

    fn play(rom: Option<&str>, fullscreen: bool) -> Command {
        Command::Play {
            rom: rom.map(PathBuf::from),
            fullscreen,
        }
    }

    #[test]
    fn every_documented_form_is_accepted() {
        assert_eq!(parsed(&[]), Ok(play(None, false)));
        assert_eq!(parsed(&["a.nds"]), Ok(play(Some("a.nds"), false)));
        for args in [["--fullscreen", "a.nds"], ["a.nds", "--fullscreen"]] {
            assert_eq!(parsed(&args), Ok(play(Some("a.nds"), true)));
        }
        let probe = Command::Probe(PathBuf::from("a.nds"));
        assert_eq!(parsed(&["--probe", "a.nds"]), Ok(probe));
        assert_eq!(parsed(&["--version"]), Ok(Command::Version));
        assert_eq!(parsed(&["--help"]), Ok(Command::Help));
        for option in [FULLSCREEN, PROBE, VERSION, SHOW_HELP] {
            assert!(HELP.contains(option), "{option}");
        }
    }

    #[test]
    fn anything_else_is_refused_with_its_reason() {
        let unknown = |option: &str| UsageError::UnknownOption(option.into());
        let second = |path: &str| UsageError::SecondRom(path.into());
        for (args, error) in [
            (&["--nimp"][..], unknown("--nimp")),
            (&["a.nds", "-f"], unknown("-f")),
            (&["--rom", "a.nds"], unknown("--rom")),
            (&["--version", "--nimp"], unknown("--nimp")),
            (&["--probe=a.nds"], unknown("--probe=a.nds")),
            (&["a.nds", "b.nds"], second("b.nds")),
            (&["--probe"], UsageError::MissingRom),
            (&["--probe", "--help"], UsageError::MissingRom),
            (
                &["--fullscreen", "--fullscreen"],
                UsageError::Repeated(FULLSCREEN),
            ),
            (
                &["--probe", "a", "--probe", "b"],
                UsageError::Repeated(PROBE),
            ),
            (&["--probe", "a", "b"], UsageError::NotAlone(PROBE)),
            (
                &["--probe", "a", "--fullscreen"],
                UsageError::NotAlone(PROBE),
            ),
            (&["--version", "a.nds"], UsageError::NotAlone(VERSION)),
            (&["--help", "--version"], UsageError::NotAlone(SHOW_HELP)),
            (
                &["--version", "--probe", "a"],
                UsageError::NotAlone(VERSION),
            ),
        ] {
            assert_eq!(parsed(args), Err(error), "{args:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_path_outside_utf8_is_a_path_and_an_option_outside_utf8_is_refused() {
        use std::os::unix::ffi::OsStringExt;

        let rom = OsString::from_vec(b"/tmp/\xff.nds".to_vec());
        let expected = Command::Probe(rom.clone().into());
        assert_eq!(parse([OsString::from(PROBE), rom.clone()]), Ok(expected));
        assert_eq!(
            parse([rom.clone()]),
            Ok(Command::Play {
                rom: Some(rom.into()),
                fullscreen: false,
            })
        );
        let option = OsString::from_vec(b"--\xff".to_vec());
        assert_eq!(
            parse([option.clone()]),
            Err(UsageError::UnknownOption(option))
        );
    }
}
