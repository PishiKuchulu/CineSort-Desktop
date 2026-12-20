use crate::parser::normalized_key;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

pub const MOVIE_ROOT: &str = "Movie";
pub const SERIES_ROOT: &str = "Tv series";
const MAX_BYTES: usize = 240;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NamingOptions {
    pub movie_add_year: bool,
    pub movie_add_genres: bool,
    pub movie_add_rating: bool,
    pub series_add_year: bool,
    pub series_add_genres: bool,
    pub series_add_rating: bool,
    pub max_genres: usize,
    pub fill_missing_year: bool,
}

impl Default for NamingOptions {
    fn default() -> Self {
        Self {
            movie_add_year: true,
            movie_add_genres: false,
            movie_add_rating: false,
            series_add_year: false,
            series_add_genres: false,
            series_add_rating: false,
            max_genres: 4,
            fill_missing_year: true,
        }
    }
}

static WHITESPACE_RUN: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());
static RATING_REGEX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s\d{1,2}\.\d$").unwrap());
static GENRES_REGEX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s\([A-Za-z][^()]*\)$").unwrap());
static YEAR_REGEX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s\((19|20)\d{2}\)$").unwrap());

fn is_invisible_format(c: char) -> bool {
    matches!(
        c,
        '\u{200B}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{061C}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// Spec section 7.4 sanitization (strips Windows-illegal & invisible bidi chars, keeps ZWNJ/ZWJ).
pub fn sanitize(raw: &str) -> String {
    let mut sb = String::with_capacity(raw.len());
    for c in raw.chars() {
        if is_invisible_format(c) || c.is_control() {
            continue;
        }
        match c {
            ':' => sb.push_str(" -"),
            '/' => sb.push('-'),
            '\\' | '*' | '?' | '"' | '<' | '>' | '|' => {}
            _ => sb.push(c),
        }
    }
    let squashed = WHITESPACE_RUN.replace_all(&sb, " ");
    let trimmed = squashed.trim().trim_end_matches(['.', ' ']);
    trimmed.nfc().collect()
}

pub fn limit_folder_name(
    title: &str,
    year_part: &str,
    genres_part: &str,
    rating_part: &str,
) -> String {
    let assemble = |t: &str, g: &str, r: &str| sanitize(&format!("{t}{year_part}{g}{r}"));
    let full = assemble(title, genres_part, rating_part);
    if full.len() <= MAX_BYTES {
        return full;
    }
    let no_genres = assemble(title, "", rating_part);
    if no_genres.len() <= MAX_BYTES {
        return no_genres;
    }
    let bare = assemble(title, "", "");
    if bare.len() <= MAX_BYTES {
        return bare;
    }
    let mut truncated = title.to_string();
    while !truncated.is_empty() && assemble(&truncated, "", "").len() > MAX_BYTES {
        if let Some(cut) = truncated.rfind(' ') {
            if cut > 0 {
                truncated.truncate(cut);
                continue;
            }
        }
        truncated.pop();
    }
    assemble(&truncated, "", "")
}

pub fn format_rating(rating: f64) -> String {
    format!("{rating:.1}")
}

pub fn season_folder_name(season: i32) -> String {
    if (0..=99).contains(&season) {
        format!("S{season:02}")
    } else {
        format!("S{season}")
    }
}

pub fn movie_folder_name(
    title: &str,
    year: Option<i32>,
    genres: &[String],
    rating: Option<f64>,
    options: &NamingOptions,
) -> String {
    let year_part = if options.movie_add_year {
        year.map(|y| format!(" ({y})")).unwrap_or_default()
    } else {
        String::new()
    };
    let genres_part = if options.movie_add_genres && !genres.is_empty() {
        let max_g = options.max_genres.clamp(1, 6);
        format!(
            " ({})",
            genres.iter().take(max_g).cloned().collect::<Vec<_>>().join(", ")
        )
    } else {
        String::new()
    };
    let rating_part = if options.movie_add_rating {
        rating
            .map(|r| format!(" {}", format_rating(r)))
            .unwrap_or_default()
    } else {
        String::new()
    };
    limit_folder_name(&sanitize(title), &year_part, &genres_part, &rating_part)
}

pub fn series_folder_name(
    title: &str,
    year: Option<i32>,
    genres: &[String],
    rating: Option<f64>,
    options: &NamingOptions,
) -> String {
    let year_part = if options.series_add_year {
        year.map(|y| format!(" ({y})")).unwrap_or_default()
    } else {
        String::new()
    };
    let genres_part = if options.series_add_genres && !genres.is_empty() {
        let max_g = options.max_genres.clamp(1, 6);
        format!(
            " ({})",
            genres.iter().take(max_g).cloned().collect::<Vec<_>>().join(", ")
        )
    } else {
        String::new()
    };
    let rating_part = if options.series_add_rating {
        rating
            .map(|r| format!(" {}", format_rating(r)))
            .unwrap_or_default()
    } else {
        String::new()
    };
    limit_folder_name(&sanitize(title), &year_part, &genres_part, &rating_part)
}

pub fn strip_decoration(folder_name: &str) -> String {
    let out = RATING_REGEX.replace(folder_name, "");
    let out = GENRES_REGEX.replace(&out, "");
    let out = YEAR_REGEX.replace(&out, "");
    out.trim().to_string()
}

pub fn existing_folder_key(folder_name: &str) -> String {
    normalized_key::of(&strip_decoration(folder_name))
}

pub fn existing_folder_matches(folder_name: &str, title_key: &str) -> bool {
    existing_folder_key(folder_name) == title_key
}
