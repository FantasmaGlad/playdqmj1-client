fn class_holds(class: &str, letter: u8) -> bool {
    match class.as_bytes() {
        [low, b'-', high, rest @ ..] => {
            (low..=high).contains(&&letter)
                || class_holds(&class[class.len() - rest.len()..], letter)
        }
        [one, rest @ ..] => {
            *one == letter || class_holds(&class[class.len() - rest.len()..], letter)
        }
        [] => false,
    }
}

fn closing(pattern: &str) -> usize {
    let mut depth = 0;
    let found = pattern.bytes().position(|letter| {
        depth += match letter {
            b'(' => 1,
            b')' => -1,
            _ => 0,
        };
        depth == 0
    });
    found.unwrap_or_else(|| unreachable!("unclosed group in {pattern}"))
}

fn branches(pattern: &str) -> Vec<&str> {
    let (mut depth, mut start, mut found) = (0, 0, Vec::new());
    for (index, letter) in pattern.bytes().enumerate() {
        match letter {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b'|' if depth == 0 => {
                found.push(&pattern[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    found.push(&pattern[start..]);
    found
}

fn repeats(pattern: &str) -> ((usize, usize), &str) {
    let Some(counted) = pattern.strip_prefix('{') else {
        return ((1, 1), pattern);
    };
    let bounds = counted.split_once('}').and_then(|(counts, rest)| {
        let (least, most) = counts.split_once(',').unwrap_or((counts, counts));
        Some(((least.parse().ok()?, most.parse().ok()?), rest))
    });
    bounds.unwrap_or_else(|| unreachable!("unsupported count in {pattern}"))
}

fn ends<'t>(pattern: &str, text: &'t str) -> Vec<&'t str> {
    if pattern.is_empty() {
        return vec![text];
    }
    if pattern.starts_with('(') {
        let end = closing(pattern);
        let inside = branches(&pattern[1..end]).into_iter();
        let left = inside.flat_map(|branch| ends(branch, text));
        return left
            .flat_map(|text| ends(&pattern[end + 1..], text))
            .collect();
    }
    let (class, rest) = match pattern.strip_prefix('[') {
        Some(class) => class
            .split_once(']')
            .unwrap_or_else(|| unreachable!("unclosed class in {pattern}")),
        None => pattern.split_at(1),
    };
    let ((least, most), rest) = repeats(rest);
    let held = text
        .bytes()
        .take_while(|letter| class_holds(class, *letter));
    let counts = least..=held.count().min(most);
    counts
        .flat_map(|count| ends(rest, &text[count..]))
        .collect()
}

pub fn matches(pattern: &str, text: &str) -> bool {
    let whole = pattern.strip_prefix('^').and_then(|p| p.strip_suffix('$'));
    let whole = whole.unwrap_or_else(|| unreachable!("{pattern} is not anchored"));
    ends(whole, text).contains(&"")
}

#[test]
fn the_patterns_of_the_schema_are_read_as_written() {
    for (pattern, text, expected) in [
        ("^[0-9a-f]{8}$", "9c6295eb", true),
        ("^[0-9a-f]{8}$", "9c6295e", false),
        ("^[0-9a-f]{8}$", "9c6295eba", false),
        ("^[0-9a-f]{8}$", "9c6295eg", false),
        ("^(a|bc|(d|e):[1-3])$", "bc", true),
        ("^(a|bc|(d|e):[1-3])$", "e:3", true),
        ("^(a|bc|(d|e):[1-3])$", "e:4", false),
        ("^(a|bc|(d|e):[1-3])$", "", false),
        ("^x[0-9]{1,2}$", "x12", true),
        ("^x[0-9]{1,2}$", "x", false),
        ("^x[0-9]{1,2}$", "x123", false),
    ] {
        assert_eq!(matches(pattern, text), expected, "{pattern} {text}");
    }
}
