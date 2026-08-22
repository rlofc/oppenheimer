use crate::{board::Board, BoardItem, BoardList};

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
        // Guarded so that reverting a cancelled (no-op) edit - old == new -
        // doesn't spuriously mark the item dirty/modified.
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
        // The list's task files were removed by the delete's orphan-sweep
        // on the previous save; force them all to be rewritten now that
        // the list is back.
        for item in restored.items.iter_mut() {
            item.mark_dirty();
        }
        context.board.lists.insert(self.list, restored);
        if let Some(current_list) = context.board.current_list_mut() {
            current_list.clear_selection();
        }
        // board.current_list = Some(self.list);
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
        // Only reached on redo; the item's file may have been removed by
        // the undo's orphan-sweep, so force it to be rewritten.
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
        // The item's file was removed by the delete's orphan-sweep on the
        // previous save; force it to be rewritten now that it's back.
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
        current_list.items.swap(self.from_index, self.to_index);
        current_list.set_selection_index(self.to_index);
        current_list.set_selection();
    }
    fn revert(&mut self, context: &mut Context) {
        let current_list = &mut context.board.lists[self.list];
        current_list.items.swap(self.to_index, self.from_index);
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
            // Leave the list we're moving out of with a sensible selection
            // near where the moved item was, instead of resetting to the
            // first item - `remove_item` always clears to none, which
            // `set_selection` then defaults to index 0.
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
            // List membership lives only in board.toml, which every save
            // writes fresh regardless - the task file itself doesn't need
            // to be touched/rewritten just because the item moved lists.
            current_list.set_selection();
        }
    }
    fn revert(&mut self, context: &mut Context) {
        let current_list = &mut context.board.lists[self.to_list];
        if let Some(item) = current_list.items.get(self.to_index).cloned() {
            current_list.items.remove(self.to_index);
            // Same as in apply: leave the list we're undoing the move out
            // of with a sensible nearby selection, not a stale/reset one.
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
