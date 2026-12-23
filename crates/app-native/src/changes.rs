use playdqmj1_engine::session::{MAX_PREFERENCES_BYTES, preference_pairs};

fn value_of<'a>(text: &'a str, id: &str) -> Option<&'a str> {
    let found = preference_pairs(text).filter(|(known, _)| *known == id);
    found.last().map(|(_, value)| value)
}

pub fn merged(found: &str, known: &str, wanted: &str) -> String {
    let mut text = String::new();
    let mut keep = |id: &str, value: &str| {
        for part in [id, "=", value, "\n"] {
            text.push_str(part);
        }
    };
    for (id, value) in preference_pairs(found) {
        let (before, now) = (value_of(known, id), value_of(wanted, id));
        if before == now {
            keep(id, value);
        } else if let Some(now) = now {
            keep(id, now);
        }
    }
    for (id, value) in preference_pairs(wanted) {
        if value_of(found, id).is_none() {
            keep(id, value);
        }
    }
    if text.len() > MAX_PREFERENCES_BYTES {
        return wanted.to_owned();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changed_here_replaces_what_is_found() {
        let known = "a=1\nb=2\nc=3\n";
        for (found, wanted, expected) in [
            (known, known, known),
            ("a=9\nb=2\nc=3\n", "a=1\nb=7\nc=3\n", "a=9\nb=7\nc=3\n"),
            ("a=9\nz=5\n", "a=2\nb=2\nc=3\n", "a=2\nz=5\nb=2\nc=3\n"),
            (known, "a=1\nc=3\nd=4\n", "a=1\nc=3\nd=4\n"),
            ("", "a=1\n", "a=1\n"),
        ] {
            assert_eq!(
                merged(found, known, wanted),
                expected,
                "{found:?} {wanted:?}"
            );
        }
    }

    #[test]
    fn a_file_that_would_grow_past_its_bound_is_written_whole() {
        let found = format!("z={}\n", "9".repeat(MAX_PREFERENCES_BYTES - 3));
        assert_eq!(merged(&found, "", "a=1\n"), "a=1\n");
    }
}
