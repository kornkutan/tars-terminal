// SPDX-License-Identifier: GPL-3.0-or-later

use std::time::Duration;

use gpui::{App, Context, KeyBinding, KeyDownEvent, Window};
use terminal::{Point, Range, Search};

use super::TerminalView;

const DEBOUNCE: Duration = Duration::from_millis(150);

gpui::actions!(search, [ToggleSearch]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("cmd-f", ToggleSearch, Some("Terminal"))]);
}

/// Scrollback search state. Lives on the view, so every pane searches on its own.
pub struct SearchState {
    pub query: String,
    pub matches: Vec<Range>,
    pub active: Option<usize>,
    pub settled: bool,
    generation: u64,
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            query: String::new(),
            matches: Vec::new(),
            active: None,
            settled: true,
            generation: 0,
        }
    }
}

impl SearchState {
    fn bump(&mut self) {
        self.generation += 1;
        self.settled = false;
    }
}

impl TerminalView {
    pub(crate) fn toggle_search(
        &mut self,
        _: &ToggleSearch,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search.is_some() {
            return;
        }
        self.search = Some(SearchState::default());
        cx.notify();
    }

    pub(crate) fn open_search_with(&mut self, query: String, cx: &mut Context<Self>) {
        let state = self.search.get_or_insert_with(SearchState::default);
        if state.query == query {
            return;
        }
        state.query = query;
        state.bump();
        self.schedule_search(cx);
        cx.notify();
    }

    pub(crate) fn close_search(&mut self, cx: &mut Context<Self>) {
        if self.search.take().is_none() {
            return;
        }
        self.search_task = None;
        cx.notify();
    }

    /// Consumes a keystroke while the search bar is open. Returns true when the
    /// key belonged to the search and must not reach the shell.
    pub(crate) fn search_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if self.search.is_none() {
            return false;
        }
        let keystroke = &event.keystroke;
        if keystroke.modifiers.platform {
            return false;
        }
        if keystroke.modifiers.control {
            // Unbound ctrl keys would otherwise reach the shell while the bar is up.
            return true;
        }
        if keystroke.modifiers.platform || keystroke.modifiers.control {
            return false;
        }
        if event.prefer_character_input && keystroke.key_char.is_some() {
            // The text comes back through the input handler, which routes it to
            // the query already. Swallow the key so the shell never sees it.
            return true;
        }
        match keystroke.key.as_str() {
            "escape" => {
                self.close_search(cx);
                true
            }
            "enter" => {
                self.move_active(!keystroke.modifiers.shift, cx);
                true
            }
            "backspace" => {
                self.pop_query_char(cx);
                true
            }
            "space" => {
                self.push_query_text(" ", cx);
                true
            }
            _ => match keystroke.key_char.as_deref() {
                Some(text) if !text.is_empty() && !text.chars().any(char::is_control) => {
                    self.push_query_text(text, cx);
                    true
                }
                _ => false,
            },
        }
    }

    pub(crate) fn push_query_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(state) = self.search.as_mut() else {
            return;
        };
        state.query.push_str(text);
        state.bump();
        self.schedule_search(cx);
        cx.notify();
    }

    fn pop_query_char(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.search.as_mut() else {
            return;
        };
        if state.query.pop().is_none() {
            return;
        }
        state.bump();
        self.schedule_search(cx);
        cx.notify();
    }

    fn move_active(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(state) = self.search.as_mut() else {
            return;
        };
        let total = state.matches.len();
        if total == 0 {
            return;
        }
        let index = match state.active {
            Some(index) if forward => (index + 1) % total,
            Some(index) => (index + total - 1) % total,
            None if forward => 0,
            None => total - 1,
        };
        state.active = Some(index);
        self.scroll_active_into_view(cx);
        cx.notify();
    }

    /// Queues one search 150 ms after the last query change. A new query drops
    /// the task, which cancels the timer and any search still running for it.
    fn schedule_search(&mut self, cx: &mut Context<Self>) {
        let Some(terminal) = self.terminal.clone() else {
            return;
        };
        let Some(state) = self.search.as_ref() else {
            return;
        };
        let query = state.query.clone();
        let generation = state.generation;
        let searcher = pattern_for(&query).and_then(|pattern| Search::new(&pattern));
        self.search_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let matches = match searcher {
                Some(searcher) => {
                    terminal
                        .update(cx, |terminal, cx| terminal.find_matches(searcher, cx))
                        .await
                }
                None => Vec::new(),
            };
            this.update(cx, |view, cx| {
                view.apply_search_results(generation, &query, matches, cx)
            })
            .ok();
        }));
    }

    fn apply_search_results(
        &mut self,
        generation: u64,
        query: &str,
        matches: Vec<Range>,
        cx: &mut Context<Self>,
    ) {
        let cursor = self
            .terminal
            .as_ref()
            .map(|terminal| terminal.read(cx).last_content.cursor.point);
        let Some(state) = self.search.as_mut() else {
            return;
        };
        if state.generation != generation || state.query != query {
            return;
        }
        state.active = nearest_match(&matches, cursor);
        state.matches = matches;
        state.settled = true;
        let active = state.active;
        let total = state.matches.len();
        self.scroll_active_into_view(cx);
        if std::env::var("TARS_DEBUG").is_ok() {
            eprintln!(
                "[debug] search {query:?} {total} matches, active {}",
                active.map_or(0, |index| index + 1)
            );
        }
        cx.notify();
    }

    fn scroll_active_into_view(&mut self, cx: &mut Context<Self>) {
        let Some(terminal) = self.terminal.clone() else {
            return;
        };
        let Some(state) = self.search.as_ref() else {
            return;
        };
        let Some(range) = state
            .active
            .and_then(|index| state.matches.get(index))
            .copied()
        else {
            return;
        };
        let (rows, offset) = {
            let terminal = terminal.read(cx);
            (
                terminal.last_content.screen_lines as i32,
                terminal.last_content.display_offset as i32,
            )
        };
        if rows == 0 {
            return;
        }
        // Keep one row of context when the viewport is tall enough for it.
        let margin = i32::from(rows > 4);
        let row = range.start().line + offset;
        let up = margin - row;
        let down = row - (rows - 1 - margin);
        terminal.update(cx, |terminal, _| {
            if up > 0 {
                terminal.scroll_up_by(up as usize);
            } else if down > 0 {
                terminal.scroll_down_by(down as usize);
            }
        });
    }

    /// Match ranges that overlap the viewport, flagged with the active one.
    pub(crate) fn search_highlights(
        &self,
        display_offset: usize,
        rows: usize,
    ) -> impl Iterator<Item = (Range, bool)> + '_ {
        let state = self.search.as_ref();
        let active = state.and_then(|state| state.active);
        let offset = display_offset as i32;
        let rows = rows as i32;
        state
            .into_iter()
            .flat_map(|state| state.matches.iter().enumerate())
            .filter(move |(_, range)| {
                range.end().line + offset >= 0 && range.start().line + offset < rows
            })
            .map(move |(index, range)| (*range, active == Some(index)))
    }
}

fn nearest_match(matches: &[Range], cursor: Option<Point>) -> Option<usize> {
    let cursor = cursor?;
    if matches.is_empty() {
        return None;
    }
    Some(
        matches
            .iter()
            .enumerate()
            .find(|(_, range)| range.end() >= cursor)
            .map(|(index, _)| index)
            .unwrap_or(matches.len() - 1),
    )
}

/// The query is literal text, so every regex character in it is escaped. The
/// engine turns the pattern case insensitive unless it has an uppercase letter.
fn pattern_for(query: &str) -> Option<String> {
    if query.is_empty() {
        return None;
    }
    let mut pattern = String::with_capacity(query.len() + 4);
    for ch in query.chars() {
        if ch.is_ascii() && !ch.is_ascii_alphanumeric() && ch != '_' {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    Some(pattern)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(start: (i32, usize), end: (i32, usize)) -> Range {
        Range::new(Point::new(start.0, start.1), Point::new(end.0, end.1))
    }

    #[test]
    fn test_nearest_match_picks_the_first_range_at_or_after_the_cursor() {
        let matches = [
            range((0, 0), (0, 3)),
            range((5, 2), (5, 6)),
            range((9, 0), (9, 1)),
        ];

        assert_eq!(nearest_match(&matches, Some(Point::new(0, 1))), Some(0));
        assert_eq!(nearest_match(&matches, Some(Point::new(1, 0))), Some(1));
        assert_eq!(nearest_match(&matches, Some(Point::new(5, 6))), Some(1));
        assert_eq!(nearest_match(&matches, Some(Point::new(5, 7))), Some(2));
        assert_eq!(nearest_match(&matches, Some(Point::new(40, 0))), Some(2));
    }

    #[test]
    fn test_nearest_match_needs_a_cursor_and_a_match() {
        let matches = [range((0, 0), (0, 3))];

        assert_eq!(nearest_match(&matches, None), None);
        assert_eq!(nearest_match(&[], Some(Point::new(0, 0))), None);
    }

    #[test]
    fn test_pattern_for_escapes_regex_metacharacters() {
        assert_eq!(pattern_for(""), None);
        assert_eq!(pattern_for("abc_123").as_deref(), Some("abc_123"));
        assert_eq!(pattern_for("a.c").as_deref(), Some("a\\.c"));
        assert_eq!(pattern_for("1+1=2").as_deref(), Some("1\\+1\\=2"));
        assert_eq!(pattern_for("a|b").as_deref(), Some("a\\|b"));
        assert_eq!(pattern_for("[x]").as_deref(), Some("\\[x\\]"));
        assert_eq!(pattern_for("(a)").as_deref(), Some("\\(a\\)"));
        assert_eq!(pattern_for("^$").as_deref(), Some("\\^\\$"));
    }

    #[test]
    fn test_pattern_for_output_compiles_as_a_search() {
        for query in [
            ".", "*", "+", "?", "(", ")", "[", "]", "{", "}", "^", "$", "|", "\\", "a.b*c", "1+1",
            "a b", "foo_bar", "-x",
        ] {
            let pattern = pattern_for(query).expect("a non-empty query gives a pattern");
            assert!(
                Search::new(&pattern).is_some(),
                "{query:?} produced the invalid pattern {pattern:?}"
            );
        }
    }
}
