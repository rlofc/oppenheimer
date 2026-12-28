use std::cell::RefCell;
use std::time::SystemTime;

use chrono::{DateTime, Utc};

use crate::config;
use ratatui::{
    prelude::*,
    widgets::{ListItem, ListState},
};

pub fn wrapping_presets(o: textwrap::Options) -> textwrap::Options {
    o.break_words(false)
        .word_splitter(textwrap::WordSplitter::NoHyphenation)
}

#[derive(Clone, Default)]
pub struct BoardItem {
    pub text: String,
    pub done: bool,
    pub board: Option<usize>,
    pub id: String,
    pub content: String,
    pub created_at: Option<DateTime<Utc>>,
    pub modified_at: Option<DateTime<Utc>>,
    pub closed_at: Option<DateTime<Utc>>,
    /// The agent that claimed the task. Only the `claim` command sets it.
    pub claimed: Option<String>,
    /// Has a change that isn't in the task file yet. A save writes only such
    /// tasks, so it never undoes changes made to the other files.
    pub dirty: bool,
    /// The task file's modification time when it was last read. `None` while
    /// that's too recent to tell a later edit apart.
    pub read_at_mtime: Option<SystemTime>,
}

impl BoardItem {
    pub fn new(text: &str) -> Self {
        let now = Some(Utc::now());
        Self {
            text: text.to_owned(),
            done: false,
            board: None,
            id: String::new(),
            content: String::new(),
            created_at: now,
            modified_at: now,
            closed_at: None,
            claimed: None,
            dirty: false,
            read_at_mtime: None,
        }
    }
    pub fn touch(&mut self) {
        self.modified_at = Some(Utc::now());
        self.dirty = true;
    }
    /// For a change that isn't an edit, so `modified_at` stays as it is.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }
    pub fn toggle(&mut self) {
        self.done = !self.done;
        self.closed_at = if self.done { Some(Utc::now()) } else { None };
        self.touch();
    }
    pub fn styled_text(
        &'_ self,
        index: usize,
        number_width: usize,
        column_width: usize,
        is_dimmable: bool,
        is_highlighted: bool,
        styles: &config::Styles,
    ) -> Text<'_> {
        let mut text = Text::default();
        text.push_line(self.header_line(index, number_width, column_width, styles));
        // Swap the background span by span. Set on the whole line, it would
        // lose to the spans' own.
        let bg = |normal: Color| {
            if is_highlighted {
                styles.highlight_bg
            } else {
                normal
            }
        };

        let (s, o) = textwrap::unfill(&self.text);
        let wrapped_text = textwrap::wrap(&s, wrapping_presets(o.width(column_width - 1)));
        for line_text in wrapped_text.iter() {
            let mut line = Line::default();
            if self.board.is_some() {
                line += "▍".fg(styles.fringe_on.fg).bg(bg(styles.fringe_on.bg));
            } else {
                line += "▍".fg(styles.fringe_off.fg).bg(bg(styles.fringe_off.bg));
            }
            let line_string = line_text.to_string();
            let mut action = String::new();
            let mut in_hash = false;

            for ch in line_string.chars() {
                if ch == '#' {
                    if !in_hash {
                        line += action.clone().fg(styles.item.fg).bg(bg(styles.item.bg));
                        action.clear();
                        in_hash = true;
                    }
                    line += "#"
                        .fg(styles.tag_hashsign.fg)
                        .bg(bg(styles.tag_hashsign.bg));
                } else if ch.is_whitespace() {
                    action.push(ch);
                    if in_hash {
                        line += action.clone().fg(styles.tag.fg).bg(bg(styles.tag.bg));
                        action.clear();
                        in_hash = false;
                    }
                } else {
                    action.push(ch);
                }
            }
            if !action.is_empty() {
                if in_hash {
                    line += action.clone().fg(styles.tag.fg).bg(bg(styles.tag.bg));
                } else {
                    line += action.clone().fg(styles.item.fg).bg(bg(styles.item.bg));
                }
            }
            let line = if self.done {
                line.dim().crossed_out()
            } else {
                line
            };
            let line = if is_highlighted { line.bold() } else { line };
            text.push_line(line);
        }
        text.extend([""]);

        if index > 0 && is_dimmable {
            text.dim()
        } else {
            text
        }
    }

    pub fn row_count(&self, column_width: usize) -> usize {
        let (s, o) = textwrap::unfill(&self.text);
        let title_rows = textwrap::wrap(&s, wrapping_presets(o.width(column_width - 1))).len();
        let header_rows = 1;
        let blank_rows = 1;
        header_rows + title_rows + blank_rows
    }

    /// All that the header line can show, even what didn't fit on screen, so
    /// that a search finds a task by id or claim too.
    pub fn searchable_text(&self) -> String {
        let mut text = self.text.clone();
        if !self.id.is_empty() {
            text.push_str(&format!(" [{}]", self.id));
        }
        if self.claimed.is_some() {
            text.push_str(" [CLAIMED]");
        }
        if let Some(created_at) = self.created_at {
            text.push_str(&format!(" [{}]", created_at.format("%Y-%m-%d %H:%M")));
        }
        text
    }

    pub fn matches(&self, lowercase_term: &str) -> bool {
        self.searchable_text()
            .to_lowercase()
            .contains(lowercase_term)
    }

    /// A part shows only if it fits whole. One that doesn't fit doesn't stop a
    /// shorter one after it.
    fn header_line(
        &self,
        index: usize,
        number_width: usize,
        column_width: usize,
        styles: &config::Styles,
    ) -> Line<'static> {
        let max_width = column_width;
        let mut line = Line::default();
        let mut used = 0usize;

        let try_fit = |line: &mut Line<'static>, used: &mut usize, span: Span<'static>| {
            let sep = if *used == 0 { 0 } else { 1 };
            let width = span.content.chars().count();
            if *used + sep + width > max_width {
                return;
            }
            if *used > 0 {
                *line += Span::raw(" ");
            }
            *line += span;
            *used += sep + width;
        };

        try_fit(
            &mut line,
            &mut used,
            format!("[#{:0width$}]", index + 1, width = number_width).fg(styles.tag_hashsign.fg),
        );
        if !self.id.is_empty() {
            try_fit(
                &mut line,
                &mut used,
                format!("[{}]", self.id).fg(styles.tag_hashsign.fg),
            );
        }
        if self.claimed.is_some() {
            try_fit(
                &mut line,
                &mut used,
                "[CLAIMED]".to_string().fg(Color::Red).bold(),
            );
        }
        if let Some(created_at) = self.created_at {
            try_fit(
                &mut line,
                &mut used,
                format!("[{}]", created_at.format("%Y-%m-%d %H:%M")).fg(styles.tag_hashsign.fg),
            );
        }

        line
    }

    pub fn render(
        &'_ self,
        index: usize,
        number_width: usize,
        column_width: usize,
        is_dimmable: bool,
        is_highlighted: bool,
        styles: &config::Styles,
    ) -> ListItem<'_> {
        ListItem::new(self.styled_text(
            index,
            number_width,
            column_width,
            is_dimmable,
            is_highlighted,
            styles,
        ))
    }
}

#[derive(Default, Clone)]
pub struct BoardList {
    pub name: String,
    pub items: Vec<BoardItem>,
    pub state: RefCell<ListState>,
    pub selected_item_index: Option<usize>,
    pub width: u16,
    pub _color: Color,
}

impl BoardList {
    /// Returns `(undone, total)`.
    pub fn progress(&self) -> (usize, usize) {
        (
            self.items.iter().filter(|item| !item.done).count(),
            self.items.len(),
        )
    }

    pub fn select_previous(&mut self) {
        if let Some(selected_item_index) = self.selected_item_index {
            if selected_item_index > 0 {
                self.selected_item_index = Some((selected_item_index - 1).max(0))
            }
        }
        self.set_selection();
    }

    pub fn select_next(&mut self) {
        if let Some(selected_item_index) = self.selected_item_index {
            if selected_item_index < self.items.len() - 1 {
                self.selected_item_index = Some(selected_item_index + 1)
            }
        }
        self.set_selection();
    }

    pub fn set_selection_index(&mut self, index: usize) {
        self.selected_item_index = if self.items.is_empty() {
            None
        } else {
            Some(index.min(self.items.len().saturating_sub(1)))
        };
    }

    pub fn set_selection(&mut self) {
        if !self.items.is_empty() {
            if let Some(selected_item_index) = self.selected_item_index {
                self.state.borrow_mut().select(Some(selected_item_index))
            } else {
                self.selected_item_index = Some(0);
                self.state.borrow_mut().select(Some(0));
            }
        }
    }

    pub fn clear_selection(&mut self) {
        self.selected_item_index = None;
        self.state.borrow_mut().select(None);
    }

    #[allow(dead_code)]
    pub fn get_selected_item_text(&self) -> Option<&str> {
        if !self.items.is_empty() {
            if let Some(selected_item_index) = self.selected_item_index {
                return Some(&self.items[selected_item_index].text);
            }
        }
        None
    }

    pub(crate) fn current_item(&self) -> Option<&BoardItem> {
        if !self.items.is_empty() {
            if let Some(selected_item_index) = self.selected_item_index {
                return Some(&self.items[selected_item_index]);
            }
        }
        None
    }
    pub(crate) fn current_item_mut(&mut self) -> Option<&mut BoardItem> {
        if !self.items.is_empty() {
            if let Some(selected_item_index) = self.selected_item_index {
                return Some(&mut self.items[selected_item_index]);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn test_select_previous() {
        let mut board_list = BoardList {
            name: String::from("Test Board"),
            items: vec![BoardItem::new("Item 1"), BoardItem::new("Item 2")],
            state: RefCell::new(ListState::default()),
            selected_item_index: Some(1),
            width: 10,
            _color: Color::default(),
        };

        board_list.select_previous();
        assert_eq!(board_list.selected_item_index, Some(0));
    }

    #[test]
    fn test_select_next() {
        let mut board_list = BoardList {
            name: String::from("Test Board"),
            items: vec![BoardItem::new("Item 1"), BoardItem::new("Item 2")],
            state: RefCell::new(ListState::default()),
            selected_item_index: Some(0),
            width: 10,
            _color: Color::default(),
        };

        board_list.select_next();
        assert_eq!(board_list.selected_item_index, Some(1));
    }

    #[test]
    fn test_set_selection() {
        let mut board_list = BoardList {
            name: String::from("Test Board"),
            items: vec![BoardItem::new("Item 1"), BoardItem::new("Item 2")],
            state: RefCell::new(ListState::default()),
            selected_item_index: None,
            width: 10,
            _color: Color::default(),
        };

        board_list.set_selection();
        assert_eq!(board_list.selected_item_index, Some(0));
    }

    #[test]
    fn test_get_selected_item_text() {
        let board_list = BoardList {
            name: String::from("Test Board"),
            items: vec![BoardItem::new("Item 1"), BoardItem::new("Item 2")],
            state: RefCell::new(ListState::default()),
            selected_item_index: Some(1),
            width: 10,
            _color: Color::default(),
        };

        assert_eq!(board_list.get_selected_item_text(), Some("Item 2"));
    }

    #[test]
    fn test_current_item() {
        let board_list = BoardList {
            name: String::from("Test Board"),
            items: vec![BoardItem::new("Item 1"), BoardItem::new("Item 2")],
            state: RefCell::new(ListState::default()),
            selected_item_index: Some(1),
            width: 10,
            _color: Color::default(),
        };

        assert_eq!(
            board_list.current_item().map(|item| &item.text),
            Some(&"Item 2".to_string())
        );
    }

    #[test]
    fn test_current_item_mut() {
        let mut board_list = BoardList {
            name: String::from("Test Board"),
            items: vec![BoardItem::new("Item 1"), BoardItem::new("Item 2")],
            state: RefCell::new(ListState::default()),
            selected_item_index: Some(1),
            width: 10,
            _color: Color::default(),
        };

        if let Some(item) = board_list.current_item_mut() {
            item.text = String::from("Updated Item");
        }

        assert_eq!(board_list.items[1].text, "Updated Item");
    }
}
