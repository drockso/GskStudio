use crate::{Language, Model};
use std::{collections::HashMap, sync::LazyLock};
static DICT: LazyLock<HashMap<&str, Vec<&str>>> = LazyLock::new(|| {
    let mut map = HashMap::new();
    for line in include_str!("commands.tsv").lines() {
        let (codes, rest) = line.split_once('\t').unwrap();
        let labels: Vec<_> = rest.split('\t').collect();
        for code in codes.split_whitespace() {
            map.insert(code, labels.clone());
        }
    }
    map
});
pub fn label(key: &str) -> &'static str {
    DICT.get(key).unwrap_or(&DICT["?"])[Language::active() as usize]
}

// Keep the original spelling, including leading zeroes, for display.
fn tokens(line: &str) -> Vec<&str> {
    let b = line.as_bytes();
    let mut i = 0;
    let mut result = vec![];
    while i < b.len() {
        let start = i;
        let c = b[i];
        i += 1;
        match c {
            b';' => break,
            b'(' => {
                let mut depth = 1;
                while i < b.len() && depth > 0 {
                    match b[i] {
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    i += 1
                }
                continue;
            }
            b'%' => {}
            b'A'..=b'Z' | b'a'..=b'z' | b'#' | b'/' => {
                if c.is_ascii_alphabetic() {
                    while i < b.len() && b[i].is_ascii_alphabetic() {
                        i += 1
                    }
                }
                if b.get(i).is_some_and(|x| matches!(x, b'+' | b'-')) {
                    i += 1
                }
                if b.get(i) == Some(&b'#') {
                    i += 1
                }
                if b.get(i) == Some(&b'[') {
                    let mut depth = 1;
                    i += 1;
                    while i < b.len() && depth > 0 {
                        match b[i] {
                            b'[' => depth += 1,
                            b']' => depth -= 1,
                            _ => {}
                        }
                        i += 1
                    }
                } else {
                    while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                        i += 1
                    }
                }
            }
            _ => continue,
        }
        result.push(&line[start..i])
    }
    result
}
fn key(t: &str) -> String {
    let address = t
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .count()
        .max(1);
    let prefix = t[..address].to_ascii_uppercase();
    if matches!(prefix.as_str(), "G" | "M") {
        if let Ok(n) = t[address..].parse::<u32>() {
            return format!("{prefix}{n}");
        }
        return t.to_ascii_uppercase();
    }
    prefix
}
pub fn describe(line: &str, model: Model) -> Vec<(String, &'static str)> {
    let mill = matches!(model, Model::Mdc | Model::Mdi);
    let lathe = !mill && model != Model::Unselected;
    let words = tokens(line);
    let keys = words.iter().map(|t| key(t)).collect::<Vec<_>>();
    let has = |list: &[&str]| keys.iter().any(|k| list.contains(&k.as_str()));
    words
        .iter()
        .zip(&keys)
        .map(|(raw, k)| {
            let turn = format!("T{k}");
            let name = match k.as_str() {
                _ if lathe && DICT.contains_key(turn.as_str()) => turn.as_str(),
                "G90" | "G91" | "G92" | "G94" | "G95" | "G98" | "G99" | "G73" | "G74" | "G43"
                | "G44" | "G49"
                    if !mill =>
                {
                    "?"
                }
                "R" if has(&["G2", "G3"]) => "Rarc",
                "R" if mill && has(&["G81", "G82", "G83", "G84", "G73"]) => "Rcycle",
                "Q" if mill && has(&["G83", "G73"]) => "Qstep",
                "P" if has(&["M98", "G65"]) => "Pcall",
                "P" if has(&["G4", "G82"]) => "Ptime",
                _ => k.as_str(),
            };
            (raw.to_string(), label(name))
        })
        .collect()
}
#[test]
fn commands() {
    for row in DICT.values() {
        assert_eq!(row.len(), 6)
    }
    let items = describe("N5g01X-2.5Y#3Z[1+#4](M30) F200;G0", Model::Mdi);
    assert_eq!(items.len(), 6);
    assert_eq!(items[1].1, label("G1"));
    assert_eq!(items[4].0, "Z[1+#4]");
    assert_eq!(describe("G90", Model::Tdc)[0].1, label("TG90"));
    assert_eq!(describe("G90", Model::Mdc)[0].1, label("G90"));
    assert_eq!(describe("M1234", Model::Mdc)[0].1, label("?"));
    assert_eq!(describe("G83Q3", Model::Mdc)[1].1, label("Qstep"));
}
