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
    pub value: BoardItem,
    pub bookmark: SelectionBookmark,
}

impl Command for AddItemCommand {
    fn apply(&mut self, context: &mut Context) {
        let list = &mut context.board.lists[self.list];
        list.items.insert(self.item, self.value.clone());
        // The undo before this redo removed the task's file, so write it again.
        list.items[self.item].mark_dirty();
        self.bookmark.select(context.board);
    }
    fn revert(&mut self, context: &mut Context) {
        context.board.lists[self.list].items.remove(self.item);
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
    pub value: BoardItem,
    pub bookmark: SelectionBookmark,
}

impl Command for DeleteItemCommand {
    fn apply(&mut self, context: &mut Context) {
        self.value = context.board.lists[self.list].items.remove(self.item);
        context.board.lists[self.list].set_selection_index(self.item.saturating_sub(1));
        context.board.lists[self.list].set_selection();
    }
    fn revert(&mut self, context: &mut Context) {
        let list = &mut context.board.lists[self.list];
        list.items.insert(self.item, self.value.clone());
        // The save after the delete removed the task's file, so write it again.
        list.items[self.item].mark_dirty();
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

pub struct ShuffleItemCommand {
    pub list: usize,
    pub from_index: usize,
    pub to_index: usize,
    pub bookmark: SelectionBookmark,
}

impl Command for ShuffleItemCommand {
    fn apply(&mut self, context: &mut Context) {
        let current_list = &mut context.board.lists[self.list];
        let item = current_list.items.remove(self.from_index);
        current_list.items.insert(self.to_index, item);
        current_list.set_selection_index(self.to_index);
        current_list.set_selection();
    }
    fn revert(&mut self, context: &mut Context) {
        let current_list = &mut context.board.lists[self.list];
        let item = current_list.items.remove(self.to_index);
        current_list.items.insert(self.from_index, item);
        self.bookmark.select(context.board);
    }
}

pub struct MoveItemCommand {
    pub from_list: usize,
    pub from_index: usize,
    pub to_list: usize,
    pub to_index: usize,
    pub bookmark: SelectionBookmark,
}

impl Command for MoveItemCommand {
    fn apply(&mut self, context: &mut Context) {
        let current_list = &mut context.board.lists[self.from_list];
        if let Some(item) = current_list.items.get(self.from_index).cloned() {
            current_list.items.remove(self.from_index);
            // Selects the task above the moved one, instead of the first in the list.
            current_list.set_selection_index(self.from_index.saturating_sub(1));
            current_list.set_selection();

            context.board.current_list = Some(self.to_list);
            let current_list = &mut context.board.lists[self.to_list];
            if self.to_index < current_list.items.len() {
                current_list.items.insert(self.to_index, item);
                current_list.set_selection_index(self.to_index);
            } else {
                current_list.items.push(item);
                current_list.set_selection_index(current_list.items.len().saturating_sub(1));
            }
            self.to_index = current_list.selected_item_index.unwrap();
            // The item isn't marked dirty, since only board.toml says which list
            // it's in.
            current_list.set_selection();
        }
    }
    fn revert(&mut self, context: &mut Context) {
        let current_list = &mut context.board.lists[self.to_list];
        if let Some(item) = current_list.items.get(self.to_index).cloned() {
            current_list.items.remove(self.to_index);
            current_list.set_selection_index(self.to_index.saturating_sub(1));
            current_list.set_selection();

            context.board.current_list = Some(self.from_list);
            let current_list = &mut context.board.lists[self.from_list];
            current_list.items.insert(self.from_index, item);
        }
        self.bookmark.select(context.board);
    }
}

pub struct ToggleItemCommand {
    pub list: usize,
    pub item: usize,
    pub bookmark: SelectionBookmark,
}

impl Command for ToggleItemCommand {
    fn apply(&mut self, context: &mut Context) {
        let current_list = &mut context.board.lists[self.list];
        current_list.items[self.item].toggle();
        self.bookmark.select(context.board);
    }
    fn revert(&mut self, context: &mut Context) {
        let current_list = &mut context.board.lists[self.list];
        current_list.items[self.item].toggle();
        self.bookmark.select(context.board);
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
    pub value: BoardItem,
    pub bookmark: SelectionBookmark,
    pub last_clipboard: Option<String>,
}

impl Command for CutItemCommand {
    fn apply(&mut self, context: &mut Context) {
        self.value = context.board.lists[self.list].items.remove(self.item);
        context.board.lists[self.list].set_selection_index(self.item.saturating_sub(1));
        context.board.lists[self.list].set_selection();
        self.last_clipboard = context.clipboard.clone();
        context.clipboard = Some(self.value.text.clone());
    }
    fn revert(&mut self, context: &mut Context) {
        let list = &mut context.board.lists[self.list];
        list.items.insert(self.item, self.value.clone());
        list.items[self.item].mark_dirty();
        self.bookmark.select(context.board);
        context.clipboard = self.last_clipboard.clone();
    }
}

pub struct PasteItemCommand {
    pub list: usize,
    pub item: usize,
    pub bookmark: SelectionBookmark,
}

impl Command for PasteItemCommand {
    fn apply(&mut self, context: &mut Context) {
        context.board.lists[self.list].items.insert(
            self.item,
            BoardItem::new(&context.clipboard.as_ref().unwrap().clone()),
        );
        self.bookmark.select(context.board);
    }
    fn revert(&mut self, context: &mut Context) {
        context.board.lists[self.list].items.remove(self.item);
        self.bookmark.select_with_offset(context.board, -1);
    }
}

/// Stacks the done tasks onto the last list. `moves` has their places in the
/// order they're taken, so the last one ends up on top.
pub struct CollectDoneItemsCommand {
    pub moves: Vec<(usize, usize)>,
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
            context.board.lists[*list].items.remove(*index);
        }

        for item in taken {
            context.board.lists[self.to_list].items.insert(0, item);
        }

        clamp_selections(context.board);
        context.board.current_list = Some(self.to_list);
        context.board.lists[self.to_list].set_selection_index(0);
        context.board.lists[self.to_list].set_selection();
    }

    fn revert(&mut self, context: &mut Context) {
        let mut taken: Vec<BoardItem> = context.board.lists[self.to_list]
            .items
            .drain(0..self.moves.len())
            .collect();
        // The first one taken is at the bottom, so this gives the order of
        // `moves`.
        taken.reverse();

        for ((list, index), item) in self.moves.iter().zip(taken) {
            context.board.lists[*list].items.insert(*index, item);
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
