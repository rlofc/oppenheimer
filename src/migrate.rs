//! Migration from the pre-0.5 single-file board format to the 0.5 board
//! folder.
//!
//! Up to 0.4.x a whole board - lists, tasks, and any nested sub-boards -
//! lived in one markdown file: `## <list name>` headings for the lists,
//! `- [ ]`/`- [x]` bullets for the tasks, and a nested bare bullet under a
//! task naming a list of its sub-board, recursively. 0.5 stores each task
//! as its own `<id>.md` file with a `board.toml` recording list membership
//! and order, so the old file has to be read once and written back out in
//! the new shape.

use std::path::Path;

use crate::{App, Board, BoardItem, BoardList};

/// What a migration ended up producing, for reporting back to the user.
#[derive(Debug)]
pub struct MigrationSummary {
    pub lists: usize,
    pub tasks: usize,
    pub sub_boards: usize,
}

/// A list parsed out of the legacy file, before it's turned into board
/// structures. Kept separate from `BoardList` so parsing stays a pure
/// function over the file's text.
#[derive(Debug, PartialEq)]
struct ParsedList {
    name: String,
    items: Vec<ParsedItem>,
}

#[derive(Debug, PartialEq)]
struct ParsedItem {
    text: String,
    done: bool,
    /// The lists of this task's sub-board, empty when it has none.
    lists: Vec<ParsedList>,
}

/// A single meaningful line of the legacy file, with the leading
/// whitespace already measured. Blank lines, the `# Project Name` title
/// and anything that isn't a heading or a bullet are dropped during
/// lexing, matching what the pre-0.5 markdown parser ignored.
struct Ln {
    /// 1-based line number in the source file, for error messages.
    number: usize,
    indent: isize,
    kind: Kind,
}

enum Kind {
    /// `## <name>` - a list of the root board.
    Heading(String),
    /// `- [ ] <text>` or `- [x] <text>` - a task.
    Task { done: bool, text: String },
    /// `- <name>` - a list of the enclosing task's sub-board.
    Bullet(String),
}

/// Reads the legacy board file at `source` and writes it back out as a
/// 0.5 board folder at `target`. `target` must not exist yet - it's
/// created only once the whole file has been parsed, so a malformed
/// source leaves nothing behind.
pub fn migrate(source: &Path, target: &Path) -> Result<MigrationSummary, String> {
    if target.exists() {
        return Err(format!(
            "'{}' already exists. Migration needs to create the board folder itself - move it aside or pick another board name.",
            target.display()
        ));
    }
    if !source.is_file() {
        return Err(format!("No such file: '{}'.", source.display()));
    }

    let raw = std::fs::read_to_string(source)
        .map_err(|err| format!("Failed to read '{}': {err}", source.display()))?;
    let parsed = parse_legacy(&raw)?;
    if parsed.is_empty() {
        return Err(format!(
            "No `## <list name>` headings found in '{}'. Is this a pre-0.5 oppenheimer board file?",
            source.display()
        ));
    }

    let summary = summarize(&parsed);

    let mut boards: Vec<Board> = Vec::new();
    build_board(&mut boards, parsed);
    let mut app = App {
        board_dir: target.to_path_buf(),
        boards,
        ..Default::default()
    };
    app.try_save_board()
        .map_err(|err| format!("Failed to write the migrated board: {err}"))?;

    Ok(summary)
}

fn summarize(lists: &[ParsedList]) -> MigrationSummary {
    let mut summary = MigrationSummary {
        lists: lists.len(),
        tasks: 0,
        sub_boards: 0,
    };
    for list in lists {
        for item in &list.items {
            summary.tasks += 1;
            if !item.lists.is_empty() {
                summary.sub_boards += 1;
                let sub = summarize(&item.lists);
                summary.lists += sub.lists;
                summary.tasks += sub.tasks;
                summary.sub_boards += sub.sub_boards;
            }
        }
    }
    summary
}

/// Appends a board built from `parsed` to `boards` and returns its index
/// in that arena, recursing for every task that has a sub-board. The
/// first call lands at index 0, which is where `save_board` starts from.
fn build_board(boards: &mut Vec<Board>, parsed: Vec<ParsedList>) -> usize {
    let index = boards.len();
    boards.push(Board::default());

    let mut lists = Vec::with_capacity(parsed.len());
    for parsed_list in parsed {
        let mut list = BoardList {
            name: parsed_list.name,
            ..Default::default()
        };
        for parsed_item in parsed_list.items {
            let mut item = BoardItem::new(&parsed_item.text);
            item.done = parsed_item.done;
            if item.done {
                // The legacy format has no timestamps at all, so the best
                // `closed_at` available is the migration time - same as
                // the `created_at`/`modified_at` `BoardItem::new` just set.
                item.closed_at = item.modified_at;
            }
            if !parsed_item.lists.is_empty() {
                item.board = Some(build_board(boards, parsed_item.lists));
            }
            list.items.push(item);
        }
        lists.push(list);
    }
    boards[index].lists = lists;
    index
}

fn parse_legacy(raw: &str) -> Result<Vec<ParsedList>, String> {
    let lns = lex(raw);
    let mut lists = Vec::new();
    let mut i = 0;
    while i < lns.len() {
        match &lns[i].kind {
            Kind::Heading(name) => {
                let name = name.clone();
                i += 1;
                // A root list's tasks sit at indent 0, so the base they
                // have to out-indent is -1.
                let items = parse_items(&lns, &mut i, -1);
                lists.push(ParsedList { name, items });
            }
            _ => {
                return Err(format!(
                    "Line {}: expected a `## <list name>` heading before any task bullet.",
                    lns[i].number
                ));
            }
        }
    }
    Ok(lists)
}

/// Consumes the run of task bullets indented deeper than `base`, together
/// with each one's sub-board, and stops at the first line that belongs to
/// an enclosing level.
fn parse_items(lns: &[Ln], i: &mut usize, base: isize) -> Vec<ParsedItem> {
    let mut items = Vec::new();
    while *i < lns.len() {
        let ln = &lns[*i];
        let Kind::Task { done, text } = &ln.kind else {
            break;
        };
        if ln.indent <= base {
            break;
        }
        let (done, text, indent) = (*done, text.clone(), ln.indent);
        *i += 1;
        let lists = parse_lists(lns, i, indent);
        items.push(ParsedItem { text, done, lists });
    }
    items
}

/// Consumes the run of bare bullets indented deeper than `base` - the
/// lists of the sub-board belonging to the task that just ended.
fn parse_lists(lns: &[Ln], i: &mut usize, base: isize) -> Vec<ParsedList> {
    let mut lists = Vec::new();
    while *i < lns.len() {
        let ln = &lns[*i];
        let Kind::Bullet(name) = &ln.kind else {
            break;
        };
        if ln.indent <= base {
            break;
        }
        let (name, indent) = (name.clone(), ln.indent);
        *i += 1;
        let items = parse_items(lns, i, indent);
        lists.push(ParsedList { name, items });
    }
    lists
}

fn lex(raw: &str) -> Vec<Ln> {
    let mut lns = Vec::new();
    for (offset, line) in raw.lines().enumerate() {
        let number = offset + 1;
        let indent = indent_of(line);
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(name) = trimmed.strip_prefix("## ") {
            lns.push(Ln {
                number,
                indent,
                kind: Kind::Heading(name.trim().to_string()),
            });
            continue;
        }
        // The `# Project Name` title, deeper headings and any prose the
        // file happens to carry are not part of the board - the pre-0.5
        // parser ignored them too.
        if trimmed.starts_with('#') {
            continue;
        }
        let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        else {
            continue;
        };
        let rest = rest.trim();
        let kind = match checkbox(rest) {
            Some((done, text)) => Kind::Task {
                done,
                text: text.to_string(),
            },
            None => Kind::Bullet(rest.to_string()),
        };
        lns.push(Ln {
            number,
            indent,
            kind,
        });
    }
    lns
}

/// Splits a `[ ]`/`[x]` checkbox off the front of a bullet's text,
/// returning the done state and whatever follows it.
fn checkbox(rest: &str) -> Option<(bool, &str)> {
    let (marker, text) = rest.split_at_checked(3)?;
    let done = match marker {
        "[ ]" => false,
        "[x]" | "[X]" => true,
        _ => return None,
    };
    Some((done, text.trim()))
}

fn indent_of(line: &str) -> isize {
    let mut indent = 0;
    for ch in line.chars() {
        match ch {
            ' ' => indent += 1,
            '\t' => indent += 4,
            _ => break,
        }
    }
    indent
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    const LEGACY: &str = r#"# Project Name
## To Do
- [ ] Task 1
- [x] Task 2 with sub-items
  - Sub-tasks
    - [x] Sub-task 1
    - [ ] Sub-task 2
- [ ] Task 3
## Done
- [x] Completed Task
"#;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("oppenheimer_test_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_parses_lists_tasks_and_nested_sub_boards() {
        let lists = parse_legacy(LEGACY).unwrap();

        assert_eq!(lists.len(), 2);
        assert_eq!(lists[0].name, "To Do");
        assert_eq!(lists[1].name, "Done");

        assert_eq!(lists[0].items.len(), 3);
        assert_eq!(lists[0].items[0].text, "Task 1");
        assert!(!lists[0].items[0].done);
        assert!(lists[0].items[0].lists.is_empty());

        assert_eq!(lists[0].items[1].text, "Task 2 with sub-items");
        assert!(lists[0].items[1].done);
        let sub = &lists[0].items[1].lists;
        assert_eq!(sub.len(), 1);
        assert_eq!(sub[0].name, "Sub-tasks");
        assert_eq!(sub[0].items.len(), 2);
        assert!(sub[0].items[0].done);
        assert!(!sub[0].items[1].done);

        // The task following a sub-board belongs to the outer list again,
        // not to the sub-board's list.
        assert_eq!(lists[0].items[2].text, "Task 3");
        assert!(lists[0].items[2].lists.is_empty());

        assert_eq!(lists[1].items.len(), 1);
        assert_eq!(lists[1].items[0].text, "Completed Task");
    }

    #[test]
    fn test_parses_sub_boards_nested_more_than_one_level_deep() {
        let legacy = "\
## To Do
- [ ] Outer
  - Middle list
    - [ ] Inner
      - Deepest list
        - [x] Deepest task
- [ ] Back outside
";
        let lists = parse_legacy(legacy).unwrap();
        assert_eq!(lists[0].items.len(), 2);
        assert_eq!(lists[0].items[1].text, "Back outside");

        let middle = &lists[0].items[0].lists;
        assert_eq!(middle[0].name, "Middle list");
        let deepest = &middle[0].items[0].lists;
        assert_eq!(deepest[0].name, "Deepest list");
        assert_eq!(deepest[0].items[0].text, "Deepest task");
        assert!(deepest[0].items[0].done);
    }

    #[test]
    fn test_tasks_before_any_heading_are_an_error() {
        let err = parse_legacy("- [ ] Homeless task\n").unwrap_err();
        assert!(err.contains("Line 1"), "{err}");
    }

    #[test]
    fn test_migrate_writes_task_files_and_board_meta() {
        let dir = temp_dir("migrate_writes");
        let source = dir.join("board.md");
        fs::write(&source, LEGACY).unwrap();
        let target = dir.join("my_project");

        let summary = migrate(&source, &target).unwrap();
        assert_eq!(summary.lists, 3); // To Do, Done, Sub-tasks
        assert_eq!(summary.tasks, 6);
        assert_eq!(summary.sub_boards, 1);

        let meta = fs::read_to_string(target.join("board.toml")).unwrap();
        assert!(meta.contains("name = \"To Do\""), "{meta}");
        assert!(meta.contains("name = \"Done\""), "{meta}");

        // Every task became its own `<id>.md`, and the one with a
        // sub-board got a folder named with the same id next to it.
        let task_files: Vec<PathBuf> = fs::read_dir(&target)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "md"))
            .collect();
        assert_eq!(task_files.len(), 4);

        let sub_dirs: Vec<PathBuf> = fs::read_dir(&target)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        assert_eq!(sub_dirs.len(), 1);
        assert!(sub_dirs[0].join("board.toml").exists());

        let bodies: Vec<String> = task_files
            .iter()
            .map(|p| fs::read_to_string(p).unwrap())
            .collect();
        let done_task = bodies
            .iter()
            .find(|b| b.contains("# Task 2 with sub-items"))
            .expect("migrated task file");
        assert!(done_task.starts_with("+++\n"), "{done_task}");
        assert!(done_task.contains("done = true"), "{done_task}");
        assert!(done_task.contains("closed_at = "), "{done_task}");

        let open_task = bodies
            .iter()
            .find(|b| b.contains("# Task 1"))
            .expect("migrated task file");
        assert!(open_task.contains("done = false"), "{open_task}");
        assert!(!open_task.contains("closed_at = "), "{open_task}");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_migrate_refuses_an_existing_target_and_leaves_it_alone() {
        let dir = temp_dir("migrate_existing");
        let source = dir.join("board.md");
        fs::write(&source, LEGACY).unwrap();
        let target = dir.join("my_project");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("keep-me"), "untouched").unwrap();

        let err = migrate(&source, &target).unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(
            fs::read_to_string(target.join("keep-me")).unwrap(),
            "untouched"
        );
        assert!(!target.join("board.toml").exists());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_migrate_creates_nothing_when_the_source_is_not_a_board() {
        let dir = temp_dir("migrate_not_a_board");
        let source = dir.join("board.md");
        fs::write(&source, "# Just some notes\n\nNothing to see here.\n").unwrap();
        let target = dir.join("my_project");

        let err = migrate(&source, &target).unwrap_err();
        assert!(err.contains("No `## <list name>` headings"), "{err}");
        assert!(!target.exists());

        fs::remove_dir_all(&dir).unwrap();
    }
}
