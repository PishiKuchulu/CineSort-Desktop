use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashSet;

pub static RESOLUTION_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^\d{3,4}[pi]$").unwrap());

pub static RESOLUTION_WORDS: Lazy<HashSet<&'static str>> =
    Lazy::new(|| ["4k", "8k", "uhd"].into_iter().collect());

pub static SOURCE: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "bluray", "blu-ray", "bdrip", "brrip", "bdremux", "remux", "web", "web-dl", "webdl",
        "webrip", "web-rip", "hdtv", "pdtv", "dvdrip", "dvdscr", "scr", "screener", "hdrip",
        "cam", "camrip", "ts", "telesync", "tc", "hdts", "vodrip", "amzn", "nf", "dsnp", "hmax",
        "atvp",
    ]
    .into_iter()
    .collect()
});

pub static CODEC: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "x264", "x265", "h264", "h265", "hevc", "avc", "xvid", "divx", "av1", "10bit", "8bit",
        "hdr", "hdr10", "hdr10+", "dv",
    ]
    .into_iter()
    .collect()
});

pub static AUDIO: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "aac", "ac3", "eac3", "ddp", "dd5", "dts", "truehd", "atmos", "flac", "6ch", "2ch", "5.1",
        "7.1",
    ]
    .into_iter()
    .collect()
});

pub static LANGUAGE: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "farsi", "persian", "dubbed", "dub", "sub", "subbed", "multi", "dual", "hardsub",
        "softsub",
    ]
    .into_iter()
    .collect()
});

pub static MISC: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "proper", "repack", "extended", "unrated", "uncut", "remastered", "imax", "internal",
        "limited",
    ]
    .into_iter()
    .collect()
});

pub static ALL: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut set = HashSet::new();
    set.extend(SOURCE.iter().copied());
    set.extend(CODEC.iter().copied());
    set.extend(AUDIO.iter().copied());
    set.extend(LANGUAGE.iter().copied());
    set.extend(MISC.iter().copied());
    set.extend(RESOLUTION_WORDS.iter().copied());
    set
});

pub fn is_resolution(token: &str) -> bool {
    let t = token.to_lowercase();
    RESOLUTION_REGEX.is_match(&t) || RESOLUTION_WORDS.contains(t.as_str())
}

pub fn is_year_guard_noise(token: &str) -> bool {
    let t = token.to_lowercase();
    is_resolution(&t) || matches_vocab(&t, &SOURCE) || matches_vocab(&t, &CODEC)
}

pub fn is_noise(token: &str, extra: &HashSet<String>) -> bool {
    let t = token.to_lowercase();
    is_resolution(&t) || matches_vocab(&t, &ALL) || extra.contains(&t)
}

fn matches_vocab(token_lower: &str, vocab: &HashSet<&'static str>) -> bool {
    if vocab.contains(token_lower) {
        return true;
    }
    if let Some((head, _)) = token_lower.split_once('-') {
        return vocab.contains(head);
    }
    false
}
