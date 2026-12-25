//! Search view (FR-023…FR-027). Results update as the user types: every edit starts a new
//! query with a higher generation, and results of older generations are dropped (the worker
//! also cancels them, research.md R-08).

use tolocha_core::search::Scope;

use crate::input::{Action, Direction};

/// Focus targets, top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchFocus {
    Field,
    /// The "Toda la lista" / "Este grupo" toggle.
    Scope,
    /// A result, by position in the result list.
    Result(usize),
}

/// What the app must do after an action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchEffect {
    None,
    /// Refresh the view.
    Changed,
    /// Run this query on the search worker, cancelling the previous one.
    Query {
        generation: u64,
        query: String,
        scope: Scope,
    },
    /// Play the channel at this snapshot index; zapping then follows its group.
    Play(u32),
    /// Open the menu of the result at this position of the list, which is this channel.
    ContextMenu {
        row: usize,
        channel: u32,
    },
    Close,
}

#[derive(Debug, Clone)]
pub struct SearchView {
    query: String,
    scope: Scope,
    /// The group the user was browsing when the search opened ("Este grupo").
    group: Option<u32>,
    results: Vec<u32>,
    focused: SearchFocus,
    generation: u64,
    /// Generation of the last results received.
    answered: u64,
}

impl SearchView {
    /// Opens the search with the field focused. `group` enables the "Este grupo" scope.
    pub fn open(group: Option<u32>) -> Self {
        Self {
            query: String::new(),
            scope: Scope::All,
            group,
            results: Vec::new(),
            focused: SearchFocus::Field,
            generation: 0,
            answered: 0,
        }
    }

    pub fn query(&self) -> &str {
        &self.query
    }
    pub fn scope(&self) -> Scope {
        self.scope
    }
    pub fn group(&self) -> Option<u32> {
        self.group
    }
    pub fn can_scope_to_group(&self) -> bool {
        self.group.is_some()
    }
    pub fn results(&self) -> &[u32] {
        &self.results
    }
    pub fn focused(&self) -> SearchFocus {
        self.focused
    }
    pub fn text_focused(&self) -> bool {
        self.focused == SearchFocus::Field
    }

    /// A query is running and its results have not arrived.
    pub fn searching(&self) -> bool {
        self.has_query() && self.answered < self.generation
    }

    /// Show "Sin resultados".
    pub fn no_results(&self) -> bool {
        self.has_query() && !self.searching() && self.results.is_empty()
    }

    fn has_query(&self) -> bool {
        !self.query.trim().is_empty()
    }

    pub fn focus(&mut self, focus: SearchFocus) {
        self.focused = match focus {
            SearchFocus::Result(i) if i >= self.results.len() => self.focused,
            other => other,
        };
    }

    /// The text changed.
    pub fn set_query(&mut self, query: impl Into<String>) -> SearchEffect {
        self.query = query.into();
        self.run()
    }

    fn run(&mut self) -> SearchEffect {
        self.generation += 1;
        if !self.has_query() {
            self.answered = self.generation;
            self.results.clear();
            self.clamp_focus();
            return SearchEffect::Changed;
        }
        SearchEffect::Query {
            generation: self.generation,
            query: self.query.clone(),
            scope: self.scope,
        }
    }

    /// Results of a query. Returns `false` (and ignores them) when they are stale.
    pub fn results_arrived(&mut self, generation: u64, results: Vec<u32>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.answered = generation;
        self.results = results;
        self.clamp_focus();
        true
    }

    fn clamp_focus(&mut self) {
        if let SearchFocus::Result(i) = self.focused {
            self.focused = match self.results.len() {
                0 => SearchFocus::Field,
                n => SearchFocus::Result(i.min(n - 1)),
            };
        }
    }

    pub fn set_scope(&mut self, scope: Scope) -> SearchEffect {
        let scope = match (scope, self.group) {
            (Scope::Group(_), Some(group)) => Scope::Group(group),
            (Scope::Group(_), None) => return SearchEffect::None,
            (Scope::All, _) => Scope::All,
        };
        if scope == self.scope {
            return SearchEffect::None;
        }
        self.scope = scope;
        self.run()
    }

    fn toggle_scope(&mut self) -> SearchEffect {
        match (self.scope, self.group) {
            (Scope::All, Some(group)) => self.set_scope(Scope::Group(group)),
            (Scope::Group(_), _) => self.set_scope(Scope::All),
            (Scope::All, None) => SearchEffect::None,
        }
    }

    /// Pointer or touch activation of a result.
    pub fn select_result(&mut self, index: usize) -> SearchEffect {
        match self.results.get(index) {
            Some(&channel) => {
                self.focused = SearchFocus::Result(index);
                SearchEffect::Play(channel)
            }
            None => SearchEffect::None,
        }
    }

    /// Right click, long press or the button of a result.
    pub fn context_menu_at(&mut self, index: usize) -> SearchEffect {
        match self.results.get(index) {
            Some(&channel) => {
                self.focused = SearchFocus::Result(index);
                SearchEffect::ContextMenu {
                    row: index,
                    channel,
                }
            }
            None => SearchEffect::None,
        }
    }

    pub fn apply(&mut self, action: Action) -> SearchEffect {
        match action {
            Action::Back => SearchEffect::Close,
            Action::MoveFocus(dir) => self.move_focus(dir),
            Action::ContextMenu => match self.focused {
                SearchFocus::Result(i) => self.context_menu_at(i),
                _ => SearchEffect::None,
            },
            Action::Activate => match self.focused {
                SearchFocus::Field if !self.results.is_empty() => {
                    self.focused = SearchFocus::Result(0);
                    SearchEffect::Changed
                }
                SearchFocus::Field => SearchEffect::None,
                SearchFocus::Scope => self.toggle_scope(),
                SearchFocus::Result(i) => self.select_result(i),
            },
            _ => SearchEffect::None,
        }
    }

    fn move_focus(&mut self, dir: Direction) -> SearchEffect {
        use SearchFocus as F;
        let next = match (self.focused, dir) {
            (F::Field, Direction::Down | Direction::Next) => F::Scope,
            (F::Scope, Direction::Up | Direction::Previous) => F::Field,
            (F::Scope, Direction::Left) => {
                return if self.scope == Scope::All {
                    SearchEffect::None
                } else {
                    self.set_scope(Scope::All)
                };
            }
            (F::Scope, Direction::Right) => {
                return match self.group {
                    Some(group) if self.scope == Scope::All => self.set_scope(Scope::Group(group)),
                    _ => SearchEffect::None,
                };
            }
            (F::Scope, Direction::Down | Direction::Next) if !self.results.is_empty() => {
                F::Result(0)
            }
            (F::Result(0), Direction::Up | Direction::Previous) => F::Scope,
            (F::Result(i), Direction::Up | Direction::Previous) => F::Result(i - 1),
            (F::Result(i), Direction::Down | Direction::Next) if i + 1 < self.results.len() => {
                F::Result(i + 1)
            }
            _ => return SearchEffect::None,
        };
        self.focused = next;
        SearchEffect::Changed
    }
}
