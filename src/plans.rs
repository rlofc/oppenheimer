//! Checks that a task's plan is recorded in `plans/<task id>.md`, beside the
//! board. A project opts in with a `plans/.oppenheimer` file.

use std::fs;
use std::path::{Path, PathBuf};

const OPT_IN_MARKER: &str = "plans/.oppenheimer";
const CHANGES_HEADING: &str = "## Changes";

pub(crate) fn claim_reminder(board_dir: &Path, task_id: &str) -> Option<String> {
    project_recording_plans(board_dir)?;
    Some(format!(
        "Once the plan is approved, save it in plans/{task_id}.md before the first code edit, \
         and put 'Plan: plans/{task_id}.md' right under the task's title."
    ))
}

pub(crate) fn check_recorded(board_dir: &Path, task_id: &str, content: &str) -> Result<(), String> {
    let Some(project_dir) = project_recording_plans(board_dir) else {
        return Ok(());
    };

    // Only the first line counts, so a `Plan:` quoted in a Story doesn't.
    let plan = content
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("Plan:"))
        .map(without_backticks)
        .filter(|plan| !plan.is_empty())
        .ok_or_else(|| {
            format!(
                "Task '{task_id}' has no plan recorded. Save the approved plan in \
                 plans/{task_id}.md and put 'Plan: plans/{task_id}.md' right under the task's \
                 title, or 'Plan: none, <why>' if it needs no plan."
            )
        })?;

    let (path_or_none, reason) = plan.split_once(',').unwrap_or((plan, ""));
    if without_backticks(path_or_none) == "none" {
        if reason.trim().is_empty() {
            return Err(format!(
                "Task '{task_id}' doesn't say why it has no plan. Write 'Plan: none, <why>' \
                 right under its title."
            ));
        }
        return Ok(());
    }

    let plan_text = fs::read_to_string(project_dir.join(plan)).map_err(|err| {
        format!(
            "Task '{task_id}' links the plan {plan}, which can't be read from {}: {err}. Save \
             the approved plan there, or correct the 'Plan:' line under the task's title.",
            project_dir.display()
        )
    })?;

    let missing_blueprint = lines_outside_code_blocks(&plan_text)
        .filter_map(|line| line.strip_prefix("Blueprint:"))
        .map(without_backticks)
        .filter(|path| !path.starts_with("http://") && !path.starts_with("https://"))
        .find(|path| !project_dir.join(path).is_file());
    if let Some(path) = missing_blueprint {
        return Err(format!(
            "Task '{task_id}' can't be closed: {plan} links the blueprint '{path}', which isn't \
             a file in {}. Save the blueprint there, or correct the 'Blueprint:' line.",
            project_dir.display()
        ));
    }

    if !lists_changes(&plan_text) {
        return Err(format!(
            "Task '{task_id}' can't be closed: {plan} has nothing under '{CHANGES_HEADING}'. \
             List how the work departed from the approved plan, or write 'None.' A sample in a \
             code block doesn't count."
        ));
    }
    Ok(())
}

fn project_recording_plans(board_dir: &Path) -> Option<PathBuf> {
    // Resolved first: a bare name like `kanban` has an empty parent.
    let project_dir = board_dir.canonicalize().ok()?.parent()?.to_path_buf();
    project_dir
        .join(OPT_IN_MARKER)
        .is_file()
        .then_some(project_dir)
}

fn without_backticks(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || c == '`')
}

/// Leaves out ``` blocks, so a plan can show samples of this format.
fn lines_outside_code_blocks(markdown: &str) -> impl Iterator<Item = &str> {
    let mut open_fence = 0;
    markdown.lines().filter(move |line| {
        let backticks = fence_length(line);
        let is_fence = if open_fence == 0 {
            backticks > 0
        } else {
            backticks >= open_fence && line.trim().len() == backticks
        };
        if is_fence {
            open_fence = if open_fence == 0 { backticks } else { 0 };
        }
        !is_fence && open_fence == 0
    })
}

/// Zero for a line that doesn't start or end a ``` block.
fn fence_length(line: &str) -> usize {
    let line = line.trim_start();
    let after_backticks = line.trim_start_matches('`');
    let backticks = line.len() - after_backticks.len();
    if backticks >= 3 && !after_backticks.contains('`') {
        backticks
    } else {
        0
    }
}

/// Reads the last `## Changes`, since the approved plan above it may have a
/// section of that name too.
fn lists_changes(plan_text: &str) -> bool {
    let lines: Vec<&str> = plan_text.lines().collect();
    let Some(heading) = lines
        .iter()
        .rposition(|line| line.trim_end() == CHANGES_HEADING)
    else {
        return false;
    };
    let after_heading = &lines[heading + 1..];
    // Judged only by what follows: the agent can't fix the approved plan above.
    let fences_after = after_heading
        .iter()
        .filter(|line| fence_length(line) > 0)
        .count();
    let is_sample_in_a_code_block = fences_after % 2 == 1;
    !is_sample_in_a_code_block
        && after_heading
            .iter()
            .take_while(|line| !line.starts_with("# ") && !line.starts_with("## "))
            .any(|line| !line.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINKED: &str = "Plan: plans/nipsoup5.md\n\n## Story";

    struct Project {
        dir: PathBuf,
    }

    impl Project {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "oppenheimer_test_plans_{name}_{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("kanban")).unwrap();
            Project { dir }
        }

        fn recording_plans(name: &str) -> Self {
            let project = Project::new(name);
            project.write(OPT_IN_MARKER, "");
            project
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn check(&self, content: &str) -> Result<(), String> {
            check_recorded(&self.dir.join("kanban"), "nipsoup5", content)
        }

        fn check_plan(&self, plan_text: &str) -> Result<(), String> {
            self.write("plans/nipsoup5.md", plan_text);
            self.check(LINKED)
        }
    }

    #[test]
    fn a_project_without_the_marker_is_left_alone() {
        let project = Project::new("no_marker");
        let board = project.dir.join("kanban");
        assert_eq!(project.check("## Story"), Ok(()));
        assert_eq!(claim_reminder(&board, "nipsoup5"), None);

        project.write("plans/unrelated.md", "# Some other plan");
        assert_eq!(project.check("## Story"), Ok(()));
        assert_eq!(claim_reminder(&board, "nipsoup5"), None);
    }

    #[test]
    fn claiming_names_the_plan_file() {
        let project = Project::recording_plans("reminder");
        let reminder = claim_reminder(&project.dir.join("kanban"), "nipsoup5").unwrap();
        assert!(reminder.contains("plans/nipsoup5.md"), "{reminder}");
    }

    #[test]
    fn a_task_without_a_plan_line_fails() {
        let project = Project::recording_plans("no_line");
        for content in ["", "## Story", "Plan:", "Plan: ``"] {
            let err = project.check(content).unwrap_err();
            assert!(err.contains("plans/nipsoup5.md"), "{content:?}: {err}");
        }
    }

    #[test]
    fn a_plan_line_further_down_does_not_count() {
        let project = Project::recording_plans("late_line");
        project.write("plans/nipsoup5.md", "## Changes\n\nNone.");
        assert!(project.check(&format!("## Story\n\n{LINKED}")).is_err());
        assert_eq!(project.check(LINKED), Ok(()));
    }

    #[test]
    fn a_task_that_needs_no_plan_has_to_say_why() {
        let project = Project::recording_plans("none");
        assert_eq!(
            project.check("Plan: none, built as part of kaimnist"),
            Ok(())
        );
        for content in ["Plan: none", "Plan: none,", "Plan: `none`"] {
            let err = project.check(content).unwrap_err();
            assert!(err.contains("Plan: none, <why>"), "{content:?}: {err}");
        }
    }

    #[test]
    fn a_missing_plan_file_fails() {
        let project = Project::recording_plans("missing_file");
        let err = project.check(LINKED).unwrap_err();
        assert!(err.contains("plans/nipsoup5.md"), "{err}");
    }

    #[test]
    fn a_plan_that_lists_no_changes_fails() {
        let project = Project::recording_plans("no_changes");
        for plan in [
            "# Plan",
            "# Plan\n\n## Changes",
            "# Plan\n\n## Changes\n\n  \n",
            "# Plan\n\n## Changes\n\n## Notes\n\nText.",
            "# Plan\n\n## Changes\n# Next\n\nText.",
            "# Plan\n\n### Changes\n\nNone.",
        ] {
            let err = project.check_plan(plan).unwrap_err();
            assert!(err.contains("## Changes"), "{plan:?}: {err}");
        }
    }

    #[test]
    fn none_and_a_listed_change_both_pass() {
        let project = Project::recording_plans("changes");
        for changes in [
            "None.",
            "- 2026-12-27: Ten moves, not all.",
            "### Menus",
            "Ran it as:\n\n```bash\ncargo test\n```",
        ] {
            let plan = format!("# Plan\n\nText.\n\n## Changes\n\n{changes}\n");
            assert_eq!(project.check_plan(&plan), Ok(()), "{changes}");
        }
    }

    #[test]
    fn a_changes_section_in_the_approved_plan_does_not_count() {
        let project = Project::recording_plans("planned_changes");
        let approved = "# Plan\n\n## Changes\n\nRename the parser.\n\n## Changes\n";
        assert!(project.check_plan(approved).is_err());
        assert_eq!(project.check_plan(&format!("{approved}\nNone.")), Ok(()));
    }

    #[test]
    fn a_linked_blueprint_must_exist() {
        let project = Project::recording_plans("blueprint");
        let plan = "# Plan\n\nBlueprint: `designs/menu.json`\n\n## Changes\n\nNone.";
        let err = project.check_plan(plan).unwrap_err();
        assert!(err.contains("designs/menu.json"), "{err}");

        project.write("designs/menu.json", "{}");
        assert_eq!(project.check_plan(plan), Ok(()));

        let online = "Blueprint: https://example.com/menu.json\n\n## Changes\n\nNone.";
        assert_eq!(project.check_plan(online), Ok(()));
    }

    #[test]
    fn samples_in_code_blocks_do_not_count() {
        let project = Project::recording_plans("samples");
        let sample = "Blueprint: designs/sample.json\n\n## Changes\n\nNone.\n";
        for quoted in [
            format!("```markdown\n{sample}```\n"),
            format!("````\n```markdown\n{sample}```\n{sample}````\n"),
        ] {
            let plan = format!("# Plan\n\n{quoted}");
            let err = project.check_plan(&plan).unwrap_err();
            assert!(err.contains("nothing under"), "{err}");

            let plan = format!("{plan}\n## Changes\n\nNone.\n");
            assert_eq!(project.check_plan(&plan), Ok(()));
        }
    }

    #[test]
    fn code_blocks_in_the_approved_plan_never_hide_the_changes() {
        let project = Project::recording_plans("backticks");
        for approved in [
            "```text\n```rust\n```",
            "```Plan:``` must come first.",
            "```markdown\n    ```\n```",
            "- ```bash\n  cargo test\n  ```",
            "```text\nnever closed",
        ] {
            let plan = format!("# Plan\n\n{approved}\n\n## Changes\n");
            assert!(project.check_plan(&plan).is_err(), "{approved}");
            assert_eq!(project.check_plan(&format!("{plan}\nNone.")), Ok(()));
        }
    }

    #[test]
    fn a_task_can_link_the_plan_of_another() {
        let project = Project::recording_plans("shared");
        project.write("plans/kaimnist.md", "# Plan\n\n## Changes\n\nNone.");
        assert_eq!(project.check("Plan: plans/kaimnist.md"), Ok(()));
    }
}
