//! Runs the program on a scratch project to check what `claim` and `close`
//! do where plans are recorded. Its config is a scratch one too.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Project {
    dir: PathBuf,
    task_file: PathBuf,
}

impl Project {
    fn with_a_task(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("oppenheimer_cli_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("kanban")).unwrap();
        fs::write(
            dir.join("kanban/board.toml"),
            "[[list]]\nname = \"NEXT\"\nitems = []\n",
        )
        .unwrap();
        let mut project = Project {
            dir,
            task_file: PathBuf::new(),
        };
        let added = project.run(&["add", "Play from menus #web", "--list=NEXT"]);
        project.task_file = printed_path(&added);
        project
    }

    fn record_plans(&self) {
        fs::create_dir_all(self.dir.join("plans")).unwrap();
        fs::write(self.dir.join("plans/.oppenheimer"), "").unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_from(&self.dir, "kanban", args)
    }

    fn run_from(&self, current_dir: &Path, board: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_oppenheimer"))
            .arg(board)
            .args(args)
            .current_dir(current_dir)
            .env("HOME", &self.dir)
            .env("XDG_CONFIG_HOME", self.dir.join("config"))
            .output()
            .unwrap()
    }

    fn close(&self) -> Output {
        self.run(&["close", &format!("--id={}", self.task_file.display())])
    }

    fn claim(&self) -> Output {
        self.run(&["claim", self.task_file.to_str().unwrap(), "--id=claude"])
    }

    fn task_id(&self) -> &str {
        self.task_file.file_stem().unwrap().to_str().unwrap()
    }

    fn task_and_board(&self) -> [String; 2] {
        [
            fs::read_to_string(&self.task_file).unwrap(),
            fs::read_to_string(self.dir.join("kanban/board.toml")).unwrap(),
        ]
    }
}

fn printed_path(output: &Output) -> PathBuf {
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout.clone()).unwrap();
    let path = Path::new(stdout.strip_suffix('\n').unwrap()).to_path_buf();
    assert!(path.is_file(), "stdout isn't just the path: {stdout:?}");
    path
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn close_refuses_until_the_plan_is_recorded() {
    let project = Project::with_a_task("refuses");
    project.record_plans();
    let before = project.task_and_board();

    let refused = project.close();

    let plan = format!("plans/{}.md", project.task_id());
    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.stdout.is_empty());
    assert!(stderr(&refused).contains(&plan), "{refused:?}");
    assert_eq!(project.task_and_board(), before);

    fs::write(
        &project.task_file,
        format!("{}\nPlan: {plan}\n", before[0].trim_end()),
    )
    .unwrap();
    fs::write(project.dir.join(&plan), "# Plan\n\n## Changes\n\nNone.\n").unwrap();
    assert_eq!(printed_path(&project.close()), project.task_file);
    assert!(project.task_and_board()[0].contains("done = true"));
}

#[test]
fn a_board_named_from_inside_its_folder_is_checked_too() {
    let project = Project::with_a_task("inside");
    project.record_plans();
    let id = format!("--id={}", project.task_id());

    let refused = project.run_from(&project.dir.join("kanban"), ".", &["close", &id]);

    assert_eq!(refused.status.code(), Some(1));
    assert!(stderr(&refused).contains("no plan recorded"), "{refused:?}");
}

#[test]
fn a_closed_task_closes_again_without_a_check() {
    let project = Project::with_a_task("closed");
    printed_path(&project.close());
    project.record_plans();
    let before = project.task_and_board();

    printed_path(&project.close());

    assert_eq!(project.task_and_board(), before);
}

#[test]
fn claim_prints_its_reminder_on_stderr_only() {
    let project = Project::with_a_task("claim");
    let unrecorded = project.claim();
    assert_eq!(printed_path(&unrecorded), project.task_file);
    assert_eq!(stderr(&unrecorded), "");

    project.record_plans();
    let recorded = project.claim();
    assert_eq!(printed_path(&recorded), project.task_file);
    let plan = format!("plans/{}.md", project.task_id());
    assert!(stderr(&recorded).contains(&plan), "{recorded:?}");
}

#[test]
fn the_installed_skill_explains_how_to_record_a_plan() {
    let project = Project::with_a_task("skill");
    let skill = fs::read_to_string(printed_path(&project.run(&["install-skill"]))).unwrap();
    assert!(skill.contains("\n## Recording the plan\n"));
    assert!(skill.contains("exists beside `kanban/`"));
    assert!(!skill.contains("{board_name}"));
}
