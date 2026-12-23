//! Specification 005: which guide channel belongs to each channel of the playlist
//! (research.md R-59; data-model.md `links`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::guide::GuideChannel;
use tolocha_core::guide::matching::{MatchKind, Matcher};

fn guide(id: &str, names: &[&str]) -> GuideChannel {
    GuideChannel {
        id: id.into(),
        names: names.iter().map(|n| (*n).to_owned()).collect(),
    }
}

#[test]
fn exact_id_then_any_case_then_a_name_that_is_unique() {
    let channels = [
        guide("La1.es", &["La 1"]),
        guide("la1.ES", &["Otra"]),
        guide("Dos.es", &["La 2"]),
        guide("cine.a", &["Cine Total"]),
        guide("cine.b", &["Cine Total"]),
        guide("sport", &["Deportes", "Teledeporte"]),
    ];
    let playlist = [
        (Some("la1.ES"), "whatever"),
        (Some("DOS.ES"), "whatever"),
        (None, "Teledeporte HD"),
        (Some("unknown"), "Dépörtes FHD"),
        (None, "Cine Total"),
        (None, "Nada"),
    ];
    let mut matcher = Matcher::new(playlist.iter().copied());
    matcher.channels(&channels);
    // The id of the programmes decides what is stored.
    assert_eq!(matcher.wanted("la1.ES"), Some(0));
    assert_eq!(matcher.wanted("Dos.es"), Some(1));
    assert_eq!(matcher.wanted("sport"), Some(2));
    assert_eq!(matcher.wanted("La1.es"), None);
    assert_eq!(matcher.wanted("cine.a"), None, "the name is not unique");
    assert_eq!(matcher.wanted("sport"), Some(2));
    let mut links = matcher.links();
    links.sort();
    assert_eq!(
        links,
        [
            (MatchKind::Id, "DOS.ES".to_owned(), 1),
            (MatchKind::Id, "la1.ES".to_owned(), 0),
            (MatchKind::Name, "deportes".to_owned(), 2),
            (MatchKind::Name, "teledeporte".to_owned(), 2),
        ]
    );
}

#[test]
fn programmes_of_an_undeclared_channel_match_by_id() {
    let mut matcher = Matcher::new([(Some("X.es"), "Equis")].into_iter());
    matcher.channels(&[]);
    assert_eq!(matcher.wanted("x.es"), Some(0));
    assert_eq!(matcher.wanted("y.es"), None);
    assert_eq!(matcher.links(), [(MatchKind::Id, "X.es".to_owned(), 0)]);
    assert_eq!(matcher.guide_ids(), ["x.es"]);
}
