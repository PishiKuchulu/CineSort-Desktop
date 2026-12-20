use super::*;
use casing::TitleCaseMode;
use std::collections::HashSet;

fn parser() -> AnchorMediaNameParser {
    AnchorMediaNameParser::new(2026, HashSet::new(), TitleCaseMode::Smart)
}

fn assert_movie(file_name: &str, expected_title: &str, expected_year: Option<i32>, expected_conf: Confidence) {
    let res = parser().parse(file_name, &PathContext::none());
    match res {
        ParseResult::Movie {
            title,
            year,
            confidence,
            ..
        } => {
            assert_eq!(title, expected_title, "title for {file_name}");
            assert_eq!(year, expected_year, "year for {file_name}");
            assert_eq!(confidence, expected_conf, "confidence for {file_name}");
        }
        other => panic!("expected Movie for {file_name}, got {other:?}"),
    }
}

fn assert_episode(
    file_name: &str,
    expected_series: &str,
    expected_season: i32,
    expected_eps: &[i32],
    year_hint: Option<i32>,
    ctx: &PathContext,
    expected_conf: Confidence,
    expected_from_folder: bool,
) {
    let res = parser().parse(file_name, ctx);
    match res {
        ParseResult::Episode {
            series_title,
            series_year_hint,
            season,
            episodes,
            from_folder_context,
            confidence,
            ..
        } => {
            assert_eq!(series_title, expected_series, "series title for {file_name}");
            assert_eq!(season, expected_season, "season for {file_name}");
            assert_eq!(episodes, expected_eps, "episodes for {file_name}");
            assert_eq!(series_year_hint, year_hint, "year hint for {file_name}");
            assert_eq!(confidence, expected_conf, "confidence for {file_name}");
            assert_eq!(from_folder_context, expected_from_folder, "from_folder for {file_name}");
        }
        other => panic!("expected Episode for {file_name}, got {other:?}"),
    }
}

#[test]
fn corpus_movies() {
    assert_movie("Fall.2.Deadpoint.2026.1080p.10bit.WEB-DL.x265.PSA.Farsi.Sub.Film2Media.mkv", "Fall 2 Deadpoint", Some(2026), Confidence::High);
    assert_movie("Spider-Man.Brand.New.Day.2026.1080p.10bit.WEB-DL.6CH.x265.PSA.Farsi.Sub.Film2Media (1).mkv", "Spider-Man Brand New Day", Some(2026), Confidence::High);
    assert_movie("The.Rivals.of.Amziah.King.2025.1080p.10bit.WEB-DL.6CH.x265.PSA.Farsi.Sub.Film2Media.mkv", "The Rivals of Amziah King", Some(2025), Confidence::High);
    assert_movie("The.Weight.2026.1080p.SCREENER.WEB-DL.Farsi.Dubbed.Film2Media.mkv", "The Weight", Some(2026), Confidence::High);
    assert_movie("Just.Play.Dead.2026.10bit.1080p.x265.WEB-DL.6CH.PSA.Farsi.Sub.Film2Media.mkv", "Just Play Dead", Some(2026), Confidence::High);
    assert_movie("Mutiny.2026.1080p.WEB-DL.x265.6CH.Pahe.Farsi.Sub.Film2Media.mkv", "Mutiny", Some(2026), Confidence::High);
    assert_movie("Evolution.2001.720p.BluRay.10bit.x265.Farsi.Sub.Film2Media.mkv", "Evolution", Some(2001), Confidence::High);
    assert_movie("Mortal.Kombat.II.2026.1080p.10bit.WEB-DL.6CH.x265.PSA.Farsi.Sub.Film2Media.mkv", "Mortal Kombat II", Some(2026), Confidence::High);
    assert_movie("2012.2009.1080p.BluRay.x264-GROUP.mkv", "2012", Some(2009), Confidence::High);
    assert_movie("Blade.Runner.2049.2017.2160p.UHD.BluRay.x265.mkv", "Blade Runner 2049", Some(2017), Confidence::High);
    assert_movie("1917.2019.1080p.WEB-DL.DDP5.1.H.264-NTb.mkv", "1917", Some(2019), Confidence::High);
    assert_movie("2012.1080p.BluRay.mkv", "2012", None, Confidence::Medium);
    assert_movie("Charlotte's.Web.1080p.WEB-DL.mkv", "Charlotte's Web", None, Confidence::Medium);
    assert_movie("Dune.Part.Two.2024.2160p.UHD.BluRay.x265.10bit.HDR.DDP5.1.mkv", "Dune Part Two", Some(2024), Confidence::High);
    assert_movie("Top.Gun.Maverick.2022.IMAX.1080p.WEB-DL.mkv", "Top Gun Maverick", Some(2022), Confidence::High);
    assert_movie("[Site.com] Some.Movie.2020.720p.BluRay.mkv", "Some Movie", Some(2020), Confidence::High);
    assert_movie("www.Example.com - Some Movie (2018) 1080p.mp4", "Some Movie", Some(2018), Confidence::High);
    assert_movie("Movie Title (2019) 1080p BluRay.mkv", "Movie Title", Some(2019), Confidence::High);
}

#[test]
fn corpus_episodes() {
    let none = PathContext::none();
    assert_episode("Dexter.Resurrection.S02E01.1080p.10bit.WEB-DL.6CH.x265.PSA.Farsi.Sub.Film2Media.mkv", "Dexter Resurrection", 2, &[1], None, &none, Confidence::High, false);
    assert_episode("Gangs.Of.London.S01E01.1080p.6CH.Pahe.Farsi.Sub.Film2Media.mkv", "Gangs of London", 1, &[1], None, &none, Confidence::High, false);
    assert_episode("A.Bona.Fide.Killer.S01E01.1080p.WEB-DL.Farsi.Sub.Film2Media.mkv", "A Bona Fide Killer", 1, &[1], None, &none, Confidence::High, false);
    assert_episode("The.Agency.2024.S01E01.10bit.x265.1080p.WEBRip.6CH.PSA.Farsi.Sub.Film2Media.mkv", "The Agency", 1, &[1], Some(2024), &none, Confidence::High, false);
    assert_episode("3.Body.Problem.S01E01.1080p.10bit.WEBRip.6CH.x265.PSA.Farsi.Sub.Film2Media.mkv", "3 Body Problem", 1, &[1], None, &none, Confidence::High, false);
    assert_episode("The.Gentlemen.S02E03.1080p.10bit.WEB-DL.6CH.x265.PSA.Farsi.Sub.Film2Media.mkv", "The Gentlemen", 2, &[3], None, &none, Confidence::High, false);
    assert_episode("show.name.s03e10.720p.hdtv.x264-lol.mkv", "Show Name", 3, &[10], None, &none, Confidence::High, false);
    assert_episode("Show.Name.1x05.HDTV.XviD-GRP.mkv", "Show Name", 1, &[5], None, &none, Confidence::High, false);
    assert_episode("Show.Name.S01E01E02.1080p.WEB-DL.mkv", "Show Name", 1, &[1, 2], None, &none, Confidence::High, false);
    assert_episode("The.Office.US.S02E03.720p.WEB-DL.mkv", "The Office US", 2, &[3], None, &none, Confidence::High, false);
    assert_episode("S.W.A.T.2017.S01E01.1080p.WEB-DL.mkv", "S.W.A.T", 1, &[1], Some(2017), &none, Confidence::High, false);
    assert_episode("Dexter.Resurrection.S02E01.1080p.دوبله.فارسی.mkv", "Dexter Resurrection", 2, &[1], None, &none, Confidence::High, false);
}

#[test]
fn corpus_unrecognized_and_folder_context() {
    let res = parser().parse("random_clip.mkv", &PathContext::none());
    assert!(matches!(res, ParseResult::Unrecognized { .. }));
    assert_eq!(res.confidence(), Confidence::Low);

    assert_episode(
        "E01.mkv",
        "Squid Game",
        1,
        &[1],
        None,
        &PathContext {
            ancestors: vec!["Season 1".into(), "Squid Game".into()],
            source_root_name: None,
        },
        Confidence::Medium,
        true,
    );
    assert_episode(
        "01.mkv",
        "Squid Game",
        1,
        &[1],
        None,
        &PathContext {
            ancestors: vec!["Squid.Game.S01.1080p.WEB-DL".into()],
            source_root_name: None,
        },
        Confidence::Medium,
        true,
    );
    assert_episode(
        "02.mkv",
        "Squid Game",
        2,
        &[2],
        None,
        &PathContext {
            ancestors: vec!["فصل ۲".into(), "Squid Game".into()],
            source_root_name: None,
        },
        Confidence::Medium,
        true,
    );
}

#[test]
fn parser_never_panics_on_garbage() {
    let p = parser();
    let long_a = "a".repeat(500) + ".mkv";
    let long_x = "x".repeat(10_000);
    let samples = [
        "",
        ".mkv",
        "...",
        "(((",
        "S.mkv",
        "E.mkv",
        "9999.mkv",
        "فیلم.mkv",
        &long_a,
        "S99E999.mkv",
        "....2020....mkv",
        &long_x,
    ];
    let ctx = PathContext {
        ancestors: vec!["Season 2".into(), "Some Show".into()],
        source_root_name: Some("Root".into()),
    };
    for s in samples {
        let _ = p.parse(s, &PathContext::none());
        let _ = p.parse(s, &ctx);
    }
}

#[test]
fn normalized_key_ignores_case_and_punctuation() {
    assert_eq!(
        normalized_key::series_key("The.Gentlemen"),
        normalized_key::series_key("the gentlemen")
    );
    assert_eq!("thegentlemen", normalized_key::series_key("The Gentlemen"));
    assert_eq!(
        normalized_key::of("فيلم ۱۲۳"),
        normalized_key::of("فیلم 123")
    );
}
