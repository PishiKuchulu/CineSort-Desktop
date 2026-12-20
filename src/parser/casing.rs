use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TitleCaseMode {
    Smart,
    AsInFilename,
}

impl Default for TitleCaseMode {
    fn default() -> Self {
        Self::Smart
    }
}

static SMALL_WORDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "a", "an", "the", "and", "but", "or", "nor", "for", "of", "in", "on", "at", "to", "by",
        "vs",
    ]
    .into_iter()
    .collect()
});

static ROMAN_REGEX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(X{0,3})(IX|IV|V?I{0,3})$").unwrap());

pub fn apply(title: &str, mode: TitleCaseMode) -> String {
    if mode == TitleCaseMode::AsInFilename || title.trim().is_empty() {
        return title.to_string();
    }
    let words: Vec<&str> = title.split(' ').collect();
    let whole_lower = title == title.to_lowercase() && title.chars().any(|c| c.is_alphabetic());
    let count = words.len();
    words
        .into_iter()
        .enumerate()
        .map(|(index, word)| smart_word(word, index, count, whole_lower))
        .collect::<Vec<_>>()
        .join(" ")
}

fn smart_word(word: &str, index: usize, count: usize, whole_lower: bool) -> String {
    if word.is_empty() {
        return String::new();
    }
    let lower = word.to_lowercase();
    if roman_value(word).is_some() {
        return word.to_uppercase();
    }
    if has_internal_capital(word) || is_all_caps(word) {
        return word.to_string();
    }
    if index > 0 && index + 1 < count && SMALL_WORDS.contains(lower.as_str()) {
        return lower;
    }
    if whole_lower {
        return word
            .split('-')
            .map(capitalize_first)
            .collect::<Vec<_>>()
            .join("-");
    }
    word.to_string()
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn has_internal_capital(word: &str) -> bool {
    word.chars().skip(1).any(|c| c.is_uppercase())
}

fn is_all_caps(word: &str) -> bool {
    let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() > 1 && letters.iter().all(|c| c.is_uppercase())
}

fn roman_value(word: &str) -> Option<i32> {
    if !(2..=6).contains(&word.len()) {
        return None;
    }
    let upper = word.to_uppercase();
    if !upper.chars().all(|c| matches!(c, 'I' | 'V' | 'X')) {
        return None;
    }
    let caps = ROMAN_REGEX.captures(&upper)?;
    let tens = caps.get(1)?.as_str().len() as i32 * 10;
    let ones_str = caps.get(2)?.as_str();
    let ones = match ones_str {
        "IX" => 9,
        "IV" => 4,
        "" => 0,
        other => {
            let mut v = 0;
            let rest = if let Some(stripped) = other.strip_prefix('V') {
                v += 5;
                stripped
            } else {
                other
            };
            v + rest.len() as i32
        }
    };
    let val = tens + ones;
    if (2..=39).contains(&val) {
        Some(val)
    } else {
        None
    }
}
