use crate::{BoardItem, BoardList, board::Board};

#[derive(Clone)]
pub struct SelectionBookmark {
    pub list: Option<usize>,
    pub item: Option<usize>,
}

pub struct Context<'a> {
    pub board: &'a mut Board,
    pub clipboard: Option<String>,
}

impl SelectionBookmark {
    pub fn select(&self, board: &mut Board) {
        self.select_with_offset(board, 0);
    }
    pub fn select_with_offset(&self, board: &mut Board, offset: i32) {
        if let Some(list) = self.list {
            if list < board.lists.len() {
                board.current_list = Some(list);
                if let Some(item) = self.item {
                    if (item as i32 + offset) >= 0 {
                        let item = (item as i32 + offset) as usize;
                        if item < board.lists[list].items.len() {
                            board.lists[list].selected_item_index = Some(item);
                            board.lists[list].set_selection();
                        }
                    } else {
                        board.lists[list].selected_item_index = None;
                    }
                } else {
                    board.lists[list].selected_item_index = None;
                }
            } else {
                board.current_list = None;
            }
        }
    }
}

pub trait Command {
    fn apply(&mut self, context: &mut Context);
    fn revert(&mut self, context: &mut Context);
}

pub trait StagedCommand: Command {
    fn finalize(&mut self, board: &mut Board) -> bool;
    fn to_cmd(&self) -> Box<dyn Command>;
}

#[derive(Clone)]
pub struct ChangeTextCommand {
    pub list: usize,
    pub item: usize,
    pub old: String,
    pub new: String,
    pub bookmark: SelectionBookmark,
}

impl Command for ChangeTextCommand {
    fn apply(&mut self, context: &mut Context) {
        let item = &mut context.board.lists[self.list].items[self.item];
        // A cancelled edit is reverted too, and must not count as a change.
        if item.text != self.new {
            item.text = self.new.clone();
            item.touch();
        }
        self.bookmark.select(context.board);
    }
    fn revert(&mut self, context: &mut Context) {
        let item = &mut context.board.lists[self.list].items[self.item];
        if item.text != self.old {
            item.text = self.old.clone();
            item.touch();
        }
        self.bookmark.select(context.board);
    }
}

impl StagedCommand for ChangeTextCommand {
    fn finalize(&mut self, board: &mut Board) -> bool {
        self.new = board.lists[self.list].items[self.item].text.clone();
        let changed = self.new != self.old;
        if changed {
            board.lists[self.list].items[self.item].touch();
        }
        changed
    }
    fn to_cmd(&self) -> Box<dyn Command> {
        Box::new(self.clone())
    }
}

#[derive(Clone)]
pub struct AddListCommand {
    pub list: usize,
    pub title: String,
    pub bookmark: SelectionBookmark,
}

impl Command for AddListCommand {
    fn apply(&mut self, context: &mut Context) {
        context.board.lists.insert(
            self.list,
            BoardList {
                name: self.title.clone(),
                ..Default::default()
            },
        );
        self.bookmark.select(context.board);
    }
    fn revert(&mut self, context: &mut Context) {
        context.board.lists.remove(self.list);
        self.bookmark.select(context.board);
    }
}

pub struct DeleteListCommand {
    pub list: usize,
    pub value: BoardList,
    pub bookmark: SelectionBookmark,
}

impl Command for DeleteListCommand {
    fn apply(&mut self, context: &mut Context) {
        self.value = context.board.lists.remove(self.list);
        self.bookmark.select(context.board);
    }
    fn revert(&mut self, context: &mut Context) {
        let mut restored = self.value.clone();
        for item in restored.items.iter_mut() {
            item.marked = false;
            // The save after the delete removed the files, so write them again.
            item.mark_dirty();
        }
        context.board.lists.insert(self.list, restored);
        if let Some(current_list) = context.board.current_list_mut() {
            current_list.clear_selection();
        }
        self.bookmark.select(context.board);
    }
}

impl StagedCommand for AddListCommand {
    fn finalize(&mut self, board: &mut Board) -> bool {
        self.title = board.lists[self.list].name.clone();
        !self.title.is_empty()
    }
    fn to_cmd(&self) -> Box<dyn Command> {
        Box::new(self.clone())
    }
}

#[derive(Clone)]
pub struct AddItemCommand {
    pub list: usize,
    pub item: usize,
    pub above_divider: bool,
    pub value: BoardItem,
    pub bookmark: SelectionBookmark,
}

impl Command for AddItemCommand {
    fn apply(&mut self, context: &mut Context) {
        let list = &mut context.board.lists[self.list];
        list.insert_item(self.item, self.value.clone(), self.above_divider);
        // The undo before this redo removed the task's file, so write it again.
        list.items[self.item].mark_dirty();
        self.bookmark.select(context.board);
    }
    fn revert(&mut self, context: &mut Context) {
        context.board.lists[self.list].remove_item(self.item);
        self.bookmark.select_with_offset(context.board, -1);
    }
}

impl StagedCommand for AddItemCommand {
    fn finalize(&mut self, board: &mut Board) -> bool {
        board.lists[self.list].items[self.item].touch();
        self.value = board.lists[self.list].items[self.item].clone();
        !self.value.text.is_empty()
    }
    fn to_cmd(&self) -> Box<dyn Command> {
        Box::new(self.clone())
    }
}

pub struct DeleteItemCommand {
    pub list: usize,
    pub item: usize,
    pub above_divider: bool,
    pub value: BoardItem,
    pub bookmark: SelectionBookmark,
}

impl Command for DeleteItemCommand {
    fn apply(&mut self, context: &mut Context) {
        self.value = context.board.lists[self.list].remove_item(self.item);
        context.board.lists[self.list].set_selection_index(self.item.saturating_sub(1));
        context.board.lists[self.list].set_selection();
    }
    fn revert(&mut self, context: &mut Context) {
        let list = &mut context.board.lists[self.list];
        list.insert_item(self.item, self.value.clone(), self.above_divider);
        // The save after the delete removed the task's file, so write it again.
        list.items[self.item].mark_dirty();
        list.items[self.item].marked = false;
        self.bookmark.select(context.board);
    }
}

pub struct ShuffleListCommand {
    pub from_index: usize,
    pub to_index: usize,
    pub bookmark: SelectionBookmark,
}

impl Command for ShuffleListCommand {
    fn apply(&mut self, context: &mut Context) {
        context.board.lists.swap(self.from_index, self.to_index);
        context.board.current_list = Some(self.to_index);
    }
    fn revert(&mut self, context: &mut Context) {
        context.board.lists.swap(self.to_index, self.from_index);
        self.bookmark.select(context.board);
    }
}

/// Moves the tasks as one block, in list order. Both lists can be the same one.
pub struct MoveTasksCommand {
    pub from_list: usize,
    /// Ascending.
    pub from_indices: Vec<usize>,
    pub to_list: usize,
    /// Where the block starts, counted once its tasks are taken out.
    pub to_index: usize,
    pub tasks_above_divider: usize,
    /// The block's side when it lands right at the divider of `to_list`.
    pub lands_above_divider: bool,
    pub cursor_in_block: usize,
    pub bookmark: SelectionBookmark,
}

impl Command for MoveTasksCommand {
    fn apply(&mut self, context: &mut Context) {
        let from_list = &mut context.board.lists[self.from_list];
        // Skip a stale redo: another window can change a list in between.
        if self.from_indices[self.from_indices.len() - 1] >= from_list.items.len() {
            return;
        }
        let mut block: Vec<BoardItem> = self
            .from_indices
            .iter()
            .rev()
            .map(|index| from_list.remove_item(*index))
            .collect();
        block.reverse();
        from_list.set_selection_index(self.from_indices[0].saturating_sub(1));
        from_list.set_selection();

        context.board.current_list = Some(self.to_list);
        let to_list = &mut context.board.lists[self.to_list];
        self.to_index = self.to_index.min(to_list.items.len());
        for (index, item) in (self.to_index..).zip(block) {
            to_list.insert_item(index, item, self.lands_above_divider);
        }
        to_list.set_selection_index(self.to_index + self.cursor_in_block);
        to_list.set_selection();
    }
    fn revert(&mut self, context: &mut Context) {
        let to_list = &mut context.board.lists[self.to_list];
        let block_end = self.to_index + self.from_indices.len();
        if block_end > to_list.items.len() {
            return;
        }
        let mut block: Vec<BoardItem> = (self.to_index..block_end)
            .rev()
            .map(|index| to_list.remove_item(index))
            .collect();
        block.reverse();
        to_list.set_selection_index(self.to_index.saturating_sub(1));
        to_list.set_selection();

        let from_list = &mut context.board.lists[self.from_list];
        for (position, (index, item)) in self.from_indices.iter().zip(block).enumerate() {
            from_list.insert_item(*index, item, position < self.tasks_above_divider);
        }
        self.bookmark.select(context.board);
    }
}

pub struct PlaceDividerCommand {
    pub list: usize,
    pub old: Option<usize>,
    pub new: Option<usize>,
    pub bookmark: SelectionBookmark,
}

impl PlaceDividerCommand {
    fn place(&self, divider: Option<usize>, board: &mut Board) {
        let list = &mut board.lists[self.list];
        // Another window can shorten the list between an undo and a redo.
        list.divider = divider.map(|tasks_above| tasks_above.min(list.items.len()));
        list.has_unsaved_divider = true;
        self.bookmark.select(board);
    }
}

impl Command for PlaceDividerCommand {
    fn apply(&mut self, context: &mut Context) {
        self.place(self.new, context.board);
    }
    fn revert(&mut self, context: &mut Context) {
        self.place(self.old, context.board);
    }
}

pub struct ToggleTasksCommand {
    pub list: usize,
    pub items: Vec<usize>,
    pub bookmark: SelectionBookmark,
}

impl ToggleTasksCommand {
    fn toggle(&self, board: &mut Board) {
        for index in &self.items {
            board.lists[self.list].items[*index].toggle();
        }
        self.bookmark.select(board);
    }
}

impl Command for ToggleTasksCommand {
    fn apply(&mut self, context: &mut Context) {
        self.toggle(context.board);
    }
    fn revert(&mut self, context: &mut Context) {
        self.toggle(context.board);
    }
}

pub struct YankItemCommand {
    pub list: usize,
    pub item: usize,
    pub value: BoardItem,
    pub last_clipboard: Option<String>,
}

impl Command for YankItemCommand {
    fn apply(&mut self, context: &mut Context) {
        self.value = context.board.lists[self.list].items[self.item].clone();
        self.last_clipboard = context.clipboard.clone();
        context.clipboard = Some(self.value.text.clone());
    }
    fn revert(&mut self, context: &mut Context) {
        context.clipboard = self.last_clipboard.clone();
    }
}

pub struct CutItemCommand {
    pub list: usize,
    pub item: usize,
    pub above_divider: bool,
    pub value: BoardItem,
    pub bookmark: SelectionBookmark,
    pub last_clipboard: Option<String>,
}

impl Command for CutItemCommand {
    fn apply(&mut self, context: &mut Context) {
        self.value = context.board.lists[self.list].remove_item(self.item);
        context.board.lists[self.list].set_selection_index(self.item.saturating_sub(1));
        context.board.lists[self.list].set_selection();
        self.last_clipboard = context.clipboard.clone();
        context.clipboard = Some(self.value.text.clone());
    }
    fn revert(&mut self, context: &mut Context) {
        let list = &mut context.board.lists[self.list];
        list.insert_item(self.item, self.value.clone(), self.above_divider);
        list.items[self.item].mark_dirty();
        list.items[self.item].marked = false;
        self.bookmark.select(context.board);
        context.clipboard = self.last_clipboard.clone();
    }
}

pub struct PasteItemCommand {
    pub list: usize,
    pub item: usize,
    pub above_divider: bool,
    pub bookmark: SelectionBookmark,
}

impl Command for PasteItemCommand {
    fn apply(&mut self, context: &mut Context) {
        let item = BoardItem::new(context.clipboard.as_ref().unwrap());
        context.board.lists[self.list].insert_item(self.item, item, self.above_divider);
        self.bookmark.select(context.board);
    }
    fn revert(&mut self, context: &mut Context) {
        context.board.lists[self.list].remove_item(self.item);
        self.bookmark.select_with_offset(context.board, -1);
    }
}

/// Stacks the done tasks onto the last list. `moves` has their places in the
/// order they're taken, so the last one ends up on top.
pub struct CollectDoneItemsCommand {
    pub moves: Vec<(usize, usize)>,
    /// Matches `moves` by index.
    pub above_divider: Vec<bool>,
    pub to_list: usize,
    pub bookmark: SelectionBookmark,
}

impl Command for CollectDoneItemsCommand {
    fn apply(&mut self, context: &mut Context) {
        let taken: Vec<BoardItem> = self
            .moves
            .iter()
            .map(|(list, index)| context.board.lists[*list].items[*index].clone())
            .collect();

        // From the end of each list, so that the indices to come stay valid.
        for (list, index) in self.moves.iter().rev() {
            context.board.lists[*list].remove_item(*index);
        }

        for item in taken {
            context.board.lists[self.to_list].insert_item(0, item, true);
        }

        clamp_selections(context.board);
        context.board.current_list = Some(self.to_list);
        context.board.lists[self.to_list].set_selection_index(0);
        context.board.lists[self.to_list].set_selection();
    }

    fn revert(&mut self, context: &mut Context) {
        // The first one taken is at the bottom, so this gives the order of
        // `moves`.
        let taken: Vec<BoardItem> = (0..self.moves.len())
            .rev()
            .map(|index| context.board.lists[self.to_list].remove_item(index))
            .collect();

        for (((list, index), above_divider), item) in
            self.moves.iter().zip(&self.above_divider).zip(taken)
        {
            context.board.lists[*list].insert_item(*index, item, *above_divider);
        }
        self.bookmark.select(context.board);
    }
}

/// A selection past the end of a shortened list panics where it's read.
fn clamp_selections(board: &mut Board) {
    for list in board.lists.iter_mut() {
        if let Some(index) = list.selected_item_index {
            list.set_selection_index(index);
        }
        let stale = list
            .state
            .borrow()
            .selected()
            .is_some_and(|index| index >= list.items.len());
        if stale {
            let index = list.selected_item_index;
            list.state.borrow_mut().select(index);
        }
    }
}
