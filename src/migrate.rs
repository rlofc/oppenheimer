//! Turns a board from before 0.6, a single markdown file, into a board folder.

use std::path::Path;

use crate::{App, Board, BoardItem, BoardList};

#[derive(Debug)]
pub struct MigrationSummary {
    pub lists: usize,
    pub tasks: usize,
    pub sub_boards: usize,
}

#[derive(Debug, PartialEq)]
struct ParsedList {
    name: String,
    items: Vec<ParsedItem>,
}

#[derive(Debug, PartialEq)]
struct ParsedItem {
    text: String,
    done: bool,
    sub_board_lists: Vec<ParsedList>,
}

struct BoardLine {
    number: usize,
    indent: isize,
    kind: LineKind,
}

enum LineKind {
    /// `## <name>`
    RootList(String),
    /// `- [ ] <text>` or `- [x] <text>`
    Task { done: bool, text: String },
    /// `- <name>`, indented under a task
    SubBoardList(String),
}

/// Parses the whole source first, so a malformed one leaves nothing behind.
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
            "No `## <list name>` headings found in '{}'. Is this a pre-0.6 oppenheimer board file?",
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
            if !item.sub_board_lists.is_empty() {
                summary.sub_boards += 1;
                let sub = summarize(&item.sub_board_lists);
                summary.lists += sub.lists;
                summary.tasks += sub.tasks;
                summary.sub_boards += sub.sub_boards;
            }
        }
    }
    summary
}

/// Adds the board ahead of its sub-boards and returns its index, so the root
/// board gets index 0, where saving starts.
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
                // The old format has no dates, so the time of the migration has
                // to do.
                item.closed_at = item.modified_at;
            }
            if !parsed_item.sub_board_lists.is_empty() {
                item.board = Some(build_board(boards, parsed_item.sub_board_lists));
            }
            list.items.push(item);
        }
        lists.push(list);
    }
    boards[index].lists = lists;
    index
}

/// Below zero, since a root list's tasks aren't indented under it.
const ROOT_LIST_INDENT: isize = -1;

fn parse_legacy(raw: &str) -> Result<Vec<ParsedList>, String> {
    let board_lines = lex(raw);
    let mut lists = Vec::new();
    let mut i = 0;
    while i < board_lines.len() {
        match &board_lines[i].kind {
            LineKind::RootList(name) => {
                let name = name.clone();
                i += 1;
                let items = parse_items(&board_lines, &mut i, ROOT_LIST_INDENT);
                lists.push(ParsedList { name, items });
            }
            _ => {
                return Err(format!(
                    "Line {}: expected a `## <list name>` heading before any task bullet.",
                    board_lines[i].number
                ));
            }
        }
    }
    Ok(lists)
}

fn parse_items(board_lines: &[BoardLine], i: &mut usize, parent_indent: isize) -> Vec<ParsedItem> {
    let mut items = Vec::new();
    while *i < board_lines.len() {
        let line = &board_lines[*i];
        let LineKind::Task { done, text } = &line.kind else {
            break;
        };
        if line.indent <= parent_indent {
            break;
        }
        let (done, text, indent) = (*done, text.clone(), line.indent);
        *i += 1;
        let sub_board_lists = parse_lists(board_lines, i, indent);
        items.push(ParsedItem {
            text,
            done,
            sub_board_lists,
        });
    }
    items
}

fn parse_lists(board_lines: &[BoardLine], i: &mut usize, parent_indent: isize) -> Vec<ParsedList> {
    let mut lists = Vec::new();
    while *i < board_lines.len() {
        let line = &board_lines[*i];
        let LineKind::SubBoardList(name) = &line.kind else {
            break;
        };
        if line.indent <= parent_indent {
            break;
        }
        let (name, indent) = (name.clone(), line.indent);
        *i += 1;
        let items = parse_items(board_lines, i, indent);
        lists.push(ParsedList { name, items });
    }
    lists
}

fn lex(raw: &str) -> Vec<BoardLine> {
    let mut board_lines = Vec::new();
    for (offset, line) in raw.lines().enumerate() {
        let number = offset + 1;
        let indent = indent_of(line);
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(name) = trimmed.strip_prefix("## ") {
            board_lines.push(BoardLine {
                number,
                indent,
                kind: LineKind::RootList(name.trim().to_string()),
            });
            continue;
        }
        // The title, deeper headings and other text aren't part of the board.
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
        let kind = match split_checkbox(rest) {
            Some((done, text)) => LineKind::Task {
                done,
                text: text.to_string(),
            },
            None => LineKind::SubBoardList(rest.to_string()),
        };
        board_lines.push(BoardLine {
            number,
            indent,
            kind,
        });
    }
    board_lines
}

fn split_checkbox(rest: &str) -> Option<(bool, &str)> {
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
        assert!(lists[0].items[0].sub_board_lists.is_empty());

        assert_eq!(lists[0].items[1].text, "Task 2 with sub-items");
        assert!(lists[0].items[1].done);
        let sub = &lists[0].items[1].sub_board_lists;
        assert_eq!(sub.len(), 1);
        assert_eq!(sub[0].name, "Sub-tasks");
        assert_eq!(sub[0].items.len(), 2);
        assert!(sub[0].items[0].done);
        assert!(!sub[0].items[1].done);

        assert_eq!(lists[0].items[2].text, "Task 3");
        assert!(lists[0].items[2].sub_board_lists.is_empty());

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

        let middle = &lists[0].items[0].sub_board_lists;
        assert_eq!(middle[0].name, "Middle list");
        let deepest = &middle[0].items[0].sub_board_lists;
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
        assert_eq!(summary.lists, ["To Do", "Done", "Sub-tasks"].len());
        assert_eq!(summary.tasks, 6);
        assert_eq!(summary.sub_boards, 1);

        let meta = fs::read_to_string(target.join("board.toml")).unwrap();
        assert!(meta.contains("name = \"To Do\""), "{meta}");
        assert!(meta.contains("name = \"Done\""), "{meta}");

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
