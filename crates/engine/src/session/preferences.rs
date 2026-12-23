use core::fmt::Write;

use super::Session;
use crate::settings::{SettingChange, SettingKind};

pub const MAX_PREFERENCES_BYTES: usize = 4 << 10;

pub fn preference_pairs(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.split_once('=').unwrap_or((line, "")))
}

impl Session {
    pub fn preferences(&self) -> String {
        let mut text = String::new();
        for kind in SettingKind::ALL {
            let value = self.settings().value_id(kind);
            let _ = writeln!(text, "{}={value}", kind.id());
        }
        text
    }

    pub fn restore_preference(&mut self, id: &str, value: &str) {
        match SettingChange::from_ids(id, value) {
            Some(change) => self.apply(change),
            None => self
                .log
                .push(format!("saved setting ignored: {id:.32}={value:.32}")),
        }
    }

    pub fn restore_preferences(&mut self, text: &str) {
        if text.len() > MAX_PREFERENCES_BYTES {
            let size = text.len();
            self.log.push(format!(
                "saved settings ignored: {size} bytes, over {MAX_PREFERENCES_BYTES}"
            ));
            return;
        }
        for (id, value) in preference_pairs(text) {
            self.restore_preference(id, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use playdqmj1_audio::MasterVolume;

    use super::*;
    use crate::cadence::FrameLimit;
    use crate::format::{PictureFormat, Ratio};
    use crate::resolution::{Resolution, Scale};
    use crate::settings::{DisplayMode, QualityPreset, Settings, VsyncMode};

    #[test]
    fn preferences_restore_every_setting_in_another_session() {
        let ratio = Ratio::new(17, 9).unwrap_or(Ratio::DS);
        let limit = FrameLimit::from_id("144").unwrap_or_default();
        let mut session = Session::new(0);
        for change in [
            SettingChange::Display(DisplayMode::SplitScreen),
            SettingChange::Format(PictureFormat::Fixed(ratio)),
            SettingChange::Quality(QualityPreset::Classic),
            SettingChange::Resolution(Resolution::Fixed(Scale::OneAndHalf)),
            SettingChange::Vsync(VsyncMode::Auto),
            SettingChange::Limit(limit),
            SettingChange::Volume(MasterVolume::MUTE),
        ] {
            session.apply(change);
        }
        let text = session.preferences();
        assert_eq!(
            text,
            "display_mode=split_screen\npicture_format=17:9\nquality_preset=classic\nrender_resolution=150\nvsync_mode=auto\nframe_limit=144\nmaster_volume=0\n"
        );
        let mut restored = Session::new(1);
        restored.restore_preferences(&text.replace('\n', "\r\n"));
        assert_eq!(restored.settings(), session.settings());
        assert!(restored.log.is_empty());
    }

    #[test]
    fn an_unknown_value_is_logged_and_keeps_the_default() {
        let mut session = Session::new(0);
        session.restore_preferences(
            "\nmaster_volume=7\ngamma=2\nnoise\nrender_resolution=300\nquality_preset=high\n",
        );
        let expected = Settings {
            quality: QualityPreset::High,
            ..Settings::default()
        };
        assert_eq!(*session.settings(), expected);
        let lines: Vec<&str> = session.log.lines().collect();
        assert_eq!(
            lines,
            [
                "saved setting ignored: master_volume=7",
                "saved setting ignored: gamma=2",
                "saved setting ignored: noise=",
                "saved setting ignored: render_resolution=300",
            ]
        );
        let long = "quality_preset=classic\n".repeat(200);
        session.restore_preferences(&long);
        assert_eq!(*session.settings(), expected);
        assert_eq!(
            session.log.lines().next_back(),
            Some("saved settings ignored: 4600 bytes, over 4096")
        );
    }
}
