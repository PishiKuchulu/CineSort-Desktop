use unicode_normalization::UnicodeNormalization;

/// Normalized key for grouping and matching (spec section 6.5):
/// lowercase, NFKD, strip combining marks (Mn), fold Arabic/Persian variants,
/// keep only Unicode letters/digits.
pub fn of(title: &str) -> String {
    let lowered = title.to_lowercase();
    lowered
        .nfkd()
        .filter(|&c| !is_combining_mark(c))
        .map(fold_char)
        .filter(|c| c.is_alphanumeric())
        .collect()
}

pub fn fold_char(c: char) -> char {
    match c {
        'ي' => 'ی', // Arabic Yeh -> Persian Yeh
        'ك' => 'ک', // Arabic Kaf -> Persian Kaf
        'ة' => 'ه', // Teh Marbuta -> Heh
        'ؤ' => 'و',
        'إ' | 'أ' => 'ا',
        '۰'..='۹' => char::from_u32('0' as u32 + (c as u32 - '۰' as u32)).unwrap_or(c),
        '٠'..='٩' => char::from_u32('0' as u32 + (c as u32 - '٠' as u32)).unwrap_or(c),
        _ => c,
    }
}

pub fn fold_digits(value: &str) -> String {
    value.chars().map(fold_char).collect()
}

pub fn movie_key(title: &str, year: Option<i32>) -> String {
    match year {
        Some(y) => format!("{}{}", of(title), y),
        None => of(title),
    }
}

pub fn series_key(title: &str) -> String {
    of(title)
}

pub fn is_combining_mark(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x05BF
            | 0x05C1..=0x05C2
            | 0x05C4..=0x05C5
            | 0x05C7
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06DC
            | 0x06DF..=0x06E4
            | 0x06E7..=0x06E8
            | 0x06EA..=0x06ED
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE20..=0xFE2F
    )
}
