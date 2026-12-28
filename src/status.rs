//! Status lines that agents post while they work on a task, kept in the board's
//! `.status/<task id>.txt`. The board shows each task's last line.

use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::App;

const STATUS_DIR: &str = ".status";
/// Long enough for any one status line, short enough to read every idle tick.
const TAIL_BYTES: u64 = 4096;
const MAX_LINE_CHARS: usize = 500;

pub(crate) fn board_status_dir(board_dir: &Path) -> PathBuf {
    board_dir.join(STATUS_DIR)
}

/// The same board in the main checkout when `board_dir` sits in a linked
/// git worktree. Statuses belong there, where the user's board reads them.
pub(crate) fn main_checkout_board(board_dir: &Path) -> Option<PathBuf> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(board_dir)
        .args([
            "rev-parse",
            "--path-format=absolute",
            "--show-toplevel",
            "--git-common-dir",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    let mut lines = stdout.lines();
    let toplevel = Path::new(lines.next()?).canonicalize().ok()?;
    let common_dir = Path::new(lines.next()?).canonicalize().ok()?;
    if common_dir.file_name()? != ".git" {
        return None;
    }
    let main_root = common_dir.parent()?;
    if main_root == toplevel {
        return None;
    }
    let board_in_repo = board_dir.canonicalize().ok()?;
    let relative = board_in_repo.strip_prefix(&toplevel).ok()?;
    Some(main_root.join(relative))
}

pub(crate) fn append(status_dir: &Path, task_id: &str, line: &str) -> io::Result<()> {
    let line: String = sanitize(line).chars().take(MAX_LINE_CHARS).collect();
    if line.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "A status line can't be empty.",
        ));
    }
    fs::create_dir_all(status_dir)?;
    let gitignore = status_dir.join(".gitignore");
    if !gitignore.exists() {
        fs::write(gitignore, "*\n")?;
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(status_dir.join(format!("{task_id}.txt")))?;
    // One write, so concurrent appends can't interleave mid-line.
    file.write_all(format!("{line}\n").as_bytes())
}

pub(crate) fn last_line(status_dir: &Path, task_id: &str) -> Option<String> {
    let mut file = fs::File::open(status_dir.join(format!("{task_id}.txt"))).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(TAIL_BYTES)))
        .ok()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).ok()?;
    String::from_utf8_lossy(&tail)
        .lines()
        .rev()
        .map(sanitize)
        .find(|line| !line.is_empty())
}

/// Keeps a status on one line, and terminal escapes out of the TUI.
fn sanitize(line: &str) -> String {
    line.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

impl App {
    pub(crate) fn refresh_statuses(&mut self, board_index: usize, board_dir: &Path) {
        let status_dir = board_status_dir(board_dir);
        let has_statuses = status_dir.is_dir();
        for list in self.boards[board_index].lists.iter_mut() {
            for item in list.items.iter_mut() {
                item.status = has_statuses
                    .then(|| last_line(&status_dir, &item.id))
                    .flatten();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("oppenheimer_status_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn last_line_is_the_latest_non_empty_append() {
        let dir = temp_dir("last_line");
        append(&dir, "task1", "reading the code").unwrap();
        append(&dir, "task1", "running tests").unwrap();
        fs::OpenOptions::new()
            .append(true)
            .open(dir.join("task1.txt"))
            .unwrap()
            .write_all(b"\n\n")
            .unwrap();

        assert_eq!(last_line(&dir, "task1").as_deref(), Some("running tests"));
        assert_eq!(last_line(&dir, "task2"), None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn append_keeps_a_status_on_one_line_without_control_characters() {
        let dir = temp_dir("sanitize");
        append(&dir, "task1", "  first\nsecond \x1b[31mred\t ").unwrap();

        assert_eq!(
            fs::read_to_string(dir.join("task1.txt")).unwrap(),
            "first second  [31mred\n"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn append_refuses_an_empty_status() {
        let dir = temp_dir("empty");

        let err = append(&dir, "task1", " \n\t").unwrap_err();

        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert!(!dir.join("task1.txt").exists());
    }

    #[test]
    fn last_line_reads_only_the_tail_of_a_long_file() {
        let dir = temp_dir("tail");
        for step in 0..1000 {
            append(&dir, "task1", &format!("step {step}")).unwrap();
        }

        assert_eq!(last_line(&dir, "task1").as_deref(), Some("step 999"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn append_hides_the_status_dir_from_git() {
        let dir = temp_dir("gitignore");
        append(&dir, "task1", "hello").unwrap();

        assert_eq!(fs::read_to_string(dir.join(".gitignore")).unwrap(), "*\n");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refresh_statuses_loads_each_task_s_last_line() {
        let dir = temp_dir("refresh");
        let mut app = App {
            boards: vec![crate::Board::default()],
            ..Default::default()
        };
        let mut with_status = crate::BoardItem::new("Task A");
        with_status.id = "taska".to_string();
        let mut without_status = crate::BoardItem::new("Task B");
        without_status.id = "taskb".to_string();
        app.boards[0].lists.push(crate::BoardList {
            name: "TODO".to_string(),
            items: vec![with_status, without_status],
            ..Default::default()
        });
        append(&board_status_dir(&dir), "taska", "running tests").unwrap();

        app.refresh_statuses(0, &dir);

        let items = &app.boards[0].lists[0].items;
        assert_eq!(items[0].status.as_deref(), Some("running tests"));
        assert_eq!(items[1].status, None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refresh_statuses_clears_them_once_the_dir_is_gone() {
        let dir = temp_dir("refresh_cleared");
        let mut app = App {
            boards: vec![crate::Board::default()],
            ..Default::default()
        };
        let mut item = crate::BoardItem::new("Task A");
        item.id = "taska".to_string();
        item.status = Some("stale".to_string());
        app.boards[0].lists.push(crate::BoardList {
            name: "TODO".to_string(),
            items: vec![item],
            ..Default::default()
        });

        app.refresh_statuses(0, &dir);

        assert_eq!(app.boards[0].lists[0].items[0].status, None);
    }

    fn git(dir: &Path, args: &[&str]) {
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success());
    }

    #[test]
    fn a_worktree_board_maps_to_the_main_checkout() {
        let root = temp_dir("worktree");
        let main = root.join("main");
        fs::create_dir_all(main.join("sub/board")).unwrap();
        git(&main, &["init", "-q"]);
        git(&main, &["commit", "-q", "--allow-empty", "-m", "init"]);
        git(&main, &["worktree", "add", "-q", "../linked"]);
        let linked_board = root.join("linked/sub/board");
        fs::create_dir_all(&linked_board).unwrap();

        assert_eq!(
            main_checkout_board(&linked_board),
            Some(main.canonicalize().unwrap().join("sub/board"))
        );
        assert_eq!(main_checkout_board(&main.join("sub/board")), None);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_board_outside_git_stays_where_it_is() {
        let dir = temp_dir("no_git");
        fs::create_dir_all(&dir).unwrap();

        assert_eq!(main_checkout_board(&dir), None);

        let _ = fs::remove_dir_all(&dir);
    }
}
