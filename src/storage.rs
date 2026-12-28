use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};
use serde_derive::{Deserialize, Serialize};

use crate::config::IdConfig;
use crate::ids;
use crate::{App, Board, BoardItem, BoardList};

const BOARD_META_FILE: &str = "board.toml";

#[derive(Default, Serialize, Deserialize)]
struct BoardMeta {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    show_dividers: bool,
    #[serde(default, rename = "list")]
    lists: Vec<ListMeta>,
}

#[derive(Default, Serialize, Deserialize)]
struct ListMeta {
    name: String,
    /// The id of the task right above the divider, empty when it's on top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    divider_after: Option<String>,
    #[serde(default)]
    items: Vec<String>,
}

impl ListMeta {
    /// A divider under a task that's gone goes to the end, like an unplaced
    /// one.
    fn place_divider_in(&self, list: &mut BoardList) {
        let tasks_above = match self.divider_after.as_deref() {
            None => None,
            Some("") => Some(0),
            Some(anchor) => {
                let last_above = self.items.iter().position(|id| id == anchor);
                last_above.map(|index| index + 1)
            }
        };
        match tasks_above {
            Some(count) => {
                let (ids_above, ids_below) = self.items.split_at(count);
                list.place_divider_between(ids_above, ids_below);
            }
            None => list.divider = None,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct TaskFrontMatter {
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    modified_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    closed_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    claimed: Option<String>,
}

pub(crate) fn extract_tags(text: &str) -> Vec<String> {
    let mut tags: Vec<String> = text
        .split_whitespace()
        .filter_map(|token| token.strip_prefix('#'))
        .filter(|tag| !tag.is_empty())
        .map(|tag| tag.to_string())
        .collect();
    tags.sort();
    tags.dedup();
    tags
}

fn atomic_write(path: &Path, contents: &str) -> std::io::Result<()> {
    let tmp_path = path.with_extension("tmp");
    fs::write(&tmp_path, contents)?;
    fs::rename(tmp_path, path)
}

fn split_frontmatter(raw: &str) -> (Option<&str>, &str) {
    let Some(rest) = raw.strip_prefix("+++\n") else {
        return (None, raw);
    };
    if let Some(end) = rest.find("\n+++\n") {
        (Some(&rest[..end]), &rest[end + 5..])
    } else if let Some(end) = rest.find("\n+++") {
        (Some(&rest[..end]), "")
    } else {
        (None, raw)
    }
}

fn load_task_file(path: &Path, id: &str) -> BoardItem {
    let raw = fs::read_to_string(path).unwrap_or_default();
    let (frontmatter, body) = split_frontmatter(&raw);
    let front: TaskFrontMatter = frontmatter
        .and_then(|f| toml::from_str(f).ok())
        .unwrap_or_default();

    let mut text = String::new();
    let mut content_lines: Vec<&str> = Vec::new();
    let mut found_title = false;
    for line in body.lines() {
        if !found_title {
            if let Some(stripped) = line.strip_prefix("# ") {
                text = stripped.to_string();
                found_title = true;
            } else if line.trim().is_empty() {
                continue;
            } else {
                text = line.to_string();
                found_title = true;
            }
        } else {
            content_lines.push(line);
        }
    }
    while content_lines.first().is_some_and(|l| l.is_empty()) {
        content_lines.remove(0);
    }
    let content = content_lines.join("\n").trim_end().to_string();

    BoardItem {
        text,
        done: front.done,
        board: None,
        id: id.to_string(),
        content,
        created_at: front.created_at,
        modified_at: front.modified_at,
        closed_at: front.closed_at,
        claimed: front.claimed,
        dirty: false,
        status: None,
        marked: false,
        read_at_mtime: None,
    }
}

fn write_task_file(path: &Path, item: &BoardItem) -> std::io::Result<()> {
    let front = TaskFrontMatter {
        tags: extract_tags(&item.text),
        done: item.done,
        created_at: item.created_at,
        modified_at: item.modified_at,
        closed_at: item.closed_at,
        claimed: item.claimed.clone(),
    };
    let front_toml = toml::to_string_pretty(&front).unwrap_or_default();
    let title = item.text.replace('\n', " ");
    let mut out = format!("+++\n{front_toml}+++\n# {title}\n");
    if !item.content.is_empty() {
        out.push('\n');
        out.push_str(&item.content);
        out.push('\n');
    }
    atomic_write(path, &out)
}

/// Leaves board.toml alone, since an open session may save it at the same time.
/// That session then adopts the file as an orphan.
pub(crate) fn write_new_task(
    dir: &Path,
    title: &str,
    content: String,
    id_config: &IdConfig,
) -> std::io::Result<std::path::PathBuf> {
    fs::create_dir_all(dir)?;
    let mut item = BoardItem::new(title);
    item.id = ids::unique_in(dir, id_config);
    item.content = content;
    let path = dir.join(format!("{}.md", item.id));
    write_task_file(&path, &item)?;
    Ok(path)
}

/// The task file wins, since other processes edit it too. An item without one
/// stays as it is.
pub(crate) fn refresh_item_from_disk(dir: &Path, item: &mut BoardItem) {
    let Some(fresh) = load_fresh_for_refresh(dir, item) else {
        return;
    };
    let text = fresh.text.clone();
    apply_refreshed_content(item, fresh);
    item.text = text;
}

/// Keeps `item.text`, which can hold a title that's still being typed.
pub(crate) fn refresh_item_content_from_disk(dir: &Path, item: &mut BoardItem) {
    let Some(fresh) = load_fresh_for_refresh(dir, item) else {
        return;
    };
    apply_refreshed_content(item, fresh);
}

/// How long after a change a file's modification time is trusted. Two quick
/// writes can share one, so a file changed more recently is read again.
const MTIME_SETTLES_AFTER: Duration = Duration::from_secs(2);

fn is_settled(mtime: &SystemTime) -> bool {
    mtime.elapsed().is_ok_and(|age| age > MTIME_SETTLES_AFTER)
}

fn task_file_mtime(dir: &Path, item: &BoardItem) -> Option<SystemTime> {
    let path = dir.join(format!("{}.md", item.id));
    fs::metadata(path).and_then(|file| file.modified()).ok()
}

fn load_fresh_for_refresh(dir: &Path, item: &BoardItem) -> Option<BoardItem> {
    if item.id.is_empty() {
        return None;
    }
    let path = dir.join(format!("{}.md", item.id));
    if !path.exists() {
        return None;
    }
    Some(load_task_file(&path, &item.id))
}

fn apply_refreshed_content(item: &mut BoardItem, fresh: BoardItem) {
    item.content = fresh.content;
    item.done = fresh.done;
    item.created_at = fresh.created_at;
    item.modified_at = fresh.modified_at;
    item.closed_at = fresh.closed_at;
    item.claimed = fresh.claimed;
}

pub(crate) fn find_item(lists: &[BoardList], id: &str) -> Option<(usize, usize)> {
    lists.iter().enumerate().find_map(|(list_index, list)| {
        let item_index = list.items.iter().position(|item| item.id == id)?;
        Some((list_index, item_index))
    })
}

fn read_board_meta(dir: &Path) -> BoardMeta {
    fs::read_to_string(dir.join(BOARD_META_FILE))
        .ok()
        .and_then(|s| toml::from_str(&s).ok())
        .unwrap_or_default()
}

fn list_membership(meta: &BoardMeta) -> HashMap<String, String> {
    meta.lists
        .iter()
        .flat_map(|list| list.items.iter().map(|id| (id.clone(), list.name.clone())))
        .collect()
}

fn remove_keeping_cursor(list: &mut BoardList, index: usize) -> BoardItem {
    let item = list.remove_item(index);
    if let Some(selected) = list.selected_item_index {
        let shifted_up = index < selected;
        list.set_selection_index(if shifted_up { selected - 1 } else { selected });
        sync_visible_cursor(list);
    }
    item
}

fn insert_keeping_cursor(list: &mut BoardList, index: usize, item: BoardItem) {
    list.insert_item(index, item, false);
    if let Some(selected) = list.selected_item_index {
        if index <= selected {
            list.selected_item_index = Some(selected + 1);
        }
        sync_visible_cursor(list);
    }
}

/// Only the current list shows its cursor, so leave hidden ones hidden.
fn sync_visible_cursor(list: &BoardList) {
    let mut state = list.state.borrow_mut();
    if state.selected().is_some() {
        state.select(list.selected_item_index);
    }
}

/// A divider just placed here wins over one that another process placed.
fn merge_external_dividers(board: &mut Board, disk_meta: &BoardMeta) {
    if disk_meta.show_dividers != board.synced_show_dividers {
        board.show_dividers = disk_meta.show_dividers;
        board.synced_show_dividers = disk_meta.show_dividers;
    }
    for list in &mut board.lists {
        let mut same_name = disk_meta.lists.iter().filter(|disk| disk.name == list.name);
        let (Some(disk_list), None) = (same_name.next(), same_name.next()) else {
            continue;
        };
        if disk_list.divider_after == list.synced_divider_anchor {
            continue;
        }
        if !list.has_unsaved_divider {
            disk_list.place_divider_in(list);
        }
        list.synced_divider_anchor = disk_list.divider_after.clone();
    }
}

fn write_board_meta(dir: &Path, meta: &BoardMeta) -> std::io::Result<()> {
    let contents = toml::to_string_pretty(meta).unwrap_or_default();
    atomic_write(&dir.join(BOARD_META_FILE), &contents)
}

impl App {
    /// Returns whether it found orphan tasks, which board.toml still has to
    /// list.
    pub fn load_board_from_root(&mut self) -> bool {
        let dir = self.board_dir.clone();
        self.load_board_into(&dir, 0)
    }

    fn load_board_into(&mut self, dir: &Path, board_index: usize) -> bool {
        let meta = read_board_meta(dir);
        self.synced_list_membership
            .insert(board_index, list_membership(&meta));
        let mut referenced_ids: HashSet<String> = HashSet::new();
        for list_meta in &meta.lists {
            referenced_ids.extend(list_meta.items.iter().cloned());
        }

        let mut found_orphans = false;
        self.boards[board_index].show_dividers = meta.show_dividers;
        self.boards[board_index].synced_show_dividers = meta.show_dividers;

        for list_meta in meta.lists {
            let mut list = BoardList {
                name: list_meta.name.clone(),
                ..Default::default()
            };
            for id in &list_meta.items {
                self.known_task_ids.insert(id.clone());
                let task_path = dir.join(format!("{id}.md"));
                let mut item = load_task_file(&task_path, id);
                let sub_dir = dir.join(id);
                if sub_dir.is_dir() {
                    self.boards
                        .push(Board::default().with_config(self.config.board_config.clone()));
                    let sub_index = self.boards.len() - 1;
                    item.board = Some(sub_index);
                    if self.load_board_into(&sub_dir, sub_index) {
                        found_orphans = true;
                    }
                }
                list.items.push(item);
            }
            list_meta.place_divider_in(&mut list);
            list.synced_divider_anchor = list_meta.divider_after;
            self.boards[board_index].lists.push(list);
        }

        // A task file that no list names is an orphan. Show it instead of
        // losing it.
        let mut orphan_items: Vec<BoardItem> = Vec::new();
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("md") {
                    continue;
                }
                let Some(id) = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(str::to_string)
                else {
                    continue;
                };
                if referenced_ids.contains(&id) {
                    continue;
                }
                self.known_task_ids.insert(id.clone());
                let mut item = load_task_file(&path, &id);
                let sub_dir = dir.join(&id);
                if sub_dir.is_dir() {
                    self.boards
                        .push(Board::default().with_config(self.config.board_config.clone()));
                    let sub_index = self.boards.len() - 1;
                    item.board = Some(sub_index);
                    if self.load_board_into(&sub_dir, sub_index) {
                        found_orphans = true;
                    }
                }
                orphan_items.push(item);
            }
        }
        if !orphan_items.is_empty() {
            self.fold_into_unlisted(board_index, orphan_items, true);
            found_orphans = true;
        }

        found_orphans
    }

    /// `at_front` is for a fresh load. In an open session, a new first list
    /// would shift the indices that the undo history holds.
    fn fold_into_unlisted(
        &mut self,
        board_index: usize,
        mut items: Vec<BoardItem>,
        at_front: bool,
    ) {
        if items.is_empty() {
            return;
        }
        items.sort_by(|a, b| a.id.cmp(&b.id));
        let lists = &mut self.boards[board_index].lists;
        let existing = lists
            .iter_mut()
            .find(|list| list.name.to_lowercase() == "unlisted");
        let list_name = existing
            .as_ref()
            .map_or("UNLISTED".to_string(), |list| list.name.clone());
        // Record where orphans landed, so a later move made elsewhere is
        // applied instead of saved over.
        let synced = self.synced_list_membership.entry(board_index).or_default();
        for item in &items {
            synced.insert(item.id.clone(), list_name.clone());
        }
        if let Some(list) = existing {
            list.items.extend(items);
            return;
        }
        let list = BoardList {
            name: list_name,
            items,
            ..Default::default()
        };
        if at_front {
            lists.insert(0, list);
        } else {
            lists.push(list);
        }
    }

    /// `oppenheimer <board> add` writes only the task file. Without this, its
    /// task wouldn't show in an open session.
    fn adopt_orphan_tasks(&mut self, board_index: usize, dir: &Path, disk_meta: &BoardMeta) {
        let referenced: HashSet<String> = disk_meta
            .lists
            .iter()
            .flat_map(|list| list.items.iter().cloned())
            .collect();

        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut orphan_ids: Vec<String> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let Some(id) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            // A known id is in memory already, or was deleted here.
            if referenced.contains(&id) || self.known_task_ids.contains(&id) {
                continue;
            }
            orphan_ids.push(id);
        }

        let mut orphan_items: Vec<BoardItem> = Vec::new();
        for id in orphan_ids {
            self.known_task_ids.insert(id.clone());
            let mut item = load_task_file(&dir.join(format!("{id}.md")), &id);
            let sub_dir = dir.join(&id);
            if sub_dir.is_dir() {
                self.boards
                    .push(Board::default().with_config(self.config.board_config.clone()));
                let sub_index = self.boards.len() - 1;
                item.board = Some(sub_index);
                self.load_board_into(&sub_dir, sub_index);
            }
            orphan_items.push(item);
        }
        self.fold_into_unlisted(board_index, orphan_items, false);
    }

    pub fn save_board(&mut self) {
        if let Err(err) = self.try_save_board() {
            eprintln!("Error saving board: {err}");
        }
    }

    /// For callers that fail with a message of their own, like `migrate`.
    pub(crate) fn try_save_board(&mut self) -> std::io::Result<()> {
        let dir = self.board_dir.clone();
        self.save_board_dir(0, &dir)
    }

    /// Takes in what other processes changed, so that the next save of
    /// board.toml doesn't undo it.
    fn merge_external_list_changes(&mut self, board_index: usize, dir: &Path) {
        let disk_meta = read_board_meta(dir);
        // A staged command holds item indices until it's committed, so moves
        // wait for it.
        if self.staged.is_none() {
            self.apply_external_moves(board_index, &disk_meta);
            // Extend rather than replace, to keep adopted orphans that
            // board.toml doesn't list yet.
            self.synced_list_membership
                .entry(board_index)
                .or_default()
                .extend(list_membership(&disk_meta));
        }

        for (disk_pos, disk_list) in disk_meta.lists.iter().enumerate() {
            // A known id that's no longer in memory was deleted here. Don't
            // bring it back.
            let missing_ids: Vec<&String> = disk_list
                .items
                .iter()
                .filter(|id| !self.known_task_ids.contains(*id))
                .collect();
            if missing_ids.is_empty() {
                continue;
            }

            let target_index = match self.boards[board_index]
                .lists
                .iter()
                .position(|l| l.name == disk_list.name)
            {
                Some(idx) => idx,
                None => {
                    let list_count = self.boards[board_index].lists.len();
                    let insert_at = disk_pos.min(list_count);
                    if insert_at < list_count {
                        self.drop_history(board_index);
                    }
                    self.boards[board_index].lists.insert(
                        insert_at,
                        BoardList {
                            name: disk_list.name.clone(),
                            ..Default::default()
                        },
                    );
                    insert_at
                }
            };

            for id in missing_ids {
                let path = dir.join(format!("{id}.md"));
                if !path.exists() {
                    continue;
                }
                self.known_task_ids.insert(id.clone());
                let item = load_task_file(&path, id);
                self.boards[board_index].lists[target_index]
                    .items
                    .push(item);
            }
        }

        self.adopt_orphan_tasks(board_index, dir, &disk_meta);
        if self.staged.is_none() {
            merge_external_dividers(&mut self.boards[board_index], &disk_meta);
        }
    }

    /// Leaves out tasks that this session moved too.
    fn apply_external_moves(&mut self, board_index: usize, disk_meta: &BoardMeta) {
        let Some(synced) = self.synced_list_membership.get(&board_index) else {
            return;
        };
        let moves: Vec<(String, String, String, usize)> = disk_meta
            .lists
            .iter()
            .flat_map(|list| {
                list.items.iter().enumerate().filter_map(|(position, id)| {
                    let synced_list = synced.get(id)?;
                    (*synced_list != list.name)
                        .then(|| (id.clone(), synced_list.clone(), list.name.clone(), position))
                })
            })
            .collect();
        if moves.is_empty() {
            return;
        }

        let open_sub_board_sources: Vec<(usize, String)> = self
            .board_path
            .iter()
            .enumerate()
            .filter(|(_, r)| r.source_board == board_index)
            .filter_map(|(path_index, r)| {
                let item = &self.boards[board_index].lists[r.source_list?].items[r.source_item?];
                Some((path_index, item.id.clone()))
            })
            .collect();

        let mut moved_any = false;
        let lists = &mut self.boards[board_index].lists;
        for (id, synced_list, disk_list, position) in moves {
            let Some((from_list, from_index)) = find_item(lists, &id) else {
                continue;
            };
            let moved_locally_too = lists[from_list].name != synced_list;
            if moved_locally_too {
                continue;
            }
            let to_list = match lists.iter().position(|list| list.name == disk_list) {
                Some(index) => index,
                None => {
                    lists.push(BoardList {
                        name: disk_list,
                        ..Default::default()
                    });
                    lists.len() - 1
                }
            };
            let mut item = remove_keeping_cursor(&mut lists[from_list], from_index);
            item.marked = false;
            let to_index = position.min(lists[to_list].items.len());
            insert_keeping_cursor(&mut lists[to_list], to_index, item);
            moved_any = true;
        }
        if !moved_any {
            return;
        }

        for (path_index, id) in open_sub_board_sources {
            if let Some((list, item)) = find_item(&self.boards[board_index].lists, &id) {
                let reference = &mut self.board_path[path_index];
                reference.source_list = Some(list);
                reference.source_item = Some(item);
            }
        }
        self.drop_history(board_index);
    }

    /// Undo entries hold list and item indices, which another window's changes
    /// can shift.
    fn drop_history(&mut self, board_index: usize) {
        self.undo
            .retain(|command| command.board_index != board_index);
        self.redo
            .retain(|command| command.board_index != board_index);
    }

    /// Never writes, so it can run while idle. Tasks with an unsaved change
    /// keep it.
    pub(crate) fn idle_sync_board(&mut self, board_index: usize, dir: &Path) {
        self.merge_external_list_changes(board_index, dir);
        for list in self.boards[board_index].lists.iter_mut() {
            for item in list.items.iter_mut() {
                if item.dirty {
                    continue;
                }
                let mtime = task_file_mtime(dir, item);
                if mtime.is_some() && mtime == item.read_at_mtime {
                    continue;
                }
                refresh_item_from_disk(dir, item);
                item.read_at_mtime = mtime.filter(is_settled);
            }
        }
    }

    fn save_board_dir(&mut self, board_index: usize, dir: &Path) -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        self.merge_external_list_changes(board_index, dir);

        let mut meta = BoardMeta {
            show_dividers: self.boards[board_index].show_dividers,
            ..Default::default()
        };
        let mut recursions: Vec<(usize, std::path::PathBuf)> = Vec::new();
        let mut keep_ids: HashSet<String> = HashSet::new();
        let id_config = self.config.ids;

        {
            let board = &mut self.boards[board_index];
            for list in board.lists.iter_mut() {
                let mut list_meta = ListMeta {
                    name: list.name.clone(),
                    ..Default::default()
                };
                for item in list.items.iter_mut() {
                    let is_new = item.id.is_empty();
                    if is_new {
                        item.id = ids::unique_in(dir, &id_config);
                    }
                    if item.created_at.is_none() {
                        item.created_at = Some(Utc::now());
                    }
                    if item.modified_at.is_none() {
                        item.modified_at = item.created_at;
                    }
                    keep_ids.insert(item.id.clone());
                    list_meta.items.push(item.id.clone());

                    // Rewriting an unchanged task could undo what another
                    // process wrote.
                    if is_new || item.dirty {
                        let task_path = dir.join(format!("{}.md", item.id));
                        write_task_file(&task_path, item)?;
                        item.dirty = false;
                    }

                    let sub_dir = dir.join(&item.id);
                    if let Some(sub_index) = item.board {
                        recursions.push((sub_index, sub_dir));
                    } else if sub_dir.is_dir() {
                        fs::remove_dir_all(&sub_dir)?;
                    }
                }
                // Read only now, since new tasks got their ids above.
                list_meta.divider_after = list.divider_anchor().map(str::to_string);
                meta.lists.push(list_meta);
            }
        }
        self.known_task_ids.extend(keep_ids.iter().cloned());

        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.file_name().and_then(|n| n.to_str()) == Some(BOARD_META_FILE) {
                continue;
            }
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            // Remove only tasks this session removed. Unknown files may be
            // another process's, written after this save's merge.
            let removed_here = self.known_task_ids.contains(stem) && !keep_ids.contains(stem);
            if removed_here {
                if path.is_dir() {
                    fs::remove_dir_all(&path)?;
                } else {
                    fs::remove_file(&path)?;
                }
            }
        }

        write_board_meta(dir, &meta)?;
        self.synced_list_membership
            .insert(board_index, list_membership(&meta));
        let board = &mut self.boards[board_index];
        board.synced_show_dividers = meta.show_dividers;
        for (list, list_meta) in board.lists.iter_mut().zip(meta.lists) {
            list.synced_divider_anchor = list_meta.divider_after;
            list.has_unsaved_divider = false;
        }

        for (sub_index, sub_dir) in recursions {
            self.save_board_dir(sub_index, &sub_dir)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::ID_LEN;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("oppenheimer_test_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn setup_test_app(dir: PathBuf) -> App {
        App {
            boards: vec![Board::default()],
            board_dir: dir,
            ..Default::default()
        }
    }

    #[test]
    fn test_save_and_load_board() {
        let dir = temp_dir("save_and_load");
        let mut app = setup_test_app(dir.clone());

        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![
                BoardItem::new("Task 1 #urgent"),
                BoardItem {
                    text: "Task 2 with sub-items".to_string(),
                    done: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        });

        app.boards.push(Board::default());
        let sub_board_index = app.boards.len() - 1;
        app.boards[0].lists[0].items[1].board = Some(sub_board_index);
        app.boards[sub_board_index].lists.push(BoardList {
            name: "Sub-tasks".to_string(),
            items: vec![BoardItem {
                text: "Sub-task 1".to_string(),
                done: true,
                ..Default::default()
            }],
            ..Default::default()
        });

        app.save_board();

        assert!(dir.join("board.toml").exists());
        let task1_id = app.boards[0].lists[0].items[0].id.clone();
        let task2_id = app.boards[0].lists[0].items[1].id.clone();
        assert_eq!(task1_id.len(), ID_LEN);
        assert!(dir.join(format!("{task1_id}.md")).exists());
        assert!(dir.join(&task2_id).is_dir());

        let mut loaded = setup_test_app(dir.clone());
        loaded.boards[0] = Board::default();
        loaded.load_board_from_root();

        assert_eq!(loaded.boards[0].lists.len(), 1);
        assert_eq!(loaded.boards[0].lists[0].name, "To Do");
        assert_eq!(loaded.boards[0].lists[0].items.len(), 2);
        assert_eq!(loaded.boards[0].lists[0].items[0].text, "Task 1 #urgent");
        assert!(!loaded.boards[0].lists[0].items[0].done);
        assert_eq!(
            loaded.boards[0].lists[0].items[1].text,
            "Task 2 with sub-items"
        );
        assert!(loaded.boards[0].lists[0].items[1].done);

        let loaded_sub_index = loaded.boards[0].lists[0].items[1].board.unwrap();
        assert_eq!(loaded.boards[loaded_sub_index].lists.len(), 1);
        assert_eq!(loaded.boards[loaded_sub_index].lists[0].items.len(), 1);
        assert_eq!(
            loaded.boards[loaded_sub_index].lists[0].items[0].text,
            "Sub-task 1"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_orphaned_task_files_are_removed_on_save() {
        let dir = temp_dir("orphan_cleanup");
        let mut app = setup_test_app(dir.clone());
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![BoardItem::new("Task 1")],
            ..Default::default()
        });
        app.save_board();
        let stale_id = app.boards[0].lists[0].items[0].id.clone();
        assert!(dir.join(format!("{stale_id}.md")).exists());

        app.boards[0].lists[0].items.clear();
        app.save_board();
        assert!(!dir.join(format!("{stale_id}.md")).exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_orphan_tasks_are_folded_into_unlisted_list_on_load() {
        let dir = temp_dir("orphan_scan");
        let mut app = setup_test_app(dir.clone());
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![BoardItem::new("Tracked task")],
            ..Default::default()
        });
        app.save_board();

        let orphan_content = "+++\ntags = []\ndone = false\n+++\n# Stray task\n";
        fs::write(dir.join("orphan01.md"), orphan_content).unwrap();

        let mut loaded = setup_test_app(dir.clone());
        loaded.boards[0] = Board::default();
        let found_orphans = loaded.load_board_from_root();

        assert!(found_orphans);
        assert_eq!(loaded.boards[0].lists.len(), 2);
        assert_eq!(loaded.boards[0].lists[0].name, "UNLISTED");
        assert_eq!(loaded.boards[0].lists[0].items.len(), 1);
        assert_eq!(loaded.boards[0].lists[0].items[0].text, "Stray task");
        assert_eq!(loaded.boards[0].lists[1].name, "To Do");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_orphan_tasks_are_appended_to_existing_unlisted_list_instead_of_a_new_one() {
        let dir = temp_dir("orphan_scan_reuse");
        let mut app = setup_test_app(dir.clone());
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![BoardItem::new("Tracked task")],
            ..Default::default()
        });
        // The name matches in any case.
        app.boards[0].lists.push(BoardList {
            name: "unlisted".to_string(),
            items: vec![BoardItem::new("Already unlisted")],
            ..Default::default()
        });
        app.save_board();

        let orphan_content = "+++\ntags = []\ndone = false\n+++\n# Stray task\n";
        fs::write(dir.join("orphan01.md"), orphan_content).unwrap();

        let mut loaded = setup_test_app(dir.clone());
        loaded.boards[0] = Board::default();
        let found_orphans = loaded.load_board_from_root();

        assert!(found_orphans);
        assert_eq!(loaded.boards[0].lists.len(), 2);
        assert_eq!(loaded.boards[0].lists[1].name, "unlisted");
        assert_eq!(loaded.boards[0].lists[1].items.len(), 2);
        assert_eq!(loaded.boards[0].lists[1].items[0].text, "Already unlisted");
        assert_eq!(loaded.boards[0].lists[1].items[1].text, "Stray task");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_open_session_adopts_an_added_orphan_instead_of_sweeping_it_away() {
        let dir = temp_dir("orphan_live_adopt");
        let mut app = setup_test_app(dir.clone());
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![BoardItem::new("Tracked task")],
            ..Default::default()
        });
        app.save_board();

        let board_toml_before = fs::read_to_string(dir.join(BOARD_META_FILE)).unwrap();
        let added = write_new_task(
            &dir,
            "Added from the CLI",
            String::new(),
            &IdConfig::default(),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(dir.join(BOARD_META_FILE)).unwrap(),
            board_toml_before
        );

        app.save_board();
        assert!(added.exists());
        assert_eq!(app.boards[0].lists.len(), 2);
        assert_eq!(app.boards[0].lists[0].name, "To Do");
        assert_eq!(app.boards[0].lists[1].name, "UNLISTED");
        assert_eq!(app.boards[0].lists[1].items.len(), 1);
        assert_eq!(app.boards[0].lists[1].items[0].text, "Added from the CLI");

        let mut loaded = setup_test_app(dir.clone());
        loaded.boards[0] = Board::default();
        assert!(!loaded.load_board_from_root());
        assert_eq!(loaded.boards[0].lists[1].name, "UNLISTED");
        assert_eq!(
            loaded.boards[0].lists[1].items[0].text,
            "Added from the CLI"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_orphan_adoption_does_not_resurrect_a_locally_deleted_task() {
        let dir = temp_dir("orphan_no_resurrect");
        let mut app = setup_test_app(dir.clone());
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![BoardItem::new("Keep me"), BoardItem::new("Delete me")],
            ..Default::default()
        });
        app.save_board();

        // The file is still there when the save merges, and must not come back.
        app.boards[0].lists[0].items.remove(1);
        app.save_board();

        assert_eq!(app.boards[0].lists.len(), 1);
        assert_eq!(app.boards[0].lists[0].items.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_merge_adopts_external_additions_but_not_local_deletions() {
        let dir = temp_dir("merge_external");
        let mut app = setup_test_app(dir.clone());
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![BoardItem::new("Keep me"), BoardItem::new("Delete me")],
            ..Default::default()
        });
        app.save_board();
        let keep_id = app.boards[0].lists[0].items[0].id.clone();
        let delete_id = app.boards[0].lists[0].items[1].id.clone();

        let external_id = "ext12345";
        fs::write(
            dir.join(format!("{external_id}.md")),
            "+++\ntags = []\ndone = false\n+++\n# Added externally\n",
        )
        .unwrap();
        let external_board_toml = format!(
            "[[list]]\nname = \"To Do\"\nitems = [\"{keep_id}\", \"{delete_id}\", \"{external_id}\"]\n"
        );
        fs::write(dir.join("board.toml"), external_board_toml).unwrap();

        app.boards[0].lists[0].items.remove(1);
        app.save_board();

        let items = &app.boards[0].lists[0].items;
        let texts: Vec<&str> = items.iter().map(|i| i.text.as_str()).collect();
        assert!(texts.contains(&"Keep me"));
        assert!(texts.contains(&"Added externally"));
        assert!(!texts.contains(&"Delete me"));
        assert!(!dir.join(format!("{delete_id}.md")).exists());
        assert!(dir.join(format!("{external_id}.md")).exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_idle_sync_board_picks_up_external_changes_without_saving() {
        let dir = temp_dir("idle_sync");
        let mut app = setup_test_app(dir.clone());
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![BoardItem::new("Task 1"), BoardItem::new("Task 2 (dirty)")],
            ..Default::default()
        });
        app.save_board();
        let id1 = app.boards[0].lists[0].items[0].id.clone();

        let external_content = "+++\ntags = []\ndone = true\nclaimed = \"agent-x\"\n+++\n# Task 1 (edited externally)\n";
        fs::write(dir.join(format!("{id1}.md")), external_content).unwrap();

        let ext_id = "extsync1";
        fs::write(
            dir.join(format!("{ext_id}.md")),
            "+++\ntags = []\ndone = false\n+++\n# Added externally\n",
        )
        .unwrap();
        let id2 = app.boards[0].lists[0].items[1].id.clone();
        fs::write(
            dir.join("board.toml"),
            format!("[[list]]\nname = \"To Do\"\nitems = [\"{id1}\", \"{id2}\", \"{ext_id}\"]\n"),
        )
        .unwrap();

        app.boards[0].lists[0].items[1].text = "Task 2 (edited locally, unsaved)".to_string();
        app.boards[0].lists[0].items[1].dirty = true;

        app.idle_sync_board(0, &dir);

        let items = &app.boards[0].lists[0].items;
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].text, "Task 1 (edited externally)");
        assert!(items[0].done);
        assert_eq!(items[0].claimed.as_deref(), Some("agent-x"));
        assert_eq!(items[1].text, "Task 2 (edited locally, unsaved)");
        assert_eq!(items[2].text, "Added externally");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_unrelated_save_does_not_clobber_externally_edited_task() {
        let dir = temp_dir("disk_is_king");
        let mut app = setup_test_app(dir.clone());
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![BoardItem::new("Task 1")],
            ..Default::default()
        });
        app.save_board();
        let id = app.boards[0].lists[0].items[0].id.clone();
        assert!(!app.boards[0].lists[0].items[0].dirty);

        let task_path = dir.join(format!("{id}.md"));
        let external_content = "+++\nlist = \"To Do\"\ntags = []\ndone = false\n+++\n# Edited externally\n\nSome notes added by hand.\n";
        fs::write(&task_path, external_content).unwrap();

        app.boards[0].lists[0].items.push(BoardItem::new("Task 2"));
        app.save_board();

        let on_disk = fs::read_to_string(&task_path).unwrap();
        assert_eq!(on_disk, external_content);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_refresh_item_from_disk_pulls_external_edits() {
        let dir = temp_dir("refresh_from_disk");
        let mut app = setup_test_app(dir.clone());
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![BoardItem::new("Original title")],
            ..Default::default()
        });
        app.save_board();
        let id = app.boards[0].lists[0].items[0].id.clone();

        let task_path = dir.join(format!("{id}.md"));
        let external_content = "+++\nlist = \"To Do\"\ntags = []\ndone = true\n+++\n# Edited externally\n\nExternal notes.\n";
        fs::write(&task_path, external_content).unwrap();

        let mut stale_item = app.boards[0].lists[0].items[0].clone();
        assert_eq!(stale_item.text, "Original title");
        refresh_item_from_disk(&dir, &mut stale_item);
        assert_eq!(stale_item.text, "Edited externally");
        assert_eq!(stale_item.content, "External notes.");
        assert!(stale_item.done);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_refresh_item_content_from_disk_preserves_in_progress_title() {
        let dir = temp_dir("refresh_content_only");
        let mut app = setup_test_app(dir.clone());
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![BoardItem::new("Original title")],
            ..Default::default()
        });
        app.save_board();
        let id = app.boards[0].lists[0].items[0].id.clone();

        let task_path = dir.join(format!("{id}.md"));
        let external_content = "+++\nlist = \"To Do\"\ntags = []\ndone = true\n+++\n# Original title\n\nExternal notes added mid-edit.\n";
        fs::write(&task_path, external_content).unwrap();

        let mut item = app.boards[0].lists[0].items[0].clone();
        item.text = "Title being typed by the user".to_string();
        refresh_item_content_from_disk(&dir, &mut item);

        assert_eq!(item.text, "Title being typed by the user");
        assert_eq!(item.content, "External notes added mid-edit.");
        assert!(item.done);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_content_round_trips() {
        let dir = temp_dir("content_round_trip");
        let mut app = setup_test_app(dir.clone());
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![BoardItem {
                text: "Task with notes".to_string(),
                content: "## Notes\n\nSome details here.".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        });
        app.save_board();

        let mut loaded = setup_test_app(dir.clone());
        loaded.boards[0] = Board::default();
        loaded.load_board_from_root();

        assert_eq!(
            loaded.boards[0].lists[0].items[0].content,
            "## Notes\n\nSome details here."
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_timestamps_round_trip_and_closed_at_tracks_done() {
        let dir = temp_dir("timestamps");
        let mut app = setup_test_app(dir.clone());

        let mut item = BoardItem::new("Task 1");
        assert!(item.created_at.is_some());
        assert_eq!(item.created_at, item.modified_at);
        assert!(item.closed_at.is_none());

        item.toggle();
        assert!(item.done);
        assert!(item.closed_at.is_some());

        item.toggle();
        assert!(!item.done);
        assert!(item.closed_at.is_none());

        item.toggle();
        assert!(item.done);
        let closed_at = item.closed_at;

        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![item],
            ..Default::default()
        });
        app.save_board();

        let mut loaded = setup_test_app(dir.clone());
        loaded.boards[0] = Board::default();
        loaded.load_board_from_root();

        let loaded_item = &loaded.boards[0].lists[0].items[0];
        assert!(loaded_item.created_at.is_some());
        assert!(loaded_item.modified_at.is_some());
        assert!(loaded_item.modified_at >= loaded_item.created_at);
        assert_eq!(loaded_item.closed_at, closed_at);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_extract_tags() {
        assert_eq!(
            extract_tags("Fix the bug #urgent #backend"),
            vec!["backend".to_string(), "urgent".to_string()]
        );
        assert_eq!(extract_tags("No tags here"), Vec::<String>::new());
    }

    fn app_with_todo_and_done(dir: &Path) -> (App, String, String) {
        let mut app = setup_test_app(dir.to_path_buf());
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![BoardItem::new("Task A"), BoardItem::new("Task B")],
            ..Default::default()
        });
        app.boards[0].lists.push(BoardList {
            name: "Done".to_string(),
            ..Default::default()
        });
        app.save_board();
        let id_a = app.boards[0].lists[0].items[0].id.clone();
        let id_b = app.boards[0].lists[0].items[1].id.clone();
        (app, id_a, id_b)
    }

    fn texts(list: &BoardList) -> Vec<&str> {
        list.items.iter().map(|item| item.text.as_str()).collect()
    }

    /// One task per letter. Returns their ids.
    fn save_tasks(app: &mut App, titles: &str) -> Vec<String> {
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: titles
                .split_inclusive(|_| true)
                .map(BoardItem::new)
                .collect(),
            ..Default::default()
        });
        app.save_board();
        let items = &app.boards[0].lists[0].items;
        items.iter().map(|item| item.id.clone()).collect()
    }

    fn load_app(dir: &Path) -> App {
        let mut app = setup_test_app(dir.to_path_buf());
        app.boards[0] = Board::default();
        app.load_board_from_root();
        app
    }

    #[test]
    fn dividers_survive_a_restart() {
        let dir = temp_dir("divider_reload");
        let mut app = setup_test_app(dir.clone());
        save_tasks(&mut app, "ABC");
        let untouched = fs::read_to_string(dir.join(BOARD_META_FILE)).unwrap();
        assert!(!untouched.contains("divider"));

        for divider in [Some(0), Some(2), Some(3), None] {
            app.boards[0].lists[0].divider = divider;
            app.boards[0].show_dividers = divider.is_some();
            app.save_board();
            let loaded = load_app(&dir);
            assert_eq!(loaded.boards[0].lists[0].divider, divider);
            assert_eq!(loaded.boards[0].show_dividers, divider.is_some());
        }

        assert_eq!(
            fs::read_to_string(dir.join(BOARD_META_FILE)).unwrap(),
            untouched
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_divider_placed_in_another_window_shows_up_and_is_not_saved_over() {
        let dir = temp_dir("divider_other_window");
        let mut other = setup_test_app(dir.clone());
        save_tasks(&mut other, "ABC");
        let mut here = load_app(&dir);
        other.boards[0].lists[0].divider = Some(1);
        other.boards[0].show_dividers = true;
        other.save_board();

        here.save_board();

        assert_eq!(here.boards[0].lists[0].divider, Some(1));
        assert!(here.boards[0].show_dividers);
        assert_eq!(load_app(&dir).boards[0].lists[0].divider, Some(1));

        other.boards[0].lists[0].divider = Some(3);
        other.save_board();
        select_task(&mut here, 1);
        here.place_divider();
        assert_eq!(here.boards[0].lists[0].divider, Some(2));
        assert_eq!(load_app(&dir).boards[0].lists[0].divider, Some(2));
        let _ = fs::remove_dir_all(&dir);
    }

    fn select_task(app: &mut App, index: usize) {
        app.boards[0].current_list = Some(0);
        app.boards[0].lists[0].set_selection_index(index);
        app.boards[0].lists[0].set_selection();
    }

    fn list_rows(app: &App) -> String {
        let list = &app.boards[0].lists[0];
        let mut rows: Vec<&str> = list.items.iter().map(|item| item.text.as_str()).collect();
        rows.insert(list.divider.unwrap_or(rows.len()), "|");
        rows.concat()
    }

    /// Two windows on the same board, both showing `AB|CD`.
    fn two_windows(dir: &Path) -> (App, App) {
        let mut other = setup_test_app(dir.to_path_buf());
        save_tasks(&mut other, "ABCD");
        other.boards[0].show_dividers = true;
        other.boards[0].lists[0].divider = Some(2);
        other.save_board();
        let here = load_app(dir);
        (other, here)
    }

    #[test]
    fn a_task_added_at_the_divider_elsewhere_leaves_the_others_on_their_side() {
        let dir = temp_dir("divider_added_elsewhere");
        let (mut other, mut here) = two_windows(&dir);
        other.boards[0].lists[0].insert_item(2, BoardItem::new("N"), true);
        other.save_board();
        assert_eq!(list_rows(&other), "ABN|CD");

        here.idle_sync_board(0, &dir);

        assert_eq!(list_rows(&here), "AB|CDN");

        other.boards[0].lists[0].insert_item(3, BoardItem::new("M"), true);
        other.save_board();
        assert_eq!(list_rows(&other), "ABNM|CD");
        here.idle_sync_board(0, &dir);
        assert_eq!(list_rows(&here), "AB|CDNM");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_task_moved_across_the_divider_here_stays_across_it() {
        let dir = temp_dir("divider_crossed_here");
        let (mut other, mut here) = two_windows(&dir);
        other.boards[0].lists[0].insert_item(2, BoardItem::new("N"), true);
        other.save_board();

        select_task(&mut here, 1);
        let cmd = here.boards[0].deprioritize_selected_item();
        here.apply_command(cmd);

        assert_eq!(list_rows(&here), "A|BCDN");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tasks_reordered_elsewhere_stay_on_their_side_of_the_divider() {
        let dir = temp_dir("divider_reordered_elsewhere");
        let (mut other, mut here) = two_windows(&dir);
        select_task(&mut other, 1);
        let cmd = other.boards[0].prioritize_selected_item();
        other.apply_command(cmd);
        assert_eq!(list_rows(&other), "BA|CD");

        here.idle_sync_board(0, &dir);

        assert_eq!(list_rows(&here), "AB|CD");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_task_added_here_does_not_undo_a_divider_placed_elsewhere() {
        let dir = temp_dir("divider_placed_elsewhere");
        let (mut other, mut here) = two_windows(&dir);
        select_task(&mut other, 0);
        other.place_divider();
        assert_eq!(list_rows(&other), "A|BCD");

        here.boards[0].lists[0].insert_item(2, BoardItem::new("N"), true);
        here.save_board();

        assert_eq!(list_rows(&here), "A|BNCD");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_list_added_elsewhere_comes_with_its_divider() {
        let dir = temp_dir("divider_new_list_elsewhere");
        let (mut other, mut here) = two_windows(&dir);
        other.boards[0].lists.push(BoardList {
            name: "Doing".to_string(),
            items: ["D", "E"].map(BoardItem::new).to_vec(),
            divider: Some(1),
            ..Default::default()
        });
        other.save_board();

        here.save_board();

        assert_eq!(here.boards[0].lists[1].divider, Some(1));
        assert_eq!(load_app(&dir).boards[0].lists[1].divider, Some(1));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn placing_a_hidden_divider_shows_it_under_the_selected_task() {
        let dir = temp_dir("divider_place_hidden");
        let mut app = setup_test_app(dir.clone());
        let ids = save_tasks(&mut app, "ABC");
        app.boards[0].lists.push(BoardList {
            name: "Doing".to_string(),
            ..Default::default()
        });
        app.save_board();
        let mut cli = load_app(&dir);
        assert_eq!(cli.file_into_list(&ids[0], "Doing"), Ok(true));
        cli.save_board();

        select_task(&mut app, 1);
        app.place_divider();

        assert_eq!(list_rows(&app), "B|C");
        assert!(load_app(&dir).boards[0].show_dividers);
        app.toggle_dividers();
        select_task(&mut app, 0);
        app.place_divider();
        assert!(app.boards[0].show_dividers);
        assert_eq!(list_rows(&app), "B|C");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_task_moved_away_elsewhere_leaves_the_divider_between_its_neighbours() {
        let dir = temp_dir("divider_external_move");
        let mut app = setup_test_app(dir.clone());
        let ids = save_tasks(&mut app, "ABC");
        app.boards[0].lists.push(BoardList {
            name: "Doing".to_string(),
            ..Default::default()
        });
        app.boards[0].lists[0].divider = Some(2);
        app.save_board();

        let mut cli = load_app(&dir);
        assert_eq!(cli.file_into_list(&ids[1], "Doing"), Ok(true));
        cli.save_board();
        app.idle_sync_board(0, &dir);

        for board in [&cli.boards[0], &app.boards[0], &load_app(&dir).boards[0]] {
            assert_eq!(board.lists[0].divider, Some(1));
            assert_eq!(board.lists[0].items.len(), 2);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    fn edit_file(path: &Path, title: &str, mtime: SystemTime) {
        fs::write(path, format!("+++\ndone = false\n+++\n# {title}\n")).unwrap();
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(mtime).unwrap();
    }

    #[test]
    fn idle_sync_reads_a_task_file_again_only_once_it_changes() {
        let dir = temp_dir("idle_mtime");
        let mut app = setup_test_app(dir.clone());
        app.boards[0].lists.push(BoardList {
            name: "To Do".to_string(),
            items: vec![BoardItem::new("Task")],
            ..Default::default()
        });
        app.save_board();
        let path = dir.join(format!("{}.md", app.boards[0].lists[0].items[0].id));
        let mut title_after = |title: &str, mtime: SystemTime| {
            edit_file(&path, title, mtime);
            app.idle_sync_board(0, &dir);
            app.boards[0].lists[0].items[0].text.clone()
        };
        let now = SystemTime::now();
        let an_hour_ago = now - Duration::from_secs(3600);
        let two_hours_ago = now - Duration::from_secs(7200);

        assert_eq!(title_after("First", an_hour_ago), "First");
        assert_eq!(title_after("Same time, so skipped", an_hour_ago), "First");
        assert_eq!(title_after("Older", two_hours_ago), "Older");
        assert_eq!(title_after("Just now", now), "Just now");
        assert_eq!(title_after("Just now too", now), "Just now too");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_idle_sync_board_applies_external_move() {
        let dir = temp_dir("idle_sync_move");
        let (mut app, id_a, id_b) = app_with_todo_and_done(&dir);
        app.boards[0].lists[0].items[0].marked = true;
        app.redo.push_front(crate::BoardCommand::new(
            0,
            Box::new(crate::commands::ShuffleListCommand {
                from_index: 0,
                to_index: 1,
                bookmark: crate::commands::SelectionBookmark {
                    list: None,
                    item: None,
                },
            }),
        ));

        fs::write(
            dir.join("board.toml"),
            format!(
                "[[list]]\nname = \"To Do\"\nitems = [\"{id_b}\"]\n\n[[list]]\nname = \"Done\"\nitems = [\"{id_a}\"]\n"
            ),
        )
        .unwrap();
        app.idle_sync_board(0, &dir);

        assert_eq!(texts(&app.boards[0].lists[0]), vec!["Task B"]);
        assert_eq!(texts(&app.boards[0].lists[1]), vec!["Task A"]);
        assert!(!app.boards[0].lists[1].items[0].marked);
        assert!(app.redo.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_list_added_by_another_window_drops_the_undo_history() {
        let dir = temp_dir("external_list");
        let (mut app, id_a, id_b) = app_with_todo_and_done(&dir);
        app.boards[0].current_list = Some(0);
        app.boards[0].lists[0].set_selection_index(1);
        app.move_to_next_list();
        fs::write(dir.join("newtask1.md"), "# Task N\n").unwrap();
        fs::write(
            dir.join("board.toml"),
            format!(
                "[[list]]\nname = \"Inbox\"\nitems = [\"newtask1\"]\n\n[[list]]\nname = \"To Do\"\nitems = [\"{id_a}\"]\n\n[[list]]\nname = \"Done\"\nitems = [\"{id_b}\"]\n"
            ),
        )
        .unwrap();

        app.idle_sync_board(0, &dir);
        app.undo();

        assert_eq!(texts(&app.boards[0].lists[0]), vec!["Task N"]);
        assert_eq!(texts(&app.boards[0].lists[1]), vec!["Task A"]);
        assert_eq!(texts(&app.boards[0].lists[2]), vec!["Task B"]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_save_keeps_external_move() {
        let dir = temp_dir("save_keeps_move");
        let (mut app, id_a, id_b) = app_with_todo_and_done(&dir);

        fs::write(
            dir.join("board.toml"),
            format!(
                "[[list]]\nname = \"To Do\"\nitems = [\"{id_b}\"]\n\n[[list]]\nname = \"Done\"\nitems = [\"{id_a}\"]\n"
            ),
        )
        .unwrap();
        app.save_board();

        let on_disk = read_board_meta(&dir);
        assert_eq!(on_disk.lists[0].items, vec![id_b]);
        assert_eq!(on_disk.lists[1].items, vec![id_a]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_idle_sync_applies_a_move_of_an_adopted_orphan() {
        let dir = temp_dir("idle_sync_orphan_move");
        let (mut app, id_a, id_b) = app_with_todo_and_done(&dir);
        let orphan_id = "orphan01";
        fs::write(
            dir.join(format!("{orphan_id}.md")),
            "+++\ntags = []\ndone = false\n+++\n# Added by the CLI\n",
        )
        .unwrap();
        app.idle_sync_board(0, &dir);
        app.idle_sync_board(0, &dir);
        assert_eq!(texts(&app.boards[0].lists[2]), vec!["Added by the CLI"]);

        fs::write(
            dir.join("board.toml"),
            format!(
                "[[list]]\nname = \"To Do\"\nitems = [\"{id_a}\", \"{id_b}\"]\n\n[[list]]\nname = \"Done\"\nitems = [\"{orphan_id}\"]\n"
            ),
        )
        .unwrap();
        app.idle_sync_board(0, &dir);

        assert_eq!(texts(&app.boards[0].lists[1]), vec!["Added by the CLI"]);
        assert!(app.boards[0].lists[2].items.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_save_leaves_files_it_never_knew_about() {
        let dir = temp_dir("save_leaves_unknown");
        let (mut app, _, _) = app_with_todo_and_done(&dir);
        fs::write(dir.join("peer.tmp"), "half-written").unwrap();

        app.save_board();

        assert!(dir.join("peer.tmp").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_save_leaves_the_status_dir_alone() {
        let dir = temp_dir("save_keeps_status");
        let (mut app, _, id_b) = app_with_todo_and_done(&dir);
        let status_dir = crate::status::board_status_dir(&dir);
        crate::status::append(&status_dir, &id_b, "running tests").unwrap();

        app.boards[0].lists[0].items.remove(0);
        app.save_board();

        assert!(status_dir.join(format!("{id_b}.txt")).exists());
        assert!(status_dir.join(".gitignore").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
