#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::search::Scope;
use tolocha_ui::controllers::search::{SearchEffect, SearchFocus, SearchView};
use tolocha_ui::input::{Action, Direction};

fn mv(dir: Direction) -> Action {
    Action::MoveFocus(dir)
}

#[test]
fn opens_with_the_field_focused_and_whole_list_scope() {
    let s = SearchView::open(Some(3));
    assert_eq!(s.focused(), SearchFocus::Field);
    assert!(s.text_focused());
    assert_eq!(s.scope(), Scope::All);
    assert!(s.can_scope_to_group());
    assert!(!SearchView::open(None).can_scope_to_group());
}

#[test]
fn each_keystroke_starts_a_new_query_and_stale_results_are_dropped() {
    let mut s = SearchView::open(None);
    let SearchEffect::Query { generation: g1, .. } = s.set_query("tele") else {
        panic!()
    };
    let SearchEffect::Query {
        generation: g2,
        query,
        scope,
    } = s.set_query("telem")
    else {
        panic!()
    };
    assert!(g2 > g1);
    assert_eq!((query.as_str(), scope), ("telem", Scope::All));
    assert!(s.searching());
    assert!(!s.results_arrived(g1, vec![1, 2]), "stale");
    assert!(s.results().is_empty());
    assert!(s.results_arrived(g2, vec![4]));
    assert_eq!(s.results(), [4]);
    assert!(!s.searching());
}

#[test]
fn empty_query_clears_without_searching() {
    let mut s = SearchView::open(None);
    s.set_query("a");
    assert_eq!(s.set_query("  "), SearchEffect::Changed);
    assert!(s.results().is_empty());
    assert!(!s.searching());
    assert!(!s.no_results(), "no message for an empty query");
}

#[test]
fn no_results_is_reported_after_a_query() {
    let mut s = SearchView::open(None);
    let SearchEffect::Query { generation, .. } = s.set_query("zzzz") else {
        panic!()
    };
    s.results_arrived(generation, vec![]);
    assert!(s.no_results());
}

#[test]
fn scope_toggle_reruns_the_query() {
    let mut s = SearchView::open(Some(2));
    s.set_query("tele");
    s.apply(mv(Direction::Down));
    assert_eq!(s.focused(), SearchFocus::Scope);
    let effect = s.apply(mv(Direction::Right));
    assert!(
        matches!(
            effect,
            SearchEffect::Query {
                scope: Scope::Group(2),
                ..
            }
        ),
        "{effect:?}"
    );
    assert!(matches!(
        s.apply(Action::Activate),
        SearchEffect::Query {
            scope: Scope::All,
            ..
        }
    ));
}

#[test]
fn no_group_scope_without_a_current_group() {
    let mut s = SearchView::open(None);
    s.set_query("tele");
    s.apply(mv(Direction::Down));
    assert_eq!(s.apply(mv(Direction::Right)), SearchEffect::None);
    assert_eq!(s.scope(), Scope::All);
}

#[test]
fn results_are_navigable_and_activation_plays() {
    let mut s = SearchView::open(None);
    let SearchEffect::Query { generation, .. } = s.set_query("tele") else {
        panic!()
    };
    s.results_arrived(generation, vec![10, 11, 12]);
    // Down from the field goes to the scope row, then to the results.
    s.apply(mv(Direction::Down));
    s.apply(mv(Direction::Down));
    assert_eq!(s.focused(), SearchFocus::Result(0));
    s.apply(mv(Direction::Down));
    s.apply(mv(Direction::Down));
    assert_eq!(
        s.apply(mv(Direction::Down)),
        SearchEffect::None,
        "stops at the end"
    );
    assert_eq!(s.apply(Action::Activate), SearchEffect::Play(12));
    assert_eq!(s.select_result(1), SearchEffect::Play(11));
    assert_eq!(s.select_result(7), SearchEffect::None);
    for _ in 0..3 {
        s.apply(mv(Direction::Up));
    }
    s.apply(mv(Direction::Up));
    assert_eq!(s.focused(), SearchFocus::Field);
}

#[test]
fn enter_in_the_field_jumps_to_the_first_result_and_back_closes() {
    let mut s = SearchView::open(None);
    let SearchEffect::Query { generation, .. } = s.set_query("tele") else {
        panic!()
    };
    s.results_arrived(generation, vec![5]);
    assert_eq!(s.apply(Action::Activate), SearchEffect::Changed);
    assert_eq!(s.focused(), SearchFocus::Result(0));
    assert_eq!(s.apply(Action::Back), SearchEffect::Close);
}

#[test]
fn new_results_keep_focus_in_range() {
    let mut s = SearchView::open(None);
    let SearchEffect::Query { generation, .. } = s.set_query("tele") else {
        panic!()
    };
    s.results_arrived(generation, vec![1, 2, 3]);
    s.focus(SearchFocus::Result(2));
    let SearchEffect::Query { generation, .. } = s.set_query("telem") else {
        panic!()
    };
    s.results_arrived(generation, vec![1]);
    assert_eq!(s.focused(), SearchFocus::Result(0));
    let SearchEffect::Query { generation, .. } = s.set_query("telemx") else {
        panic!()
    };
    s.results_arrived(generation, vec![]);
    assert_eq!(s.focused(), SearchFocus::Field);
}

#[test]
fn a_result_has_its_menu() {
    let mut s = SearchView::open(None);
    s.set_query("a");
    s.results_arrived(1, vec![7, 9]);
    assert_eq!(s.apply(Action::ContextMenu), SearchEffect::None);
    s.focus(SearchFocus::Result(1));
    let menu = SearchEffect::ContextMenu { row: 1, channel: 9 };
    assert_eq!(s.apply(Action::ContextMenu), menu);
    s.focus(SearchFocus::Result(0));
    assert_eq!(s.context_menu_at(1), menu);
    assert_eq!(s.focused(), SearchFocus::Result(1));
    assert_eq!(s.context_menu_at(5), SearchEffect::None);
}
