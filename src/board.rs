use crate::{
    commands::*,
    config::{BoardConfig, Styles},
    list::*,
};

use std::ops::Range;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span, Text},
    widgets::{List, ListItem, ListState, Paragraph},
};

/// Tasks marked by going up or down with Shift held, from the row where
/// that began to the row it last reached.
#[derive(Clone)]
struct MarkRun {
    list: usize,
    start: usize,
    end: usize,
}

#[derive(Clone, Copy)]
enum Direction {
    Up,
    Down,
}

#[derive(Clone, Default)]
pub struct Board {
    pub lists: Vec<BoardList>,
    pub current_list: Option<usize>,
    pub filter: String,
    /// The search whose matches stay bold after Enter commits it.
    pub highlight: String,
    pub config: BoardConfig,
    pub column_title_areas: Vec<Rect>,
    pub column_item_areas: Vec<Rect>,
    pub editing_item_index: Option<usize>,
    pub show_dividers: bool,
    /// `show_dividers` as last read from or written to board.toml.
    pub synced_show_dividers: bool,
    mark_run: Option<MarkRun>,
}

impl Board {
    pub fn with_config(mut self, config: BoardConfig) -> Self {
        self.config = config;
        self
    }

    pub fn number_of_lists(&self) -> usize {
        self.lists.len()
    }
    pub fn move_down(&mut self) {
        if self.current_list.is_some() {
            self.lists[self.current_list.unwrap()].select_next()
        }
    }

    pub fn move_up(&mut self) {
        if self.current_list.is_some() {
            self.lists[self.current_list.unwrap()].select_previous()
        }
    }

    pub fn toggle_mark(&mut self) {
        let Some(item) = self
            .current_list_mut()
            .and_then(|list| list.current_item_mut())
        else {
            return;
        };
        item.marked = !item.marked;
        self.clear_marks_outside_current_list();
    }

    pub fn extend_marks_down(&mut self) {
        self.extend_marks(BoardList::select_next);
    }

    pub fn extend_marks_up(&mut self) {
        self.extend_marks(BoardList::select_previous);
    }

    /// Going back along a run of marks unmarks each task left behind.
    fn extend_marks(&mut self, step: fn(&mut BoardList)) {
        let Some(list_index) = self.current_list else {
            return;
        };
        let list = &mut self.lists[list_index];
        let start = list.selected_item_index;
        step(list);
        let Some(reached) = list.selected_item_index else {
            return;
        };
        let left = start.unwrap_or(reached);
        let run_start = self
            .mark_run
            .take()
            .filter(|run| run.list == list_index && run.end == left)
            .filter(|run| {
                let rows = run.start.min(left)..=run.start.max(left);
                let items = list.items.get(rows).unwrap_or_default();
                !items.is_empty() && items.iter().all(|item| item.marked)
            })
            .map_or(left, |run| run.start);
        let is_going_back = reached.abs_diff(run_start) < left.abs_diff(run_start);
        list.items[left].marked = !is_going_back;
        list.items[reached].marked = true;
        self.mark_run = Some(MarkRun {
            list: list_index,
            start: run_start,
            end: reached,
        });
        self.clear_marks_outside_current_list();
    }

    pub fn clear_marks_outside_current_list(&mut self) {
        let current_list = self.current_list;
        for (index, list) in self.lists.iter_mut().enumerate() {
            if Some(index) != current_list {
                list.items.iter_mut().for_each(|item| item.marked = false);
            }
        }
    }

    /// Returns whether anything was marked.
    pub fn clear_marks(&mut self) -> bool {
        let mut had_marks = false;
        for item in self.lists.iter_mut().flat_map(|list| &mut list.items) {
            had_marks |= std::mem::take(&mut item.marked);
        }
        had_marks
    }

    pub fn move_page_down(&mut self) {
        let target = self.index_a_page_down();
        self.select_in_current_list(target);
    }

    pub fn move_page_up(&mut self) {
        let target = self.index_a_page_up();
        self.select_in_current_list(target);
    }

    fn select_in_current_list(&mut self, index: Option<usize>) {
        if let Some(list) = self.current_list_mut() {
            if let Some(index) = index {
                list.set_selection_index(index);
            }
            list.set_selection();
        }
    }

    fn index_a_page_down(&self) -> Option<usize> {
        let list = self.current_list()?;
        let selected = list.selected_item_index?;
        let last = list.items.len().checked_sub(1)?;
        let page = self.tasks_in_a_page(list.items.iter().skip(selected + 1));
        Some((selected + page).min(last))
    }

    fn index_a_page_up(&self) -> Option<usize> {
        let list = self.current_list()?;
        let selected = list.selected_item_index?;
        let page = self.tasks_in_a_page(list.items.iter().take(selected).rev());
        Some(selected.saturating_sub(page))
    }

    /// How many of `items` fit in the current list's height, and at least one.
    fn tasks_in_a_page<'a>(&self, items: impl Iterator<Item = &'a BoardItem>) -> usize {
        // Keys can arrive before a list is first drawn, when it has no area.
        let drawn_area = self
            .current_list
            .and_then(|list| self.column_item_areas.get(list + 1))
            .filter(|area| area.width > 0);
        let Some(area) = drawn_area else {
            return 1;
        };
        let mut rows_left = area.height as usize;
        let fitting = items
            .map_while(|item| {
                rows_left = rows_left.checked_sub(item.row_count(area.width as usize))?;
                Some(())
            })
            .count();
        fitting.max(1)
    }

    pub fn move_right(&mut self) {
        if let Some(current) = self.current_list {
            if current < self.lists.len() - 1 {
                self.lists[current].state.borrow_mut().select(None);
                self.current_list = Some(current + 1);
                self.lists[current + 1].set_selection();
            }
        } else if !self.lists.is_empty() {
            self.current_list = Some(0);
        }
    }

    pub fn move_left(&mut self) {
        if let Some(current) = self.current_list {
            if current > 0 {
                self.lists[current].state.borrow_mut().select(None);
                self.current_list = Some(current.saturating_sub(1));
                self.lists[self.current_list.unwrap()].set_selection();
            }
        } else if !self.lists.is_empty() {
            self.current_list = Some(0);
        }
    }

    /// The indices of the tasks that pass the search filter.
    fn shown_items(&self, list: usize) -> Vec<usize> {
        let items = &self.lists[list].items;
        let filter = self.filter.to_lowercase();
        (0..items.len())
            .filter(|index| filter.is_empty() || items[*index].matches(&filter))
            .collect()
    }

    fn item_text(
        &self,
        list: usize,
        index: usize,
        number_width: usize,
        is_dimmable: bool,
        is_highlighted: bool,
    ) -> Text<'_> {
        let list = &self.lists[list];
        let mut text = list.items[index].styled_text(
            index,
            number_width,
            list.width as usize,
            is_dimmable,
            is_highlighted,
            &self.config.styles,
        );
        if self.show_dividers && !list.is_above_divider(index) {
            dim_all(&mut text);
        }
        text
    }

    /// perf: tasks outside `on_screen`, positions in `shown`, stay empty.
    /// Styling all 1,068 tasks of a board takes 40 ms a frame instead of 3.3.
    fn render_items(
        &'_ self,
        list: usize,
        shown: &[usize],
        on_screen: Range<usize>,
    ) -> Vec<ListItem<'_>> {
        let is_dimmable = {
            let dim_tailing_items = self.config.dim_tailing_items;
            let focused_list = self.current_list.unwrap_or(list + 1) == list;
            let current_item = self
                .current_list()
                .and_then(|l| l.selected_item_index)
                .unwrap_or(usize::MAX);

            let list_exception = true;

            move |index: usize| {
                !(focused_list && index == current_item || !dim_tailing_items || !list_exception)
            }
        };

        let highlight = self.highlight.to_lowercase();

        let max_index = if Some(list) == self.current_list {
            self.editing_item_index.unwrap_or(usize::MAX)
        } else {
            usize::MAX
        };
        let number_width = item_number_width(shown, &on_screen);
        shown
            .iter()
            .enumerate()
            .filter(|(_, index)| **index <= max_index)
            .map(|(position, &index)| {
                if !on_screen.contains(&position) {
                    return ListItem::new(Text::default());
                }
                let item = &self.lists[list].items[index];
                let is_highlighted = !highlight.is_empty() && item.matches(&highlight);
                ListItem::new(self.item_text(
                    list,
                    index,
                    number_width,
                    is_dimmable(position),
                    is_highlighted,
                ))
            })
            .collect()
    }

    /// Positions in `shown`. Copies ratatui's `List::get_items_bounds`, so that
    /// only the tasks on screen have to be styled.
    fn visible_item_bounds(
        &self,
        list: usize,
        shown: &[usize],
        column_width: usize,
        area_height: usize,
    ) -> Range<usize> {
        let board_list = &self.lists[list];
        if shown.is_empty() {
            return 0..0;
        }
        let height = |position: usize| board_list.items[shown[position]].row_count(column_width);
        let last_valid_index = shown.len() - 1;
        let state = board_list.state.borrow();
        let offset = state.offset().min(last_valid_index);

        let mut first_visible_index = offset;
        let mut last_visible_index = offset;
        let mut height_from_offset = 0usize;
        for index in offset..=last_valid_index {
            let height = height(index);
            if height_from_offset + height > area_height {
                break;
            }
            height_from_offset += height;
            last_visible_index += 1;
        }

        // ratatui adds `scroll_padding` here, which `render_list` leaves at 0.
        let index_to_display = state
            .selected()
            .map(|s| s.min(last_valid_index))
            .unwrap_or(offset);

        while index_to_display >= last_visible_index {
            height_from_offset = height_from_offset.saturating_add(height(last_visible_index));
            last_visible_index += 1;
            while height_from_offset > area_height {
                height_from_offset = height_from_offset.saturating_sub(height(first_visible_index));
                first_visible_index += 1;
            }
        }
        while index_to_display < first_visible_index {
            first_visible_index -= 1;
            height_from_offset = height_from_offset.saturating_add(height(first_visible_index));
            while height_from_offset > area_height {
                last_visible_index -= 1;
                height_from_offset = height_from_offset.saturating_sub(height(last_visible_index));
            }
        }

        first_visible_index..last_visible_index
    }

    /// `None` while dividers are hidden.
    fn shown_above_divider(&self, list: usize, shown: &[usize]) -> Option<usize> {
        let list = &self.lists[list];
        self.show_dividers
            .then(|| shown.partition_point(|index| list.is_above_divider(*index)))
    }

    /// The row for the divider: the empty one that ends the task above it, or
    /// the one under the list's title.
    fn divider_row(
        &self,
        list: usize,
        shown: &[usize],
        on_screen: &Range<usize>,
        items: &[ListItem],
        area: Rect,
    ) -> Option<u16> {
        let Some(last_above) = self.shown_above_divider(list, shown)?.checked_sub(1) else {
            return area.y.checked_sub(1).filter(|_| on_screen.start == 0);
        };
        let edited = self
            .editing_item_index
            .filter(|_| self.current_list == Some(list));
        let is_drawn_here = edited.is_none_or(|edited| last_above < edited);
        if !is_drawn_here || !on_screen.contains(&last_above) {
            return None;
        }
        let rows_above: usize = items[on_screen.start..=last_above]
            .iter()
            .map(ListItem::height)
            .sum();
        Some(area.y + rows_above as u16 - 1).filter(|row| *row < area.bottom())
    }

    fn draw_divider(&self, frame: &mut Frame, area: Rect, row: u16) {
        let style = Style::default().fg(self.config.styles.divider).not_dim();
        for column in area.left()..area.right() {
            if let Some(cell) = frame.buffer_mut().cell_mut((column, row)) {
                cell.set_symbol("─").set_style(style);
            }
        }
    }

    pub fn get_selection_bookmark(&self) -> SelectionBookmark {
        let list = self.current_list;
        let item = list.and_then(|l| self.lists[l].selected_item_index);

        SelectionBookmark { list, item }
    }

    pub fn get_current_selection_index(&self) -> usize {
        self.lists[self.current_list.unwrap()]
            .selected_item_index
            .unwrap_or(0)
    }

    /// As `(list, item)`, in the order that `n` goes through them.
    fn highlighted_positions(&self) -> Vec<(usize, usize)> {
        let highlight = self.highlight.to_lowercase();
        if highlight.is_empty() {
            return Vec::new();
        }
        self.lists
            .iter()
            .enumerate()
            .flat_map(|(list_index, list)| {
                list.items
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| item.matches(&highlight))
                    .map(move |(item_index, _)| (list_index, item_index))
            })
            .collect()
    }

    fn current_position(&self) -> (usize, usize) {
        match self.current_list {
            Some(list) => (list, self.lists[list].selected_item_index.unwrap_or(0)),
            None => (0, 0),
        }
    }

    pub fn goto_next_highlight(&mut self) {
        let positions = self.highlighted_positions();
        let current = self.current_position();
        let target = positions
            .iter()
            .find(|p| **p > current)
            .or_else(|| positions.first())
            .copied();
        if let Some((list, item)) = target {
            self.select_position(list, item);
        }
    }

    pub fn goto_prev_highlight(&mut self) {
        let positions = self.highlighted_positions();
        let current = self.current_position();
        let target = positions
            .iter()
            .rev()
            .find(|p| **p < current)
            .or_else(|| positions.last())
            .copied();
        if let Some((list, item)) = target {
            self.select_position(list, item);
        }
    }

    fn select_position(&mut self, list: usize, item: usize) {
        if let Some(current) = self.current_list.filter(|current| *current != list) {
            // Hides the cursor only. The list still remembers its row.
            self.lists[current].state.borrow_mut().select(None);
        }
        self.current_list = Some(list);
        self.lists[list].set_selection_index(item);
        self.lists[list].set_selection();
    }

    pub fn current_list(&self) -> Option<&BoardList> {
        if let Some(current_list) = self.current_list {
            Some(&self.lists[current_list])
        } else {
            None
        }
    }

    pub fn current_list_mut(&mut self) -> Option<&mut BoardList> {
        if let Some(current_list) = self.current_list {
            Some(&mut self.lists[current_list])
        } else {
            None
        }
    }

    pub fn prioritize_selected_item(&self) -> Option<Box<dyn Command>> {
        self.move_within_list(Direction::Up, |_, is_at_divider| {
            usize::from(!is_at_divider)
        })
    }

    pub fn deprioritize_selected_item(&self) -> Option<Box<dyn Command>> {
        self.move_within_list(Direction::Down, |_, is_at_divider| {
            usize::from(!is_at_divider)
        })
    }

    pub fn prioritize_selected_item_by_a_page(&self) -> Option<Box<dyn Command>> {
        let items = &self.current_list()?.items;
        self.move_within_list(Direction::Up, |block, _| {
            self.tasks_in_a_page(items[..block.start].iter().rev())
        })
    }

    pub fn deprioritize_selected_item_by_a_page(&self) -> Option<Box<dyn Command>> {
        let items = &self.current_list()?.items;
        self.move_within_list(Direction::Down, |block, _| {
            self.tasks_in_a_page(items[block.end..].iter())
        })
    }

    /// The marked tasks in list order, or the selected one when none is marked.
    pub fn tasks_to_act_on(&self) -> Option<Vec<usize>> {
        let list = self.current_list()?;
        let marked = list.marked_indices();
        if marked.is_empty() {
            list.selected_item_index.map(|selected| vec![selected])
        } else {
            Some(marked)
        }
    }

    /// Moves the tasks as one block, past the `distance(block, is_at_divider)`
    /// tasks next to it. With gaps or a shown divider between them, they gather.
    fn move_within_list(
        &self,
        direction: Direction,
        distance: impl FnOnce(Range<usize>, bool) -> usize,
    ) -> Option<Box<dyn Command>> {
        let list_index = self.current_list?;
        let list = &self.lists[list_index];
        let tasks = self.tasks_to_act_on()?;
        let block = tasks[0]..tasks[0] + tasks.len();
        let cursor = list.selected_item_index.unwrap_or(block.start);
        let tasks_above_cursor = tasks.partition_point(|task| *task < cursor);

        let shown_divider = list.divider.filter(|_| self.show_dividers);
        let is_split_by_divider =
            shown_divider.is_some_and(|divider| block.start < divider && divider < block.end);
        let has_gaps = tasks[tasks.len() - 1] >= block.end;
        let (to_index, lands_above_divider) = if has_gaps || is_split_by_divider {
            let to_index = cursor - tasks_above_cursor;
            (to_index, list.is_above_divider(cursor))
        } else {
            let (block_edge, tasks_ahead) = match direction {
                Direction::Up => (block.start, block.start),
                Direction::Down => (block.end, list.items.len() - block.end),
            };
            let is_at_divider = shown_divider == Some(block_edge);
            let tasks_to_pass = distance(block.clone(), is_at_divider).min(tasks_ahead);
            if tasks_to_pass == 0 && !is_at_divider {
                return None;
            }
            match direction {
                Direction::Up => (
                    block.start - tasks_to_pass,
                    is_at_divider || list.is_above_divider(block.start),
                ),
                Direction::Down => (
                    block.start + tasks_to_pass,
                    !is_at_divider && list.is_above_divider(block.start),
                ),
            }
        };

        let only_moves_divider = !has_gaps && to_index == block.start;
        if only_moves_divider {
            let divider = if lands_above_divider {
                block.end
            } else {
                block.start
            };
            return Some(self.place_divider_at(list_index, Some(divider)));
        }
        Some(Box::new(MoveTasksCommand {
            from_list: list_index,
            to_list: list_index,
            to_index,
            tasks_above_divider: tasks_above_divider(list, &tasks),
            lands_above_divider,
            cursor_in_block: tasks_above_cursor.min(tasks.len() - 1),
            from_indices: tasks,
            bookmark: self.get_selection_bookmark(),
        }))
    }

    /// Placing it where it already shows puts it back at the end of the list.
    pub fn place_divider(&self) -> Option<Box<dyn Command>> {
        let list_index = self.current_list?;
        let list = &self.lists[list_index];
        let under_selected = Some(list.selected_item_index? + 1);
        let is_there = list.divider == under_selected;
        if is_there && !self.show_dividers {
            return None;
        }
        let divider = if is_there { None } else { under_selected };
        Some(self.place_divider_at(list_index, divider))
    }

    fn place_divider_at(&self, list: usize, divider: Option<usize>) -> Box<dyn Command> {
        Box::new(PlaceDividerCommand {
            list,
            old: self.lists[list].divider,
            new: divider,
            bookmark: self.get_selection_bookmark(),
        })
    }

    pub fn move_to_prev_list(&mut self, to_index: usize) -> Option<Box<dyn Command>> {
        self.move_to_list(self.current_list?.checked_sub(1)?, to_index)
    }

    pub fn move_to_next_list(&mut self, to_index: usize) -> Option<Box<dyn Command>> {
        self.move_to_list(self.current_list? + 1, to_index)
    }

    fn move_to_list(&mut self, to_list: usize, to_index: usize) -> Option<Box<dyn Command>> {
        if to_list >= self.lists.len() {
            return None;
        }
        let from_indices = self.tasks_to_act_on()?;
        // With marks left in the target list, the next move would take those
        // tasks instead of the ones that just landed.
        self.clear_marks_outside_current_list();
        let list = self.current_list()?;
        Some(Box::new(MoveTasksCommand {
            from_list: self.current_list?,
            tasks_above_divider: tasks_above_divider(list, &from_indices),
            lands_above_divider: list.is_above_divider(from_indices[0]),
            from_indices,
            to_list,
            to_index,
            cursor_in_block: 0,
            bookmark: self.get_selection_bookmark(),
        }))
    }

    /// `None` when there's nothing to sweep, to keep that out of the undo
    /// history.
    pub fn collect_done_items(&mut self) -> Option<Box<dyn Command>> {
        let last_list = self.lists.len().checked_sub(1)?;
        let moves: Vec<(usize, usize)> = (0..last_list)
            .rev()
            .flat_map(|list| {
                self.lists[list]
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| item.done)
                    .map(move |(index, _)| (list, index))
                    .collect::<Vec<_>>()
            })
            .collect();

        if moves.is_empty() {
            return None;
        }

        self.clear_marks();
        Some(Box::new(CollectDoneItemsCommand {
            above_divider: moves
                .iter()
                .map(|(list, index)| self.lists[*list].is_above_divider(*index))
                .collect(),
            moves,
            to_list: last_list,
            bookmark: self.get_selection_bookmark(),
        }))
    }

    pub fn insert_item_to_current_list(&mut self) -> Option<Box<dyn StagedCommand>> {
        self.current_list
            .map(|current_list| {
                let list = &mut self.lists[current_list];
                let pos = if let Some(index) = list.selected_item_index {
                    (index + 1).min(list.items.len())
                } else {
                    0
                };
                let above_divider = list
                    .selected_item_index
                    .is_none_or(|index| list.is_above_divider(index));
                list.selected_item_index = Some(pos);
                list.insert_item(pos, BoardItem::new(""), above_divider);
                list.state.borrow_mut().select_next();
                Box::new(AddItemCommand {
                    list: current_list,
                    item: pos,
                    above_divider,
                    value: BoardItem::new(""),
                    bookmark: self.get_selection_bookmark(),
                }) as Box<dyn StagedCommand>
            })
            .or_else(|| None)
    }

    pub fn insert_item_before_current_selection(&mut self) -> Option<Box<dyn StagedCommand>> {
        self.current_list
            .map(|current_list| {
                let list = &mut self.lists[current_list];
                let pos = list.selected_item_index.unwrap_or(0);
                let above_divider = list.is_above_divider(pos);
                list.selected_item_index = Some(pos);
                list.insert_item(pos, BoardItem::new(""), above_divider);
                list.state.borrow_mut().select(Some(pos));
                Box::new(AddItemCommand {
                    list: current_list,
                    item: pos,
                    above_divider,
                    value: BoardItem::new(""),
                    bookmark: self.get_selection_bookmark(),
                }) as Box<dyn StagedCommand>
            })
            .or_else(|| None)
    }

    pub fn delete_selected_item(&mut self) -> Option<Box<dyn Command>> {
        self.current_list
            .and_then(|current_list| {
                self.lists[current_list].selected_item_index.map(|pos| {
                    Box::new(DeleteItemCommand {
                        list: current_list,
                        item: pos,
                        above_divider: self.lists[current_list].is_above_divider(pos),
                        value: BoardItem::new(""),
                        bookmark: self.get_selection_bookmark(),
                    }) as Box<dyn Command>
                })
            })
            .or_else(|| None)
    }

    pub fn cut_selected_item(&mut self) -> Option<Box<dyn Command>> {
        self.current_list
            .and_then(|current_list| {
                self.lists[current_list].selected_item_index.map(|pos| {
                    Box::new(CutItemCommand {
                        list: current_list,
                        item: pos,
                        above_divider: self.lists[current_list].is_above_divider(pos),
                        value: BoardItem::new(""),
                        bookmark: self.get_selection_bookmark(),
                        last_clipboard: None,
                    }) as Box<dyn Command>
                })
            })
            .or_else(|| None)
    }

    pub fn yank_selected_item(&mut self) -> Option<Box<dyn Command>> {
        self.current_list
            .and_then(|current_list| {
                self.lists[current_list].selected_item_index.map(|pos| {
                    Box::new(YankItemCommand {
                        list: current_list,
                        item: pos,
                        value: BoardItem::new(""),
                        last_clipboard: None,
                    }) as Box<dyn Command>
                })
            })
            .or_else(|| None)
    }

    pub fn paste_item(&mut self) -> Option<Box<dyn Command>> {
        self.current_list
            .map(|current_list| {
                let list = &mut self.lists[current_list];
                let pos = if let Some(index) = list.selected_item_index {
                    (index + 1).min(list.items.len())
                } else {
                    0
                };
                let above_divider = list
                    .selected_item_index
                    .is_none_or(|index| list.is_above_divider(index));
                list.selected_item_index = Some(pos);
                list.state.borrow_mut().select_next();
                Box::new(PasteItemCommand {
                    list: current_list,
                    item: pos,
                    above_divider,
                    bookmark: self.get_selection_bookmark(),
                }) as Box<dyn Command>
            })
            .or_else(|| None)
    }

    pub fn insert_list_to_board(&mut self) -> Option<Box<dyn StagedCommand>> {
        let pos = if let Some(current_list) = self.current_list {
            self.lists[current_list].state.borrow_mut().select(None);
            current_list + 1
        } else {
            self.lists.len()
        };
        self.lists.insert(pos, BoardList::default());
        self.current_list = Some(pos);
        Some(Box::new(AddListCommand {
            list: pos,
            title: String::new(),
            bookmark: self.get_selection_bookmark(),
        }))
    }

    pub fn delete_selected_list(&mut self) -> Option<Box<dyn Command>> {
        self.current_list
            .map(|current_list| {
                Box::new(DeleteListCommand {
                    list: current_list,
                    value: BoardList::default(),
                    bookmark: self.get_selection_bookmark(),
                }) as Box<dyn Command>
            })
            .or_else(|| None)
    }

    /// Closes the tasks to act on, or reopens them when all are done.
    pub fn toggle_done(&self) -> Option<Box<dyn Command>> {
        let list = self.current_list?;
        let tasks = &self.lists[list].items;
        let mut items = self.tasks_to_act_on()?;
        let closing = items.iter().any(|index| !tasks[*index].done);
        items.retain(|index| tasks[*index].done != closing);
        Some(Box::new(ToggleTasksCommand {
            list,
            items,
            bookmark: self.get_selection_bookmark(),
        }))
    }

    pub fn shuffle_list_forward(&mut self) -> Option<Box<dyn Command>> {
        if let Some(current_list) = self.current_list {
            if current_list > 0 {
                let cmd = ShuffleListCommand {
                    from_index: current_list,
                    to_index: current_list - 1,
                    bookmark: self.get_selection_bookmark(),
                };
                return Some(Box::new(cmd));
            }
        }
        None
    }

    pub fn shuffle_list_back(&mut self) -> Option<Box<dyn Command>> {
        if let Some(current_list) = self.current_list {
            if current_list < self.lists.len() - 1 {
                let cmd = ShuffleListCommand {
                    from_index: current_list,
                    to_index: current_list + 1,
                    bookmark: self.get_selection_bookmark(),
                };
                return Some(Box::new(cmd));
            }
        }
        None
    }

    pub fn edit_current_item(&mut self) -> Option<Box<dyn StagedCommand>> {
        if let Some(list) = self.current_list {
            if let Some(item) = self.lists[list].selected_item_index {
                return Some(Box::new(ChangeTextCommand {
                    list,
                    item,
                    old: self.current_raw_item_text().clone(),
                    new: self.current_raw_item_text().clone(),
                    bookmark: self.get_selection_bookmark(),
                }));
            }
        }
        None
    }

    pub fn current_raw_item_text(&self) -> &String {
        let item = self.lists[self.current_list.unwrap()]
            .selected_item_index
            .unwrap();
        &self.lists[self.current_list.unwrap()].items[item].text
    }

    pub fn title_edit_rect(&self) -> Rect {
        let list = self.current_list.unwrap();
        let area = self
            .column_title_areas
            .get(list + 1)
            .copied()
            .unwrap_or_default();
        Rect::new(area.x, area.y + 1, area.width, 1)
    }

    pub fn item_edit_rect(&self, textarea: &ratatui_textarea::TextArea) -> Rect {
        let list_idx = self.current_list.unwrap();
        let list = &self.lists[list_idx];
        let item_area = self
            .column_item_areas
            .get(list_idx + 1)
            .copied()
            .unwrap_or_default();
        let column_width = list.width as usize;

        let list_state = &list.state.borrow();
        let first_item_index = list_state.offset();
        let selected = list.selected_item_index.unwrap();

        let mut offset_y: u16 = 0;
        for j in first_item_index..selected {
            offset_y += list.items[j].row_count(column_width) as u16;
        }

        let text = textarea.lines().join("\n");
        let (_, opts) = textwrap::unfill(&text);
        let wrapped = textwrap::wrap(
            &text,
            opts.break_words(false)
                .word_splitter(textwrap::WordSplitter::NoHyphenation)
                .width(column_width - 1),
        );
        let height = wrapped.len().max(1) as u16;

        let fringe_width = 1;
        let header_rows = 1;
        Rect::new(
            item_area.x + fringe_width,
            item_area.y + offset_y + header_rows,
            column_width as u16 - fringe_width,
            height,
        )
    }

    pub fn render_items_below_edit(&self, frame: &mut Frame, textarea_rect: Rect) {
        let list_idx = self.current_list.unwrap();
        let list = &self.lists[list_idx];
        let item_area = self
            .column_item_areas
            .get(list_idx + 1)
            .copied()
            .unwrap_or_default();
        let column_width = list.width as usize;

        let list_state = &list.state.borrow();
        let first_item_index = list_state.offset();
        let selected = list.selected_item_index.unwrap();

        let dim_tailing_items = self.config.dim_tailing_items;
        let focused_list = self.current_list.unwrap_or(list_idx + 1) == list_idx;
        let current_item = self
            .current_list()
            .and_then(|l| l.selected_item_index)
            .unwrap_or(usize::MAX);
        let list_exception = true;

        let is_dimmable = |index: usize| {
            !(focused_list && index == current_item || !dim_tailing_items || !list_exception)
        };

        let shown = self.shown_items(list_idx);
        let on_screen =
            self.visible_item_bounds(list_idx, &shown, column_width, item_area.height as usize);
        let number_width = item_number_width(&shown, &on_screen);
        let highlight = self.highlight.to_lowercase();

        let mut cursor_y = textarea_rect.y + textarea_rect.height;

        let above_divider = self.shown_above_divider(list_idx, &shown);
        let draw_divider_after = |index: usize, frame: &mut Frame, next_row: u16| {
            if above_divider == Some(index + 1) && next_row <= item_area.bottom() {
                self.draw_divider(frame, item_area, next_row - 1);
            }
        };
        draw_divider_after(selected, frame, cursor_y);

        for j in (selected + 1)..list.items.len() {
            if j < first_item_index {
                continue;
            }
            let item = &list.items[j];
            let is_highlighted = !highlight.is_empty() && item.matches(&highlight);
            let styled_text =
                self.item_text(list_idx, j, number_width, is_dimmable(j), is_highlighted);

            for line in styled_text.lines.iter() {
                if cursor_y >= item_area.y + item_area.height {
                    return;
                }
                let paragraph = Paragraph::new(line.clone());
                let rect = Rect::new(item_area.x, cursor_y, column_width as u16, 1);
                frame.render_widget(paragraph, rect);
                cursor_y += 1;
            }
            draw_divider_after(j, frame, cursor_y);
        }
    }

    pub fn draw(&mut self, frame: &mut Frame, rect: Rect) -> Rect {
        if self.lists.is_empty() {
            let layout = Layout::vertical([
                Constraint::Fill(1),
                Constraint::Length(1),
                Constraint::Fill(1),
            ]);
            let [_, center, _] = layout.areas(rect);
            frame.render_widget(
                Paragraph::new("Press CTRL+O to add a new list")
                    .centered()
                    .reversed(),
                center,
            );
            return rect;
        }

        let constraints = std::iter::once(Constraint::Length(2))
            .chain((0..self.number_of_lists()).map(|_| Constraint::Length(50)))
            .collect::<Vec<_>>();
        let vertical_layout = Layout::horizontal(constraints).spacing(2);
        let horizontal_layout = Layout::vertical([Constraint::Length(3), Constraint::Fill(1)]);

        let [top, center] = horizontal_layout.areas(rect);
        let columns_top = vertical_layout.split(top);
        let columns_center = vertical_layout.split(center);

        self.column_title_areas = columns_top.to_vec();
        self.column_item_areas = columns_center.to_vec();

        for (i, list) in self.lists.iter().enumerate() {
            let col = columns_top[i + 1];
            let (undone, total) = list.progress();
            let counter = progress_color(undone, total, &self.config.styles);
            // An empty list isn't finished, or a new board would be all grey.
            let is_finished = total > 0 && undone == 0;
            let title = vec![
                Span::raw(format!("{} ", list.name.to_uppercase()))
                    .apply_if(is_finished, |s| s.fg(counter)),
                // On the span, so that the header's color on the line doesn't
                // replace it.
                Span::raw(format!("({undone}/{total})")).fg(counter),
            ];
            let lines = vec![
                Line::raw(""),
                Line::from(title)
                    .fg(self.config.styles.header.fg)
                    .bg(self.config.styles.header.bg)
                    .bold()
                    .apply_if(self.current_list == Some(i), |l| {
                        l.underlined()
                            .bg(self.config.styles.active_header.bg)
                            .fg(self.config.styles.active_header.fg)
                    }),
            ];
            frame.render_widget(Paragraph::new(lines), col);
        }

        self.lists
            .iter_mut()
            .enumerate()
            .for_each(|(i, list)| list.width = self.column_item_areas[i + 1].width);

        for (i, list) in self.lists.iter().enumerate() {
            let area = self.column_item_areas[i + 1];
            let shown = self.shown_items(i);
            let on_screen =
                self.visible_item_bounds(i, &shown, list.width as usize, area.height as usize);
            let items = self.render_items(i, &shown, on_screen.clone());
            let divider_row = self.divider_row(i, &shown, &on_screen, &items, area);
            let mut state = list.state.borrow_mut();
            if !area.is_empty() {
                // Scrolled here, since ratatui can't measure the empty items.
                *state.offset_mut() = on_screen.start;
            }
            render_list(
                frame,
                area,
                &mut state,
                items,
                &self.config.styles,
                self.current_list == Some(i),
            );
            if let Some(row) = divider_row {
                self.draw_divider(frame, area, row);
            }
        }

        *self
            .column_item_areas
            .get(1)
            .unwrap_or(&self.column_item_areas[0])
    }
}

trait ApplyIf: Sized {
    fn apply_if<F: FnOnce(Self) -> Self>(self, condition: bool, f: F) -> Self;
}

impl ApplyIf for Line<'_> {
    fn apply_if<F: FnOnce(Self) -> Self>(self, condition: bool, f: F) -> Self {
        if condition { f(self) } else { self }
    }
}

impl ApplyIf for Span<'_> {
    fn apply_if<F: FnOnce(Self) -> Self>(self, condition: bool, f: F) -> Self {
        if condition { f(self) } else { self }
    }
}

pub fn progress_color(undone: usize, total: usize, styles: &Styles) -> Color {
    let done = total - undone;
    if undone == 0 {
        styles.progress_complete
    } else if done >= undone {
        styles.progress_high
    } else {
        styles.progress_low
    }
}

/// As many digits as the last number on screen has, not the last in the list.
fn item_number_width(shown: &[usize], on_screen: &Range<usize>) -> usize {
    let last_number = shown[..on_screen.end].last().map_or(1, |index| index + 1);
    last_number.to_string().len()
}

/// `tasks` has to be in list order.
fn tasks_above_divider(list: &BoardList, tasks: &[usize]) -> usize {
    tasks.partition_point(|task| list.is_above_divider(*task))
}

pub fn render_list(
    frame: &mut Frame,
    area: Rect,
    list_state: &mut ListState,
    modded_items: Vec<ListItem>,
    styles: &Styles,
    is_focused: bool,
) {
    // A list without focus keeps its selected row, but doesn't show it.
    let selected_type = if is_focused {
        Style::default().bg(styles.selected.bg)
    } else {
        Style::default()
    };
    let list = List::new(modded_items)
        .style(Color::White)
        .highlight_style(selected_type);
    frame.render_stateful_widget(list, area, list_state);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Modifier;
    use ratatui::{Terminal, backend::TestBackend};
    use std::cell::RefCell;

    fn board_with_empty_lists() -> Board {
        Board {
            lists: vec![
                BoardList::default(),
                BoardList::default(),
                BoardList::default(),
            ],
            current_list: Some(0),
            ..Default::default()
        }
    }

    #[test]
    fn test_move_between_lists() {
        let mut board = board_with_empty_lists();
        board.move_left();
        assert_eq!(board.current_list, Some(0));
        board.move_right();
        assert_eq!(board.current_list, Some(1));
        board.move_right();
        assert_eq!(board.current_list, Some(2));
        board.move_right();
        assert_eq!(board.current_list, Some(2));
        board.move_left();
        assert_eq!(board.current_list, Some(1));
        board.move_left();
        assert_eq!(board.current_list, Some(0));
        board.move_left();
        assert_eq!(board.current_list, Some(0));
    }

    fn board_with_a_short_list() -> Board {
        Board {
            lists: vec![BoardList {
                items: vec![
                    BoardItem::new("item 1"),
                    BoardItem::new("item 2"),
                    BoardItem::new("item 3"),
                ],
                selected_item_index: Some(0),
                ..Default::default()
            }],
            current_list: Some(0),
            ..Default::default()
        }
    }

    impl<'a> Context<'a> {
        pub fn from_board(board: &'a mut Board) -> Self {
            Context {
                board,
                clipboard: None,
            }
        }
        pub fn with_clipboard(mut self, content: String) -> Self {
            self.clipboard = Some(content);
            self
        }
    }

    fn done(text: &str) -> BoardItem {
        let mut item = BoardItem::new(text);
        item.done = true;
        item
    }

    fn list_of(items: Vec<BoardItem>) -> BoardList {
        BoardList {
            items,
            selected_item_index: Some(0),
            ..Default::default()
        }
    }

    fn texts(board: &Board, list: usize) -> Vec<&str> {
        board.lists[list]
            .items
            .iter()
            .map(|item| item.text.as_str())
            .collect()
    }

    fn board_with_done_items() -> Board {
        Board {
            lists: vec![
                list_of(vec![
                    done("a-done-top"),
                    BoardItem::new("a-open"),
                    done("a-done-bottom"),
                ]),
                list_of(vec![BoardItem::new("b-open"), done("b-done")]),
                list_of(vec![done("c-done"), BoardItem::new("c-open")]),
                list_of(vec![BoardItem::new("already-here")]),
            ],
            current_list: Some(0),
            ..Default::default()
        }
    }

    fn sweep(board: &mut Board) -> Box<dyn Command> {
        let mut cmd = board.collect_done_items().expect("expected a sweep");
        let mut context = Context::from_board(board);
        cmd.apply(&mut context);
        cmd
    }

    #[test]
    fn test_sweep_stacks_done_items_in_reverse_priority_order() {
        let mut board = board_with_done_items();
        sweep(&mut board);

        // The sweep starts at the list nearest the last one, and stacks each
        // task on top of the one before.
        assert_eq!(
            texts(&board, 3),
            vec![
                "a-done-bottom",
                "a-done-top",
                "b-done",
                "c-done",
                "already-here",
            ]
        );
    }

    #[test]
    fn test_sweep_leaves_open_items_and_the_last_list_alone() {
        let mut board = board_with_done_items();
        let last = done("last-list-done");
        board.lists[3].items.push(last);
        sweep(&mut board);

        assert_eq!(texts(&board, 0), vec!["a-open"]);
        assert_eq!(texts(&board, 1), vec!["b-open"]);
        assert_eq!(texts(&board, 2), vec!["c-open"]);
        assert_eq!(*texts(&board, 3).last().unwrap(), "last-list-done");
    }

    #[test]
    fn test_sweep_is_undoable() {
        let mut board = board_with_done_items();
        let before: Vec<Vec<&str>> = (0..4).map(|l| texts(&board, l)).collect();
        let before: Vec<Vec<String>> = before
            .iter()
            .map(|l| l.iter().map(|t| t.to_string()).collect())
            .collect();

        let mut cmd = sweep(&mut board);
        let mut context = Context::from_board(&mut board);
        cmd.revert(&mut context);

        let after: Vec<Vec<String>> = (0..4)
            .map(|l| texts(&board, l).iter().map(|t| t.to_string()).collect())
            .collect();
        assert_eq!(after, before);
    }

    #[test]
    fn a_sweep_clears_marks() {
        let mut board = board_with_done_items();
        board.toggle_mark();
        sweep(&mut board);
        assert!(!board.clear_marks());
    }

    #[test]
    fn test_sweep_moves_the_selection_to_the_last_list() {
        let mut board = board_with_done_items();
        board.lists[0].set_selection_index(2);
        sweep(&mut board);

        assert_eq!(board.current_list, Some(3));
        assert_eq!(board.get_current_selection_index(), 0);
        assert_eq!(board.lists[0].selected_item_index, Some(0), "row 2 is gone");
    }

    #[test]
    fn test_sweep_is_a_no_op_without_done_items_outside_the_last_list() {
        let mut board = Board {
            lists: vec![
                list_of(vec![BoardItem::new("open")]),
                list_of(vec![done("already-done")]),
            ],
            current_list: Some(0),
            ..Default::default()
        };
        assert!(board.collect_done_items().is_none());
    }

    #[test]
    fn test_sweep_is_a_no_op_on_a_single_list_board() {
        let mut board = Board {
            lists: vec![list_of(vec![done("done")])],
            current_list: Some(0),
            ..Default::default()
        };
        assert!(board.collect_done_items().is_none());

        let mut empty = Board::default();
        assert!(empty.collect_done_items().is_none());
    }

    #[test]
    fn test_progress_counts_only_undone_items() {
        let list = list_of(vec![
            done("finished"),
            BoardItem::new("open"),
            BoardItem::new("also open"),
        ]);
        assert_eq!(list.progress(), (2, 3));
        assert_eq!(BoardList::default().progress(), (0, 0));
    }

    #[test]
    fn test_progress_color_greys_out_a_finished_list() {
        let styles = Styles::default();
        assert_eq!(progress_color(0, 4, &styles), styles.progress_complete);
        let empty_list = progress_color(0, 0, &styles);
        assert_eq!(empty_list, styles.progress_complete);
    }

    #[test]
    fn test_progress_color_turns_on_the_half_way_mark() {
        let styles = Styles::default();
        assert_eq!(progress_color(2, 4, &styles), styles.progress_high);
        assert_eq!(progress_color(1, 4, &styles), styles.progress_high);
        assert_eq!(progress_color(3, 4, &styles), styles.progress_low);
        assert_eq!(progress_color(4, 4, &styles), styles.progress_low);
    }

    fn board_with_matches() -> Board {
        Board {
            lists: vec![
                BoardList {
                    items: vec![
                        BoardItem::new("alpha match"),
                        BoardItem::new("beta"),
                        BoardItem::new("gamma match"),
                    ],
                    selected_item_index: Some(0),
                    ..Default::default()
                },
                BoardList {
                    items: vec![BoardItem::new("delta"), BoardItem::new("epsilon MATCH")],
                    selected_item_index: Some(0),
                    ..Default::default()
                },
            ],
            current_list: Some(0),
            highlight: "match".to_string(),
            ..Default::default()
        }
    }

    fn position(board: &Board) -> (usize, usize) {
        (
            board.current_list.unwrap(),
            board.get_current_selection_index(),
        )
    }

    #[test]
    fn test_goto_next_highlight_walks_matches_and_wraps() {
        let mut board = board_with_matches();
        board.goto_next_highlight();
        assert_eq!(position(&board), (0, 2));
        board.goto_next_highlight();
        assert_eq!(position(&board), (1, 1));
        board.goto_next_highlight();
        assert_eq!(position(&board), (0, 0));
    }

    #[test]
    fn test_goto_prev_highlight_walks_matches_and_wraps() {
        let mut board = board_with_matches();
        board.goto_prev_highlight();
        assert_eq!(position(&board), (1, 1));
        board.goto_prev_highlight();
        assert_eq!(position(&board), (0, 2));
        board.goto_prev_highlight();
        assert_eq!(position(&board), (0, 0));
    }

    #[test]
    fn test_goto_highlight_is_relative_to_the_current_position() {
        let mut board = board_with_matches();
        board.move_down();
        assert_eq!(position(&board), (0, 1));
        board.goto_next_highlight();
        assert_eq!(position(&board), (0, 2));
        board.move_down();
        board.goto_prev_highlight();
        assert_eq!(position(&board), (0, 0));
    }

    #[test]
    fn test_goto_highlight_without_a_search_term_does_nothing() {
        let mut board = board_with_matches();
        board.highlight.clear();
        board.goto_next_highlight();
        assert_eq!(position(&board), (0, 0));
        board.goto_prev_highlight();
        assert_eq!(position(&board), (0, 0));
    }

    #[test]
    fn test_move_within_list() {
        let mut board = board_with_a_short_list();
        board.move_up();
        assert_eq!(board.get_current_selection_index(), 0);
        board.move_down();
        assert_eq!(board.get_current_selection_index(), 1);
        board.move_down();
        assert_eq!(board.get_current_selection_index(), 2);
        board.move_down();
        assert_eq!(board.get_current_selection_index(), 2);
        board.move_up();
        assert_eq!(board.get_current_selection_index(), 1);
        board.move_up();
        assert_eq!(board.get_current_selection_index(), 0);
        board.move_up();
        assert_eq!(board.get_current_selection_index(), 0);
    }

    #[test]
    fn test_prioritize() {
        let mut board = board_with_a_short_list();
        board.move_down();
        let cmd = board.prioritize_selected_item();
        cmd.unwrap().apply(&mut Context::from_board(&mut board));
        assert_eq!(board.get_current_selection_index(), 0);
        assert_eq!(
            board
                .current_list_mut()
                .unwrap()
                .get_selected_item_text()
                .unwrap(),
            "item 2"
        );
    }

    #[test]
    fn test_deprioritize() {
        let mut board = board_with_a_short_list();
        let cmd = board.deprioritize_selected_item();
        cmd.unwrap().apply(&mut Context::from_board(&mut board));
        assert_eq!(board.get_current_selection_index(), 1);
        assert_eq!(
            board
                .current_list_mut()
                .unwrap()
                .get_selected_item_text()
                .unwrap(),
            "item 1"
        );
    }

    fn board_with_scattered_marks(cursor: usize) -> Board {
        let list = |names: &[&str]| list_of(names.iter().map(|n| BoardItem::new(n)).collect());
        let mut board = Board {
            lists: vec![list(&["A", "B", "C", "D", "E", "F"]), list(&["X", "Y"])],
            current_list: Some(0),
            ..Default::default()
        };
        for index in [0, 2, 4] {
            board.lists[0].items[index].marked = true;
        }
        board.lists[0].set_selection_index(cursor);
        board
    }

    fn run(board: &mut Board, cmd: Option<Box<dyn Command>>) -> Box<dyn Command> {
        let mut cmd = cmd.expect("expected a move");
        cmd.apply(&mut Context::from_board(board));
        cmd
    }

    #[test]
    fn marked_tasks_move_to_the_next_list_in_list_order() {
        let mut board = board_with_scattered_marks(0);
        let cmd = board.move_to_next_list(0);
        let mut cmd = run(&mut board, cmd);
        assert_eq!(texts(&board, 0), ["B", "D", "F"]);
        assert_eq!(texts(&board, 1), ["A", "C", "E", "X", "Y"]);
        assert_eq!(marks(&board), [vec![], vec![0, 1, 2]]);
        assert_eq!(board.current_position(), (1, 0));

        cmd.revert(&mut Context::from_board(&mut board));
        assert_eq!(texts(&board, 0), ["A", "B", "C", "D", "E", "F"]);
        assert_eq!(texts(&board, 1), ["X", "Y"]);
        assert_eq!(board.current_position(), (0, 0));

        cmd.apply(&mut Context::from_board(&mut board));
        assert_eq!(texts(&board, 0), ["B", "D", "F"]);
        assert_eq!(texts(&board, 1), ["A", "C", "E", "X", "Y"]);
    }

    #[test]
    fn a_block_lands_at_the_end_of_a_shorter_list() {
        let mut board = board_with_scattered_marks(4);
        let cmd = board.move_to_next_list(4);
        let mut cmd = run(&mut board, cmd);
        assert_eq!(texts(&board, 1), ["X", "Y", "A", "C", "E"]);
        assert_eq!(board.current_position(), (1, 2));

        cmd.revert(&mut Context::from_board(&mut board));
        assert_eq!(texts(&board, 0), ["A", "B", "C", "D", "E", "F"]);
    }

    #[test]
    fn scattered_marks_gather_around_the_cursor_then_move_as_a_block() {
        let mut board = board_with_scattered_marks(2);
        let cmd = board.deprioritize_selected_item();
        let mut gather = run(&mut board, cmd);
        assert_eq!(texts(&board, 0), ["B", "A", "C", "E", "D", "F"]);
        assert_eq!(board.get_current_selection_index(), 2);

        let cmd = board.deprioritize_selected_item();
        let mut step = run(&mut board, cmd);
        assert_eq!(texts(&board, 0), ["B", "D", "A", "C", "E", "F"]);
        assert_eq!(board.get_current_selection_index(), 3);

        step.revert(&mut Context::from_board(&mut board));
        gather.revert(&mut Context::from_board(&mut board));
        assert_eq!(texts(&board, 0), ["A", "B", "C", "D", "E", "F"]);
        assert_eq!(board.get_current_selection_index(), 2);
    }

    #[test]
    fn marks_gather_beside_an_unmarked_cursor() {
        let mut board = board_with_scattered_marks(5);
        let cmd = board.prioritize_selected_item();
        run(&mut board, cmd);
        assert_eq!(texts(&board, 0), ["B", "D", "A", "C", "E", "F"]);
        assert_eq!(board.get_current_selection_index(), 4);
    }

    #[test]
    fn a_block_stops_at_both_ends_of_the_list() {
        let mut board = board_with_a_list_of_pages();
        board.extend_marks_down();
        assert!(board.prioritize_selected_item().is_none());
        assert!(board.prioritize_selected_item_by_a_page().is_none());

        let cmd = board.deprioritize_selected_item_by_a_page();
        run(&mut board, cmd);
        assert_eq!(marks(&board), [[3, 4]]);
        let cmd = board.deprioritize_selected_item_by_a_page();
        run(&mut board, cmd);
        assert_eq!(marks(&board), [[6, 7]]);
        assert!(board.deprioritize_selected_item().is_none());
        assert!(board.deprioritize_selected_item_by_a_page().is_none());
    }

    #[test]
    fn moving_an_unmarked_task_drops_marks_in_other_lists() {
        let mut board = board_with_scattered_marks(0);
        board.move_right();
        let cmd = board.move_to_prev_list(0);
        run(&mut board, cmd);
        assert_eq!(marks(&board), [[], []] as [[usize; 0]; 2]);

        let cmd = board.move_to_next_list(0);
        run(&mut board, cmd);
        assert_eq!(texts(&board, 1), ["X", "Y"]);
    }

    fn done_flags(board: &Board) -> Vec<bool> {
        board.lists[0].items.iter().map(|item| item.done).collect()
    }

    #[test]
    fn toggling_marked_tasks_closes_the_open_ones_then_reopens_all() {
        let mut board = board_with_scattered_marks(0);
        board.lists[0].items[2].done = true;
        let before = done_flags(&board);

        let cmd = board.toggle_done();
        let mut close = run(&mut board, cmd);
        assert_eq!(done_flags(&board), [true, false, true, false, true, false]);
        assert_eq!(marks(&board)[0], [0, 2, 4]);

        let cmd = board.toggle_done();
        let mut reopen = run(&mut board, cmd);
        assert_eq!(done_flags(&board), [false; 6]);

        reopen.revert(&mut Context::from_board(&mut board));
        close.revert(&mut Context::from_board(&mut board));
        assert_eq!(done_flags(&board), before);
    }

    #[test]
    fn toggling_without_marks_changes_only_the_selected_task() {
        let mut board = board_with_scattered_marks(1);
        board.clear_marks();
        let cmd = board.toggle_done();
        run(&mut board, cmd);
        assert_eq!(
            done_flags(&board),
            [false, true, false, false, false, false]
        );
    }

    fn marks(board: &Board) -> Vec<Vec<usize>> {
        board.lists.iter().map(BoardList::marked_indices).collect()
    }

    #[test]
    fn marking_in_another_list_starts_over() {
        let mut board = boards_with_two_short_lists();
        board.toggle_mark();
        board.move_down();
        board.move_down();
        board.toggle_mark();
        assert_eq!(marks(&board), [vec![0, 2], vec![]]);

        board.move_right();
        board.toggle_mark();
        assert_eq!(marks(&board), [vec![], vec![0]]);

        board.toggle_mark();
        assert_eq!(marks(&board), [vec![], vec![]]);
    }

    #[test]
    fn extending_marks_covers_a_run_and_shrinks_on_the_way_back() {
        let mut board = board_with_a_list_of_pages();
        for _ in 0..3 {
            board.extend_marks_down();
        }
        assert_eq!(marks(&board), [[0, 1, 2, 3]]);

        board.extend_marks_up();
        assert_eq!(marks(&board), [[0, 1, 2]]);
        assert_eq!(board.get_current_selection_index(), 2);
    }

    #[test]
    fn a_run_that_meets_another_mark_keeps_both() {
        let mut board = board_with_a_list_of_pages();
        board.lists[0].set_selection_index(4);
        board.toggle_mark();
        board.move_up();
        board.move_up();
        for _ in 0..3 {
            board.extend_marks_down();
        }
        assert_eq!(marks(&board), [[2, 3, 4, 5]]);
    }

    #[test]
    fn a_run_starts_over_once_its_marks_are_cleared() {
        let mut board = board_with_a_list_of_pages();
        board.extend_marks_down();
        board.extend_marks_down();
        board.clear_marks();
        board.extend_marks_up();
        assert_eq!(marks(&board), [[1, 2]]);
    }

    #[test]
    fn a_run_starts_over_once_its_block_moves() {
        let mut board = board_with_a_list_of_pages();
        board.lists[0].set_selection_index(2);
        board.extend_marks_down();
        board.extend_marks_down();
        let cmd = board.deprioritize_selected_item();
        run(&mut board, cmd);
        board.move_up();
        board.extend_marks_up();
        assert_eq!(marks(&board), [[3, 4, 5]]);
    }

    #[test]
    fn a_stale_block_move_changes_nothing() {
        let mut board = board_with_scattered_marks(0);
        let mut stale_redo = board.move_to_next_list(0).unwrap();
        board.lists[0].items.truncate(3);
        stale_redo.apply(&mut Context::from_board(&mut board));
        assert_eq!(texts(&board, 0), ["A", "B", "C"]);

        let cmd = board.move_to_next_list(0);
        let mut stale_undo = run(&mut board, cmd);
        board.lists[1].items.clear();
        stale_undo.revert(&mut Context::from_board(&mut board));
        assert_eq!(texts(&board, 0), ["B"]);
    }

    #[test]
    fn extending_marks_past_the_end_keeps_them() {
        let mut board = board_with_a_short_list();
        for _ in 0..5 {
            board.extend_marks_down();
        }
        assert_eq!(marks(&board), [[0, 1, 2]]);
    }

    #[test]
    fn marking_in_an_empty_list_does_nothing() {
        let mut board = board_with_empty_lists();
        board.toggle_mark();
        board.extend_marks_down();
        assert!(!board.clear_marks());
    }

    #[test]
    fn clearing_marks_reports_whether_there_were_any() {
        let mut board = board_with_a_short_list();
        board.toggle_mark();
        assert!(board.clear_marks());
        assert!(!board.clear_marks());
    }

    /// One list of eight three-row tasks, drawn ten rows high, so three fit.
    fn board_with_a_list_of_pages() -> Board {
        let items = (1..=8).map(|n| BoardItem::new(&format!("item {n}")));
        Board {
            lists: vec![list_of(items.collect())],
            current_list: Some(0),
            column_item_areas: vec![Rect::new(0, 0, 2, 10), Rect::new(4, 0, 50, 10)],
            ..Default::default()
        }
    }

    #[test]
    fn page_keys_move_by_the_tasks_that_fit_and_stop_at_the_ends() {
        let mut board = board_with_a_list_of_pages();
        let mut visited = Vec::new();
        for _ in 0..4 {
            board.move_page_down();
            visited.push(board.get_current_selection_index());
        }
        for _ in 0..4 {
            board.move_page_up();
            visited.push(board.get_current_selection_index());
        }
        assert_eq!(visited, [3, 6, 7, 7, 4, 1, 0, 0]);
    }

    #[test]
    fn a_page_holds_fewer_tasks_when_a_title_wraps() {
        let mut board = board_with_a_list_of_pages();
        board.lists[0].items[1].text = "word ".repeat(25);
        board.move_page_down();
        assert_eq!(board.get_current_selection_index(), 2);
    }

    #[test]
    fn a_page_is_one_task_before_the_list_is_drawn() {
        let mut board = board_with_a_list_of_pages();
        board.column_item_areas.clear();
        board.move_page_down();
        assert_eq!(board.get_current_selection_index(), 1);
    }

    #[test]
    fn moving_a_task_by_a_page_keeps_the_others_in_order() {
        let mut board = board_with_a_list_of_pages();
        let original: Vec<String> = texts(&board, 0).iter().map(|t| t.to_string()).collect();

        let mut down = board.deprioritize_selected_item_by_a_page().unwrap();
        down.apply(&mut Context::from_board(&mut board));
        assert_eq!(
            texts(&board, 0)[..5],
            ["item 2", "item 3", "item 4", "item 1", "item 5"]
        );
        assert_eq!(board.get_current_selection_index(), 3);

        down.revert(&mut Context::from_board(&mut board));
        assert_eq!(texts(&board, 0), original);
        assert_eq!(board.get_current_selection_index(), 0);
        assert!(board.prioritize_selected_item_by_a_page().is_none());
    }

    fn boards_with_two_short_lists() -> Board {
        Board {
            lists: vec![
                BoardList {
                    name: "list 1".to_string(),
                    items: vec![
                        BoardItem::new("list 1 item 1"),
                        BoardItem::new("list 1 item 2"),
                        BoardItem::new("list 1 item 3"),
                    ],
                    selected_item_index: Some(0),
                    ..Default::default()
                },
                BoardList {
                    name: "list 2".to_string(),
                    items: vec![
                        BoardItem::new("list 2 item 1"),
                        BoardItem::new("list 2 item 2"),
                        BoardItem::new("list 2 item 3"),
                    ],
                    ..Default::default()
                },
            ],
            current_list: Some(0),
            ..Default::default()
        }
    }
    #[test]
    fn test_move_item_between_lists() {
        let mut board = boards_with_two_short_lists();
        let cmd = board.move_to_next_list(0);
        cmd.unwrap().apply(&mut Context::from_board(&mut board));
        assert_eq!(board.get_current_selection_index(), 0);
        assert_eq!(board.current_list_mut().unwrap().name, "list 2");
        assert_eq!(
            board
                .current_list_mut()
                .unwrap()
                .get_selected_item_text()
                .unwrap(),
            "list 1 item 1"
        );
        board.move_down();
        board.move_down();
        board.move_down();
        let cmd = board.move_to_prev_list(3);
        cmd.unwrap().apply(&mut Context::from_board(&mut board));
        assert_eq!(board.get_current_selection_index(), 2);
        assert_eq!(board.current_list_mut().unwrap().name, "list 1");
        assert_eq!(
            board
                .current_list_mut()
                .unwrap()
                .get_selected_item_text()
                .unwrap(),
            "list 2 item 3"
        );
    }

    #[test]
    fn test_move_item_leaves_sensible_selection_in_source_list() {
        let mut board = boards_with_two_short_lists();
        board.move_down();
        board.move_down();
        assert_eq!(board.get_current_selection_index(), 2);
        let cmd = board.move_to_next_list(0);
        cmd.unwrap().apply(&mut Context::from_board(&mut board));

        board.move_left();
        assert_eq!(board.current_list_mut().unwrap().name, "list 1");
        assert_eq!(board.get_current_selection_index(), 1);
        assert_eq!(
            board
                .current_list_mut()
                .unwrap()
                .get_selected_item_text()
                .unwrap(),
            "list 1 item 2"
        );
    }

    #[test]
    fn test_insert_new_item() {
        let mut board = board_with_empty_lists();
        let cmd = board.insert_item_to_current_list();
        cmd.unwrap().finalize(&mut board);
        assert_eq!(board.get_current_selection_index(), 0);
        assert_eq!(board.current_list_mut().unwrap().items.len(), 1);
    }

    #[test]
    fn test_insert_item_before_selection() {
        let mut board = board_with_a_short_list();
        board.current_list_mut().unwrap().selected_item_index = Some(1);
        let cmd = board.insert_item_before_current_selection();
        cmd.unwrap().finalize(&mut board);
        assert_eq!(board.get_current_selection_index(), 1);
        let list = board.current_list_mut().unwrap();
        assert_eq!(list.items.len(), 4);
        assert_eq!(list.items[0].text, "item 1");
        assert_eq!(list.items[1].text, "");
        assert_eq!(list.items[2].text, "item 2");
        assert_eq!(list.items[3].text, "item 3");
    }

    #[test]
    fn test_insert_item_before_first_selection() {
        let mut board = board_with_a_short_list();
        let cmd = board.insert_item_before_current_selection();
        cmd.unwrap().finalize(&mut board);
        assert_eq!(board.get_current_selection_index(), 0);
        let list = board.current_list_mut().unwrap();
        assert_eq!(list.items.len(), 4);
        assert_eq!(list.items[0].text, "");
        assert_eq!(list.items[1].text, "item 1");
    }

    fn board_with_n_items(n: usize, selected: usize) -> Board {
        Board {
            lists: vec![BoardList {
                items: (0..n)
                    .map(|i| BoardItem::new(&format!("item {i}")))
                    .collect(),
                selected_item_index: Some(selected),
                state: RefCell::new(ListState::default().with_selected(Some(selected))),
                ..Default::default()
            }],
            current_list: Some(0),
            ..Default::default()
        }
    }

    #[test]
    fn test_item_number_width_matches_visible_range_not_total_items() {
        let board = board_with_n_items(20, 9);
        // Each task takes three rows, so nine rows fit three of them.
        let on_screen = board.visible_item_bounds(0, &board.shown_items(0), 20, 9);
        assert_eq!(on_screen, 7..10);
        assert_eq!(item_number_width(&board.shown_items(0), &on_screen), 2);
    }

    #[test]
    fn test_item_number_width_stays_single_digit_when_visible_range_is_small() {
        let board = board_with_n_items(20, 0);
        let on_screen = board.visible_item_bounds(0, &board.shown_items(0), 20, 9);
        assert_eq!(on_screen, 0..3);
        assert_eq!(item_number_width(&board.shown_items(0), &on_screen), 1);
    }

    #[test]
    fn only_the_tasks_on_screen_are_styled() {
        let mut board = board_with_n_items(20, 9);
        board.lists[0].width = 20;
        let items = board.render_items(0, &board.shown_items(0), 7..10);
        let styled: Vec<usize> = (0..items.len())
            .filter(|index| items[*index].height() > 0)
            .collect();
        assert_eq!(styled, [7, 8, 9]);
    }

    fn board_with_divider(titles: &str, divider: Option<usize>, cursor: usize) -> Board {
        let items = titles
            .chars()
            .map(|title| BoardItem::new(&title.to_string()));
        let mut list = list_of(items.collect());
        list.divider = divider;
        list.set_selection_index(cursor);
        list.set_selection();
        Board {
            lists: vec![
                list,
                list_of(vec![BoardItem::new("x"), BoardItem::new("y")]),
            ],
            current_list: Some(0),
            show_dividers: true,
            ..Default::default()
        }
    }

    /// The list's titles in one string, with a `|` for a placed divider.
    fn rows(list: &BoardList) -> String {
        let mut rows: Vec<&str> = list.items.iter().map(|item| item.text.as_str()).collect();
        if let Some(divider) = list.divider {
            rows.insert(divider, "|");
        }
        rows.concat()
    }

    fn apply_checking_undo(board: &mut Board, cmd: Option<Box<dyn Command>>) {
        let Some(mut cmd) = cmd else {
            return;
        };
        let all_rows = |board: &Board| board.lists.iter().map(rows).collect::<Vec<_>>();
        let before = all_rows(board);
        let clipboard = || "p".to_string();
        cmd.apply(&mut Context::from_board(board).with_clipboard(clipboard()));
        let after = all_rows(board);
        cmd.revert(&mut Context::from_board(board).with_clipboard(clipboard()));
        assert_eq!(all_rows(board), before);
        cmd.apply(&mut Context::from_board(board).with_clipboard(clipboard()));
        assert_eq!(all_rows(board), after);
    }

    /// Moves the marked rows of a list whose divider is an ordinary row.
    fn move_rows(rows: &str, is_marked: impl Fn(char) -> bool, cursor: char, down: bool) -> String {
        let is_moving = |row: &char| is_marked(*row);
        let block: String = rows.chars().filter(is_moving).collect();
        let others = |text: &str| -> String { text.chars().filter(|r| !is_moving(r)).collect() };
        let split_at = if let Some(start) = rows.find(&block) {
            let last_start = rows.len() - block.len();
            if down {
                (start + 1).min(last_start)
            } else {
                start.saturating_sub(1)
            }
        } else {
            others(&rows[..rows.find(cursor).unwrap()]).len()
        };
        let others = others(rows);
        format!("{}{block}{}", &others[..split_at], &others[split_at..])
    }

    #[test]
    fn a_shown_divider_moves_past_tasks_like_a_row() {
        let titles = "abcde";
        let placed = (0..=titles.len()).map(Some);
        for divider in placed.chain([None]) {
            for cursor in 0..titles.len() {
                for marks in 0..1usize << titles.len() {
                    for down in [false, true] {
                        let mut board = board_with_divider(titles, divider, cursor);
                        for (index, item) in board.lists[0].items.iter_mut().enumerate() {
                            item.marked = marks >> index & 1 == 1;
                        }
                        let moving: String = match marks {
                            0 => titles[cursor..=cursor].to_string(),
                            _ => (0..titles.len())
                                .filter(|index| marks >> index & 1 == 1)
                                .map(|index| &titles[index..=index])
                                .collect(),
                        };
                        let before = rows(&board.lists[0]);
                        let cursor_title = titles.as_bytes()[cursor] as char;
                        let expected =
                            move_rows(&before, |row| moving.contains(row), cursor_title, down);

                        let cmd = if down {
                            board.deprioritize_selected_item()
                        } else {
                            board.prioritize_selected_item()
                        };
                        apply_checking_undo(&mut board, cmd);

                        let after = rows(&board.lists[0]);
                        assert_eq!(after, expected, "{moving} from {before}, down: {down}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_hidden_divider_takes_no_step_to_cross() {
        let mut board = board_with_divider("abcd", Some(2), 1);
        board.show_dividers = false;
        let cmd = board.deprioritize_selected_item();
        apply_checking_undo(&mut board, cmd);
        assert_eq!(rows(&board.lists[0]), "a|cbd");
        let cmd = board.prioritize_selected_item();
        apply_checking_undo(&mut board, cmd);
        assert_eq!(rows(&board.lists[0]), "a|bcd");
    }

    #[test]
    fn moves_never_cross_a_divider_that_was_not_placed() {
        let board = board_with_divider("abc", None, 2);
        assert!(board.deprioritize_selected_item().is_none());
        assert!(board.deprioritize_selected_item_by_a_page().is_none());
        assert_eq!(rows(&board.lists[0]), "abc");
    }

    #[test]
    fn a_page_move_crosses_the_divider_even_with_no_task_beyond_it() {
        let mut board = board_with_divider("abc", Some(3), 2);
        let cmd = board.deprioritize_selected_item_by_a_page();
        apply_checking_undo(&mut board, cmd);
        assert_eq!(rows(&board.lists[0]), "ab|c");
    }

    #[test]
    fn a_page_move_passes_the_divider_and_the_tasks_beyond_it() {
        for (titles, expected) in [("abc", "a|cb"), ("abcd", "a|cdb")] {
            let mut board = board_with_divider(titles, Some(2), 1);
            board.column_item_areas = vec![Rect::default(), Rect::new(0, 0, 40, 30)];
            let cmd = board.deprioritize_selected_item_by_a_page();
            apply_checking_undo(&mut board, cmd);
            assert_eq!(rows(&board.lists[0]), expected);
        }
        let mut board = board_with_divider("abc", Some(1), 1);
        board.column_item_areas = vec![Rect::default(), Rect::new(0, 0, 40, 30)];
        let cmd = board.prioritize_selected_item_by_a_page();
        apply_checking_undo(&mut board, cmd);
        assert_eq!(rows(&board.lists[0]), "ba|c");
    }

    #[test]
    fn a_placed_divider_keeps_its_spot_when_tasks_come_and_go() {
        type Action = fn(&mut Board) -> Option<Box<dyn Command>>;
        let cases: [(&str, Action, usize, &str, &str); 9] = [
            ("delete above", Board::delete_selected_item, 1, "a|cd", "xy"),
            ("delete below", Board::delete_selected_item, 2, "ab|d", "xy"),
            ("cut above", Board::cut_selected_item, 0, "b|cd", "xy"),
            ("paste above", Board::paste_item, 1, "abp|cd", "xy"),
            ("paste below", Board::paste_item, 2, "ab|cpd", "xy"),
            (
                "to next list",
                |b| b.move_to_next_list(1),
                1,
                "a|cd",
                "xb|y",
            ),
            ("to its top", |b| b.move_to_next_list(0), 1, "a|cd", "bx|y"),
            ("from below", |b| b.move_to_next_list(1), 2, "ab|d", "x|cy"),
            ("sweep", Board::collect_done_items, 0, "a|d", "cbx|y"),
        ];
        for (name, action, cursor, expected, expected_next) in cases {
            let mut board = board_with_divider("abcd", Some(2), cursor);
            board.lists[1].divider = Some(1);
            if name == "sweep" {
                board.lists[0].items[1].done = true;
                board.lists[0].items[2].done = true;
            }
            if !name.starts_with("to ") && !name.starts_with("from") && name != "sweep" {
                board.lists[1].divider = None;
            }
            let cmd = action(&mut board);
            apply_checking_undo(&mut board, cmd);
            assert_eq!(rows(&board.lists[0]), expected, "{name}");
            assert_eq!(rows(&board.lists[1]), expected_next, "{name}");
        }
    }

    #[test]
    fn a_new_task_goes_on_the_selected_task_s_side_of_the_divider() {
        let insert_after = Board::insert_item_to_current_list;
        let insert_before = Board::insert_item_before_current_selection;
        for (insert, cursor, divider_after) in [
            (insert_after as fn(&mut Board) -> _, 1, 3),
            (insert_after, 2, 2),
            (insert_before, 1, 3),
            (insert_before, 2, 2),
        ] {
            let mut board = board_with_divider("abcd", Some(2), cursor);
            let staged = insert(&mut board).unwrap();
            assert_eq!(board.lists[0].divider, Some(divider_after));
            let mut cmd = staged.to_cmd();
            cmd.revert(&mut Context::from_board(&mut board));
            assert_eq!(rows(&board.lists[0]), "ab|cd");
            cmd.apply(&mut Context::from_board(&mut board));
            assert_eq!(board.lists[0].divider, Some(divider_after));
        }
    }

    #[test]
    fn placing_the_divider_twice_sends_it_back_to_the_end() {
        let mut board = board_with_divider("abc", None, 1);
        let cmd = board.place_divider();
        apply_checking_undo(&mut board, cmd);
        assert_eq!(rows(&board.lists[0]), "ab|c");
        board.show_dividers = false;
        assert!(board.place_divider().is_none());
        board.show_dividers = true;
        let cmd = board.place_divider();
        apply_checking_undo(&mut board, cmd);
        assert_eq!(rows(&board.lists[0]), "abc");
    }

    fn divider_rows(board: &mut Board, edit_rect: Option<Rect>) -> Vec<u16> {
        let mut terminal = Terminal::new(TestBackend::new(54, 17)).unwrap();
        let frame = terminal
            .draw(|frame| {
                board.draw(frame, frame.area());
                if let Some(rect) = edit_rect {
                    board.render_items_below_edit(frame, rect);
                }
            })
            .unwrap();
        let column = board.column_item_areas[1];
        let is_line = |y: &u16| {
            (column.left()..column.right()).all(|x| frame.buffer[(x, *y)].symbol() == "─")
        };
        (0..17).filter(is_line).collect()
    }

    #[test]
    fn the_divider_takes_the_empty_row_under_its_task() {
        // Tasks take three rows each, from row 3 on.
        for (divider, row) in [(Some(0), 2), (Some(1), 5), (Some(2), 8), (None, 11)] {
            let mut board = board_with_divider("abc", divider, 0);
            board.lists.truncate(1);
            assert_eq!(divider_rows(&mut board, None), [row], "{divider:?}");
            board.show_dividers = false;
            assert_eq!(divider_rows(&mut board, None), [0; 0], "{divider:?}");
        }
    }

    fn dimmed_titles(board: &mut Board, edit_rect: Option<Rect>) -> String {
        let mut terminal = Terminal::new(TestBackend::new(54, 30)).unwrap();
        let frame = terminal
            .draw(|frame| {
                board.draw(frame, frame.area());
                if let Some(rect) = edit_rect {
                    board.render_items_below_edit(frame, rect);
                }
            })
            .unwrap();
        let column = board.column_item_areas[1];
        let mut dimmed = String::new();
        for title in column
            .rows()
            .filter(|row| frame.buffer[(row.x, row.y)].symbol() == "▍")
        {
            let task = Rect::new(title.x, title.y - 1, title.width, 3);
            let is_dim = |position| frame.buffer[position].modifier.contains(Modifier::DIM);
            let mut texts = task
                .positions()
                .filter(|p| !" ─".contains(frame.buffer[*p].symbol()));
            let name = frame.buffer[(title.x + 1, title.y)].symbol();
            if is_dim((title.x, title.y).into()) {
                assert!(texts.all(is_dim), "{name} is only partly dimmed");
                dimmed.push_str(name);
            } else {
                assert!(!texts.any(is_dim), "{name} is partly dimmed");
            }
        }
        dimmed
    }

    #[test]
    fn everything_under_a_shown_divider_is_dimmed() {
        for (divider, expected) in [
            (Some(0), "abcd"),
            (Some(2), "cd"),
            (Some(4), ""),
            (None, ""),
        ] {
            let mut board = board_with_divider("abcd", divider, 2);
            board.lists[0].items[1].status = Some("running tests".to_string());
            board.lists[0].items[3].status = Some("running tests".to_string());
            assert_eq!(dimmed_titles(&mut board, None), expected, "{divider:?}");
            board.show_dividers = false;
            assert_eq!(dimmed_titles(&mut board, None), "", "{divider:?}");
        }
    }

    #[test]
    fn tasks_under_the_divider_stay_dimmed_while_editing_above_it() {
        let mut board = board_with_divider("abcd", Some(2), 0);
        board.editing_item_index = Some(0);
        let edit_rect = Rect::new(4, 4, 40, 2);
        assert_eq!(dimmed_titles(&mut board, Some(edit_rect)), "cd");
    }

    #[test]
    fn a_divider_out_of_view_is_not_drawn() {
        let mut board = board_with_divider("abcdefgh", Some(1), 7);
        assert_eq!(divider_rows(&mut board, None), [0; 0]);
        let mut board = board_with_divider("abcdefgh", None, 0);
        assert_eq!(divider_rows(&mut board, None), [0; 0]);
    }

    #[test]
    fn a_search_draws_the_divider_between_its_matches() {
        let mut board = board_with_divider("abab", Some(3), 0);
        board.filter = "a".to_string();
        assert_eq!(divider_rows(&mut board, None), [8]);
        board.filter = "b".to_string();
        assert_eq!(divider_rows(&mut board, None), [5]);
    }

    #[test]
    fn the_divider_moves_down_with_a_growing_title_while_editing() {
        for (divider, row) in [(Some(1), 5), (Some(2), 10), (Some(3), 13), (None, 13)] {
            let mut board = board_with_divider("abc", divider, 1);
            board.editing_item_index = Some(1);
            // Three title rows and the empty one, under the header in row 6.
            let edit_rect = Rect::new(4, 7, 40, 4);
            assert_eq!(
                divider_rows(&mut board, Some(edit_rect)),
                [row],
                "{divider:?}"
            );
        }
    }

    /// Nine tasks, so that every item number is one digit wide.
    fn board_taller_than_its_area(filter: &str) -> Board {
        let mut board = board_with_n_items(9, 0);
        for (index, item) in board.lists[0].items.iter_mut().enumerate() {
            item.id = format!("id{index}");
            item.text = "word ".repeat(1 + index * 7 % 23);
        }
        board.filter = filter.to_string();
        board
    }

    #[test]
    fn leaving_out_tasks_off_screen_draws_the_same_list() {
        for filter in ["", "word word word"] {
            let mut board = board_taller_than_its_area(filter);
            let shown = board.shown_items(0);
            let last = shown.len() - 1;
            let mut terminal = Terminal::new(TestBackend::new(54, 17)).unwrap();
            let mut state_with_all_styled = ListState::default();
            for selected in [0, 1, last, last - 1, last / 2, 2, last, 0] {
                board.lists[0].set_selection_index(selected);
                board.lists[0].set_selection();
                state_with_all_styled.select(Some(selected));

                terminal
                    .draw(|frame| {
                        board.draw(frame, frame.area());
                        let drawn = frame.buffer_mut().clone();
                        let items = board.render_items(0, &shown, 0..shown.len());
                        let area = board.column_item_areas[1];
                        frame.render_widget(ratatui::widgets::Clear, area);
                        let styles = &board.config.styles;
                        render_list(frame, area, &mut state_with_all_styled, items, styles, true);
                        assert_eq!(*frame.buffer_mut(), drawn, "{filter:?}, {selected}");
                    })
                    .unwrap();
                assert_eq!(
                    board.lists[0].state.borrow().offset(),
                    state_with_all_styled.offset()
                );
            }
        }
    }

    #[test]
    fn test_delete_item() {
        let mut board = board_with_a_short_list();
        let cmd = board.delete_selected_item();
        cmd.unwrap().apply(&mut Context::from_board(&mut board));
        assert_eq!(board.get_current_selection_index(), 0);
        assert_eq!(board.current_list_mut().unwrap().items.len(), 2);
    }

    #[test]
    fn test_yank_and_paste() {
        let mut board = boards_with_two_short_lists();
        let v = {
            let cmd = board.yank_selected_item();
            let mut context = Context::from_board(&mut board);
            cmd.unwrap().apply(&mut context);
            let clipboard_content = context.clipboard.unwrap();
            assert_eq!(clipboard_content, "list 1 item 1");
            clipboard_content
        };
        {
            board.move_right();
            let cmd = board.paste_item();
            cmd.unwrap()
                .apply(&mut Context::from_board(&mut board).with_clipboard(v));
        }
        assert_eq!(board.current_list_mut().unwrap().items.len(), 4);
    }

    #[test]
    fn test_shuffle_list_forward() {
        let mut board = board_with_empty_lists();
        board.current_list = Some(1);
        let cmd = board.shuffle_list_forward();
        assert!(cmd.is_some());
        cmd.unwrap().apply(&mut Context::from_board(&mut board));
        assert_eq!(board.current_list, Some(0));
    }

    #[test]
    fn test_shuffle_list_forward_at_start() {
        let mut board = board_with_empty_lists();
        board.current_list = Some(0);
        let cmd = board.shuffle_list_forward();
        assert!(cmd.is_none());
    }

    #[test]
    fn test_shuffle_list_back() {
        let mut board = board_with_empty_lists();
        board.current_list = Some(0);
        let cmd = board.shuffle_list_back();
        assert!(cmd.is_some());
        cmd.unwrap().apply(&mut Context::from_board(&mut board));
        assert_eq!(board.current_list, Some(1));
    }

    #[test]
    fn test_shuffle_list_back_at_end() {
        let mut board = board_with_empty_lists();
        board.current_list = Some(board.lists.len() - 1);
        let cmd = board.shuffle_list_back();
        assert!(cmd.is_none());
    }
}
