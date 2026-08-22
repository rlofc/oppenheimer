use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use serde_derive::{Deserialize, Serialize};

use crate::{App, Board, BoardItem, BoardList};

const ID_LEN: usize = 8;
const ID_ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
const BOARD_META_FILE: &str = "board.toml";

#[derive(Default, Serialize, Deserialize)]
struct BoardMeta {
    #[serde(default, rename = "list")]
    lists: Vec<ListMeta>,
}

#[derive(Default, Serialize, Deserialize)]
struct ListMeta {
    name: String,
    #[serde(default)]
    items: Vec<String>,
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

fn generate_unique_id(dir: &Path) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    loop {
        let mut seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or_default();
        seed ^= (std::process::id() as u64).wrapping_mul(0x9E3779B97F4A7C15);
        seed ^= COUNTER.fetch_add(1, Ordering::Relaxed).wrapping_mul(0xBF58476D1CE4E5B9);

        let mut id = String::with_capacity(ID_LEN);
        let mut n = seed;
        for _ in 0..ID_LEN {
            id.push(ID_ALPHABET[(n % ID_ALPHABET.len() as u64) as usize] as char);
            n /= ID_ALPHABET.len() as u64;
            if n == 0 {
                n = seed.rotate_right(id.len() as u32).wrapping_add(1);
            }
        }
        if !dir.join(format!("{id}.md")).exists() && !dir.join(&id).exists() {
            return id;
        }
    }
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

/// Refreshes `item`'s text/content/done/timestamps from its on-disk task
/// file - disk is authoritative for existing tasks, since they may have
/// been edited externally. A no-op for items that aren't persisted yet
/// (empty id) or whose file no longer exists, so it never blanks out an
/// item that's genuinely new or whose file went missing. `item.id`,
/// `item.board`, and the transient `dirty` flag are left untouched.
pub(crate) fn refresh_item_from_disk(dir: &Path, item: &mut BoardItem) {
    let Some(fresh) = load_fresh_for_refresh(dir, item) else {
        return;
    };
    let text = fresh.text.clone();
    apply_refreshed_content(item, fresh);
    item.text = text;
}

/// Like `refresh_item_from_disk`, but leaves `item.text` untouched - for
/// re-reading an item's content/done/timestamps out from under an
/// in-progress title edit (right before committing it) without discarding
/// what's just been typed.
pub(crate) fn refresh_item_content_from_disk(dir: &Path, item: &mut BoardItem) {
    let Some(fresh) = load_fresh_for_refresh(dir, item) else {
        return;
    };
    apply_refreshed_content(item, fresh);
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

fn read_board_meta(dir: &Path) -> BoardMeta {
    fs::read_to_string(dir.join(BOARD_META_FILE))
        .ok()
        .and_then(|s| toml::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_board_meta(dir: &Path, meta: &BoardMeta) -> std::io::Result<()> {
    let contents = toml::to_string_pretty(meta).unwrap_or_default();
    atomic_write(&dir.join(BOARD_META_FILE), &contents)
}

impl App {
    /// Loads the board rooted at `self.board_dir` into `self.boards[0]`,
    /// recursively populating the board arena for any cascading sub-boards.
    /// Returns whether any orphan tasks were found (and folded into a
    /// dedicated "UNLISTED" list) anywhere in the tree, so the caller can
    /// decide whether that fix needs persisting right away.
    pub fn load_board_from_root(&mut self) -> bool {
        let dir = self.board_dir.clone();
        self.load_board_into(&dir, 0)
    }

    fn load_board_into(&mut self, dir: &Path, board_index: usize) -> bool {
        let meta = read_board_meta(dir);
        let mut referenced_ids: HashSet<String> = HashSet::new();
        for list_meta in &meta.lists {
            referenced_ids.extend(list_meta.items.iter().cloned());
        }

        let mut found_orphans = false;

        for list_meta in meta.lists {
            let mut list = BoardList {
                name: list_meta.name,
                ..Default::default()
            };
            for id in list_meta.items {
                self.known_task_ids.insert(id.clone());
                let task_path = dir.join(format!("{id}.md"));
                let mut item = load_task_file(&task_path, &id);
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
                list.items.push(item);
            }
            self.boards[board_index].lists.push(list);
        }

        // Any <id>.md file in this directory that isn't referenced by any
        // list in board.toml is an orphan - fold them all into a dedicated
        // "UNLISTED" list so they're not silently lost.
        let mut orphan_items: Vec<BoardItem> = Vec::new();
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("md") {
                    continue;
                }
                let Some(id) = path.file_stem().and_then(|s| s.to_str()).map(str::to_string)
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
            orphan_items.sort_by(|a, b| a.id.cmp(&b.id));
            let existing = self.boards[board_index]
                .lists
                .iter_mut()
                .find(|list| list.name.to_lowercase() == "unlisted");
            if let Some(list) = existing {
                list.items.extend(orphan_items);
            } else {
                self.boards[board_index].lists.insert(
                    0,
                    BoardList {
                        name: "UNLISTED".to_string(),
                        items: orphan_items,
                        ..Default::default()
                    },
                );
            }
            found_orphans = true;
        }

        found_orphans
    }

    pub fn save_board(&mut self) {
        if let Err(err) = self.try_save_board() {
            eprintln!("Error saving board: {err}");
        }
    }

    /// Same as `save_board`, but hands the error back instead of printing
    /// it - for non-interactive callers (e.g. `migrate`) that need to fail
    /// with a message of their own.
    pub(crate) fn try_save_board(&mut self) -> std::io::Result<()> {
        let dir = self.board_dir.clone();
        self.save_board_dir(0, &dir)
    }

    /// Folds in any items present in the on-disk board.toml but not yet
    /// known in memory - e.g. added by a concurrent `oppenheimer ... add`
    /// invocation while this session was open - before this session
    /// overwrites board.toml with its own state, so that external addition
    /// isn't silently dropped.
    fn merge_external_list_changes(&mut self, board_index: usize, dir: &Path) {
        let disk_meta = read_board_meta(dir);
        if disk_meta.lists.is_empty() {
            return;
        }

        for (disk_pos, disk_list) in disk_meta.lists.iter().enumerate() {
            // Only ids this session has genuinely never seen before are
            // adopted - one it has seen but no longer has in memory was
            // deliberately removed locally (e.g. deleted), not added
            // externally, and must not be resurrected.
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
                    let insert_at = disk_pos.min(self.boards[board_index].lists.len());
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
    }

    /// Lightweight, read-only disk sync for a single board directory,
    /// meant to be called periodically while the app is idle: adopts any
    /// task ids added externally (like `merge_external_list_changes`) and
    /// refreshes every already-known item's content/done/claimed/
    /// timestamps from disk, so changes made by another process (e.g.
    /// `claim`, `next`, or a hand edit) show up without a keypress. Never
    /// writes anything. Items with an unsaved local edit (`dirty`) are
    /// left alone so this can't clobber work in progress.
    pub(crate) fn idle_sync_board(&mut self, board_index: usize, dir: &Path) {
        self.merge_external_list_changes(board_index, dir);
        for list in self.boards[board_index].lists.iter_mut() {
            for item in list.items.iter_mut() {
                if item.dirty {
                    continue;
                }
                refresh_item_from_disk(dir, item);
            }
        }
    }

    fn save_board_dir(&mut self, board_index: usize, dir: &Path) -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        self.merge_external_list_changes(board_index, dir);

        let mut meta = BoardMeta::default();
        let mut recursions: Vec<(usize, std::path::PathBuf)> = Vec::new();
        let mut keep_ids: HashSet<String> = HashSet::new();

        {
            let board = &mut self.boards[board_index];
            for list in board.lists.iter_mut() {
                let mut list_meta = ListMeta {
                    name: list.name.clone(),
                    items: Vec::new(),
                };
                for item in list.items.iter_mut() {
                    let is_new = item.id.is_empty();
                    if is_new {
                        item.id = generate_unique_id(dir);
                    }
                    if item.created_at.is_none() {
                        item.created_at = Some(Utc::now());
                    }
                    if item.modified_at.is_none() {
                        item.modified_at = item.created_at;
                    }
                    keep_ids.insert(item.id.clone());
                    list_meta.items.push(item.id.clone());

                    // Disk is authoritative for existing tasks: only write
                    // a task file when it's brand new, or when this item
                    // was explicitly edited (item.dirty). An unrelated
                    // save (e.g. reordering a different item) must never
                    // rewrite - and so never clobber - a task file that
                    // wasn't actually touched this cycle.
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
            if !keep_ids.contains(stem) {
                if path.is_dir() {
                    fs::remove_dir_all(&path)?;
                } else {
                    fs::remove_file(&path)?;
                }
            }
        }

        write_board_meta(dir, &meta)?;

        for (sub_index, sub_dir) in recursions {
            self.save_board_dir(sub_index, &sub_dir)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oppenheimer_test_{name}_{}", std::process::id()));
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

        // A stray task file that board.toml never references - e.g. left
        // behind by a crash mid-write, or copied in by hand.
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
        // A user-created (or previously fixed-up) list already named
        // "UNLISTED", case-insensitively and not necessarily first - new
        // orphans should land here rather than spawning a duplicate.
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

        // Simulate a concurrent `oppenheimer ... add` from another process:
        // a brand new task file plus a board.toml this session never wrote.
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

        // Meanwhile, in this session, the user deletes "Delete me" - purely
        // in memory, the way a real DeleteItemCommand would, before the
        // next save picks up the externally-written board.toml above.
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

        // Externally edit Task 1's file (like `claim` would).
        let external_content = "+++\ntags = []\ndone = true\nclaimed = \"agent-x\"\n+++\n# Task 1 (edited externally)\n";
        fs::write(dir.join(format!("{id1}.md")), external_content).unwrap();

        // Externally add a brand new task, the way `oppenheimer ... add`
        // would: a new file plus an updated board.toml.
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

        // Task 2 has an unsaved local edit; idle sync must not clobber it.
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

        // Simulate an external process editing the task file directly.
        let task_path = dir.join(format!("{id}.md"));
        let external_content = "+++\nlist = \"To Do\"\ntags = []\ndone = false\n+++\n# Edited externally\n\nSome notes added by hand.\n";
        fs::write(&task_path, external_content).unwrap();

        // An unrelated save (e.g. adding a different item) must not
        // touch this item's file, since it isn't dirty.
        app.boards[0].lists[0]
            .items
            .push(BoardItem::new("Task 2"));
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

        // Simulate an external edit made to the file's content/done while
        // the user is mid-way through typing a new title in the TUI.
        let task_path = dir.join(format!("{id}.md"));
        let external_content = "+++\nlist = \"To Do\"\ntags = []\ndone = true\n+++\n# Original title\n\nExternal notes added mid-edit.\n";
        fs::write(&task_path, external_content).unwrap();

        let mut item = app.boards[0].lists[0].items[0].clone();
        item.text = "Title being typed by the user".to_string();
        refresh_item_content_from_disk(&dir, &mut item);

        // The in-progress title must survive untouched...
        assert_eq!(item.text, "Title being typed by the user");
        // ...while content/done pick up the external edit.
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
}
