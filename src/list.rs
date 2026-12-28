use std::cell::RefCell;
use std::collections::HashSet;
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
    /// The last status line an agent posted. The task file doesn't have it.
    pub status: Option<String>,
    /// Picked to be acted on together with the list's other marked tasks.
    pub marked: bool,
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
            status: None,
            marked: false,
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

        let fringe = if self.marked {
            &styles.fringe_marked
        } else if self.board.is_some() {
            &styles.fringe_on
        } else {
            &styles.fringe_off
        };

        let (s, o) = textwrap::unfill(&self.text);
        let wrapped_text = textwrap::wrap(&s, wrapping_presets(o.width(column_width - 1)));
        for line_text in wrapped_text.iter() {
            let mut line = Line::default();
            line += "▍".fg(fringe.fg).bg(bg(fringe.bg));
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
                // Strike the spans, not the line: a line's style fills its row.
                for span in &mut line.spans {
                    span.style = span.style.crossed_out();
                }
                line.dim()
            } else {
                line
            };
            let line = if is_highlighted { line.bold() } else { line };
            text.push_line(line);
        }
        if let Some(status) = self.visible_status() {
            text.extend(status_rows(status, column_width, styles));
        }
        text.extend([""]);

        if index > 0 && is_dimmable {
            text.dim()
        } else {
            text
        }
    }

    pub fn visible_status(&self) -> Option<&str> {
        self.status.as_deref().filter(|_| !self.done)
    }

    pub fn row_count(&self, column_width: usize) -> usize {
        let (s, o) = textwrap::unfill(&self.text);
        let title_rows = textwrap::wrap(&s, wrapping_presets(o.width(column_width - 1))).len();
        let status_rows = self
            .visible_status()
            .map_or(0, |status| wrap_status(status, column_width).len());
        let header_rows = 1;
        let blank_rows = 1;
        header_rows + title_rows + status_rows + blank_rows
    }

    /// All that the header line can show, even what didn't fit on screen, so
    /// that a search finds a task by id, claim or status too.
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
        if let Some(status) = self.visible_status() {
            text.push(' ');
            text.push_str(status);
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
            let width = span.width();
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
        let glyphs: Vec<Span<'static>> = styles
            .tag_glyphs
            .iter()
            .filter(|tag_glyph| tag_glyph.matches(&self.text))
            .map(|tag_glyph| tag_glyph.glyph.clone().fg(styles.tag.fg))
            .collect();
        if let Some(created_at) = self.created_at {
            let date =
                format!("[{}]", created_at.format("%Y-%m-%d %H:%M")).fg(styles.tag_hashsign.fg);
            // Leave the date out rather than the glyphs that follow it.
            let glyphs_width: usize = glyphs.iter().map(|glyph| 1 + glyph.width()).sum();
            if used + 1 + date.width() + glyphs_width <= max_width {
                try_fit(&mut line, &mut used, date);
            }
        }
        for glyph in glyphs {
            try_fit(&mut line, &mut used, glyph);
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

/// Lines the status up with the title text, which starts after the fringe.
const STATUS_INDENT: &str = " ";

fn wrap_status(status: &str, column_width: usize) -> Vec<std::borrow::Cow<'_, str>> {
    let width = column_width
        .saturating_sub(STATUS_INDENT.chars().count())
        .max(1);
    textwrap::wrap(status, textwrap::Options::new(width).break_words(true))
}

/// Stays bright on a dimmed trailing item, so a status is seen at a glance.
fn status_rows(status: &str, column_width: usize, styles: &config::Styles) -> Vec<Line<'static>> {
    let bright = |part: String| part.fg(Color::LightCyan).bg(styles.item.bg).not_dim();
    wrap_status(status, column_width)
        .into_iter()
        .map(|text| {
            Line::from(vec![
                bright(STATUS_INDENT.to_string()),
                bright(text.into_owned()),
            ])
        })
        .collect()
}

#[derive(Default, Clone)]
pub struct BoardList {
    pub name: String,
    pub items: Vec<BoardItem>,
    pub state: RefCell<ListState>,
    pub selected_item_index: Option<usize>,
    pub width: u16,
    pub _color: Color,
    /// How many tasks are above the divider. `None` until it's placed, which
    /// keeps it under the last task.
    pub divider: Option<usize>,
    /// The divider's anchor as last read from or written to board.toml.
    pub synced_divider_anchor: Option<String>,
    pub has_unsaved_divider: bool,
}

impl BoardList {
    /// Returns `(undone, total)`.
    pub fn progress(&self) -> (usize, usize) {
        (
            self.items.iter().filter(|item| !item.done).count(),
            self.items.len(),
        )
    }

    pub fn is_above_divider(&self, index: usize) -> bool {
        self.divider.is_none_or(|divider| index < divider)
    }

    /// Between the two tasks around the divider, `above_divider` picks the
    /// item's side. Anywhere else its index does.
    pub fn insert_item(&mut self, index: usize, item: BoardItem, above_divider: bool) {
        self.items.insert(index, item);
        if let Some(divider) = &mut self.divider {
            if index < *divider || (index == *divider && above_divider) {
                *divider += 1;
            }
        }
    }

    pub fn remove_item(&mut self, index: usize) -> BoardItem {
        if let Some(divider) = &mut self.divider {
            if index < *divider {
                *divider -= 1;
            }
        }
        self.items.remove(index)
    }

    /// The id of the task right above the divider, empty when it's on top.
    /// `None` until it's placed.
    pub fn divider_anchor(&self) -> Option<&str> {
        let tasks_above = self.divider?;
        Some(
            tasks_above
                .checked_sub(1)
                .map_or("", |last| &self.items[last].id),
        )
    }

    /// Puts the divider where the fewest tasks end up on the wrong side. This
    /// list can be in another order than the one the ids were read from.
    pub fn place_divider_between(&mut self, ids_above: &[String], ids_below: &[String]) {
        let ids_above: HashSet<&String> = ids_above.iter().collect();
        let ids_below: HashSet<&String> = ids_below.iter().collect();
        let (mut score, mut best_score, mut divider) = (0, 0, 0);
        for (index, item) in self.items.iter().enumerate() {
            if ids_above.contains(&item.id) {
                score += 1;
            } else if ids_below.contains(&item.id) {
                score -= 1;
            }
            if score > best_score {
                (best_score, divider) = (score, index + 1);
            }
        }
        self.divider = Some(divider);
    }

    pub fn marked_indices(&self) -> Vec<usize> {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.marked)
            .map(|(index, _)| index)
            .collect()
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
        };

        if let Some(item) = board_list.current_item_mut() {
            item.text = String::from("Updated Item");
        }

        assert_eq!(board_list.items[1].text, "Updated Item");
    }

    fn row_texts(item: &BoardItem, column_width: usize) -> Vec<String> {
        item.styled_text(0, 1, column_width, false, false, &config::Styles::default())
            .lines
            .iter()
            .map(|line| line.to_string())
            .collect()
    }

    #[test]
    fn an_open_task_shows_its_status_under_the_title() {
        let mut item = BoardItem::new("Fix login");
        item.status = Some("running tests".to_string());

        let rows = row_texts(&item, 30);

        assert_eq!(rows[1..], ["▍Fix login", " running tests", ""]);
        assert_eq!(item.row_count(30), rows.len());
    }

    #[test]
    fn a_done_task_hides_its_status() {
        let mut item = BoardItem::new("Fix login");
        item.status = Some("running tests".to_string());
        item.done = true;

        let rows = row_texts(&item, 30);

        assert_eq!(rows[1..], ["▍Fix login", ""]);
        assert_eq!(item.row_count(30), rows.len());
    }

    #[test]
    fn a_long_status_wraps_onto_more_rows() {
        let mut item = BoardItem::new("Fix login");
        item.status = Some("running the whole integration suite".to_string());

        let rows = row_texts(&item, 20);

        assert_eq!(
            rows[2..rows.len() - 1],
            [" running the whole", " integration suite"]
        );
        assert_eq!(item.row_count(20), rows.len());
    }

    #[test]
    fn search_matches_the_shown_status() {
        let mut item = BoardItem::new("Fix login");
        item.status = Some("blocked: need API key".to_string());
        assert!(item.searchable_text().contains("blocked"));

        item.done = true;
        assert!(!item.searchable_text().contains("blocked"));
    }

    #[test]
    fn a_done_task_is_struck_through_only_along_its_text() {
        let mut item = BoardItem::new("Fix login #bug");
        item.done = true;
        let header_and_two_title_rows = Rect::new(0, 0, 12, 3);
        let mut buffer = Buffer::empty(header_and_two_title_rows);

        item.styled_text(0, 1, 12, false, false, &config::Styles::default())
            .render(header_and_two_title_rows, &mut buffer);

        let struck: String = buffer
            .content
            .iter()
            .filter(|cell| cell.modifier.contains(Modifier::CROSSED_OUT))
            .map(|cell| cell.symbol())
            .collect();
        assert_eq!(struck, "▍Fix login▍#bug");
    }

    #[test]
    fn marking_a_task_changes_only_its_fringe_color() {
        let styles = config::Styles::default();
        let unmarked = BoardItem::new("Fix login #urgent");
        let mut marked = unmarked.clone();
        marked.marked = true;

        let mut expected = unmarked.styled_text(0, 1, 30, false, false, &styles);
        expected.lines[1].spans[0].style.fg = Some(styles.fringe_marked.fg);

        assert_eq!(
            marked.styled_text(0, 1, 30, false, false, &styles),
            expected
        );
        assert_ne!(styles.fringe_marked.fg, styles.fringe_on.fg);
        assert_ne!(styles.fringe_marked.fg, styles.fringe_off.fg);
    }

    fn header_of(title: &str, claimed: bool, column_width: usize) -> String {
        let mut item = BoardItem::new(title);
        item.id = "marbek42".to_string();
        item.created_at = "2026-12-26T12:00:00Z".parse().ok();
        item.claimed = claimed.then(|| "claude".to_string());
        row_texts(&item, column_width)[0].clone()
    }

    #[test]
    fn tag_glyphs_end_the_header_in_config_order() {
        assert_eq!(
            header_of("Login fails #critical #bug", true, 50),
            "[#1] [marbek42] [CLAIMED] [2026-12-26 12:00] \u{f188} \u{f071}"
        );
        assert_eq!(
            header_of("Login fails #critical", false, 50),
            "[#1] [marbek42] [2026-12-26 12:00] \u{f071}"
        );
        assert_eq!(
            header_of("Login page #feature", false, 50),
            "[#1] [marbek42] [2026-12-26 12:00]"
        );
    }

    #[test]
    fn a_narrow_header_drops_the_date_before_a_tag_glyph() {
        let without_glyph = "[#1] [marbek42] [2026-12-26 12:00]";
        let width = without_glyph.len();

        assert_eq!(header_of("Login page", false, width), without_glyph);
        assert_eq!(
            header_of("Login fails #bug", false, width),
            "[#1] [marbek42] \u{f188}"
        );
    }

    #[test]
    fn a_status_stays_bright_on_a_dimmed_item() {
        let mut item = BoardItem::new("Fix login");
        item.status = Some("running tests".to_string());

        let text = item.styled_text(1, 1, 30, true, false, &config::Styles::default());
        let status_span = &text.lines[2].spans[1];

        assert_eq!(status_span.style.fg, Some(Color::LightCyan));
        assert!(status_span.style.sub_modifier.contains(Modifier::DIM));
    }
}
