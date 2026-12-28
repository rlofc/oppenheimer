//! Runs `next` on a scratch board, with a scratch config, to check where it
//! stops.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn board(name: &str, divider: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oppenheimer_next_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("kanban")).unwrap();
    let meta =
        format!("[[list]]\nname = \"NEXT\"\n{divider}\nitems = [\"one\", \"two\", \"three\"]\n");
    fs::write(dir.join("kanban/board.toml"), meta).unwrap();
    for (id, claimed) in [
        ("one", "claimed = \"claude\"\n"),
        ("two", ""),
        ("three", ""),
    ] {
        let task = format!("+++\ndone = false\n{claimed}+++\n# {id}\n");
        fs::write(dir.join(format!("kanban/{id}.md")), task).unwrap();
    }
    dir
}

fn next_task_id(dir: &PathBuf) -> Result<String, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_oppenheimer"))
        .args(["kanban", "next"])
        .current_dir(dir)
        .env("HOME", dir)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .output()
        .unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap().trim().to_string();
    if output.status.success() {
        let path = PathBuf::from(text(output.stdout));
        Ok(path.file_stem().unwrap().to_str().unwrap().to_string())
    } else {
        assert!(output.stdout.is_empty());
        Err(text(output.stderr))
    }
}

#[test]
fn next_takes_the_first_free_task_above_the_divider() {
    for (name, divider) in [
        ("unplaced", ""),
        ("under_two", "divider_after = \"two\""),
        ("under_last", "divider_after = \"three\""),
    ] {
        let dir = board(name, divider);
        assert_eq!(next_task_id(&dir).as_deref(), Ok("two"), "{name}");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn next_says_so_when_the_only_free_tasks_are_under_the_divider() {
    for (name, divider) in [
        ("on_top", "divider_after = \"\""),
        ("under_one", "divider_after = \"one\""),
    ] {
        let dir = board(name, divider);
        let error = next_task_id(&dir).unwrap_err();
        assert!(error.contains("above the divider in 'NEXT'"), "{error}");
        let _ = fs::remove_dir_all(&dir);
    }
}
