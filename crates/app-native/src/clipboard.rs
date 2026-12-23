use core::fmt;

use crate::config_dir::ConfigDir;

const SNAPSHOT_FILE: &str = "diagnostics.json";
const COPIED: &str = "diagnostics copied to the clipboard";

#[derive(Default)]
pub struct Clipboard(Option<arboard::Clipboard>);

impl fmt::Debug for Clipboard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Clipboard").field(&self.0.is_some()).finish()
    }
}

impl Clipboard {
    fn copy(&mut self, text: &str) -> Result<(), arboard::Error> {
        let mut board = match self.0.take() {
            Some(board) => board,
            None => arboard::Clipboard::new()?,
        };
        board.set_text(text)?;
        self.0 = Some(board);
        Ok(())
    }

    pub fn deliver(&mut self, text: &str, dir: Option<&ConfigDir>) -> String {
        announced(text, self.copy(text), dir)
    }
}

fn announced(text: &str, copied: Result<(), arboard::Error>, dir: Option<&ConfigDir>) -> String {
    match copied {
        Ok(()) => String::from(COPIED),
        Err(err) => save_instead(text, &err.to_string(), dir),
    }
}

fn save_instead(text: &str, cause: &str, dir: Option<&ConfigDir>) -> String {
    let Some(dir) = dir else {
        return format!("diagnostics lost: no configuration folder; {cause}");
    };
    match dir.write(SNAPSHOT_FILE, text) {
        Ok(path) => format!("diagnostics saved in {}; {cause}", path.display()),
        Err(err) => format!("diagnostics lost: {err}; {cause}"),
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, io};

    use super::*;
    use crate::scratch::Scratch;

    #[test]
    fn without_a_clipboard_the_diagnostics_go_to_an_announced_file() -> io::Result<()> {
        let scratch = Scratch::new("clipboard")?;
        let dir = ConfigDir::at(scratch.path());
        let path = dir.file(SNAPSHOT_FILE);
        let message = save_instead("{}", "no clipboard", Some(&dir));
        let expected = format!("diagnostics saved in {}; no clipboard", path.display());
        assert_eq!(message, expected);
        assert_eq!(fs::read_to_string(&path)?, "{}");
        fs::remove_file(&path)?;
        fs::create_dir(&path)?;
        for dir in [Some(&dir), None] {
            let message = save_instead("{}", "no clipboard", dir);
            assert!(message.starts_with("diagnostics lost: "), "{message}");
            assert!(message.ends_with("; no clipboard"), "{message}");
        }
        Ok(())
    }

    #[test]
    fn a_copy_is_announced_only_when_it_was_made() {
        assert_eq!(announced("{}", Ok(()), None), COPIED);
        let failed = announced("{}", Err(arboard::Error::ContentNotAvailable), None);
        assert!(failed.starts_with("diagnostics lost: "), "{failed}");
    }
}
