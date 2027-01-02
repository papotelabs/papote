//! A workspace's `.papote/instructions.md` through the conditions: the person's comments kept,
//! a heading emptied by a block left out left out too, and the check lessons make.

use super::{Setup, block_faults, ends_in_block, render_workspace};

#[test]
fn a_file_without_markers_is_sent_byte_for_byte_comments_included() {
    let text = "<!-- The person's own comment. -->\n# Rules\r\n\r\n\n\n  Run tests.\n<!--x-->\n";
    assert_eq!(render_workspace(text, &Setup::default()), text);
    // A comment that merely holds the word is no marker.
    let text = "<!-- whenever you can -->\nKeep it short.\n<!-- endless -->";
    assert_eq!(render_workspace(text, &Setup::default()), text);
}

#[test]
fn with_markers_only_the_markers_go_and_the_persons_comments_stay() {
    let text = "<!-- Mine. -->\nA.\n\n<!-- when tool:git.stage -->\nStage.\n<!-- end -->\n\nB.";
    assert_eq!(
        render_workspace(text, &Setup::default()),
        "<!-- Mine. -->\nA.\n\nB."
    );
    assert_eq!(
        render_workspace(text, &Setup::offering(["git.stage"])),
        "<!-- Mine. -->\nA.\n\nStage.\n\nB."
    );
}

#[test]
fn each_condition_is_judged_against_the_setup() {
    let text = "<!-- when tool:wiki.* -->\nW.\n<!-- end -->\n<!-- when plugin:runner -->\nR.\n\
                <!-- end -->\n<!-- when git -->\nG.\n<!-- end -->\n<!-- when tol:typo -->\nT.\n<!-- end -->";
    assert_eq!(render_workspace(text, &Setup::default()), "T.");
    let all = Setup {
        tools: ["wiki.read".to_owned()].into(),
        plugins: ["runner".to_owned()].into(),
        git: true,
    };
    assert_eq!(render_workspace(text, &all), "W.\nR.\nG.\nT.");
}

#[test]
fn a_heading_left_with_nothing_under_it_is_not_written() {
    let text = "## Always\nA.\n\n## For Git\n<!-- when git -->\nPull first.\n<!-- end -->\n\n\
                ## Also\nB.\n";
    assert_eq!(
        render_workspace(text, &Setup::default()),
        "## Always\nA.\n\n## Also\nB.\n"
    );
    let git = Setup {
        git: true,
        ..Setup::default()
    };
    assert_eq!(
        render_workspace(text, &git),
        "## Always\nA.\n\n## For Git\nPull first.\n\n## Also\nB.\n"
    );
}

#[test]
fn a_section_emptied_of_its_subsections_goes_and_one_with_text_stays() {
    let text = "# Top\n## Sub\n<!-- when git -->\nX.\n<!-- end -->\n# Kept\nIntro.\n## Empty\n\
                <!-- when git -->\nY.\n<!-- end -->";
    assert_eq!(render_workspace(text, &Setup::default()), "# Kept\nIntro.");
    // A heading that had nothing under it in the first place is the person's: kept.
    let text = "## Later\n\n<!-- when git -->\nX.\n<!-- end -->\nA.\n## Empty on purpose\n";
    assert_eq!(
        render_workspace(text, &Setup::default()),
        "## Later\n\nA.\n## Empty on purpose\n"
    );
}

#[test]
fn a_hash_line_in_a_code_fence_is_no_heading() {
    let text = "Run:\n```sh\n# a comment\n<!-- when git -->\ngit pull\n<!-- end -->";
    assert_eq!(
        render_workspace(text, &Setup::default()),
        "Run:\n```sh\n# a comment"
    );
}

#[test]
fn everything_left_out_leaves_nothing() {
    let text = "<!-- when git -->\n## Git\nPull first.\n<!-- end -->\n";
    assert_eq!(render_workspace(text, &Setup::default()).trim(), "");
}

#[test]
fn the_faults_a_lesson_may_not_add_are_found() {
    assert!(block_faults("A.\n<!-- when git -->\nB.\n<!-- end -->\nC.").is_empty());
    assert!(block_faults("No markers.").is_empty());
    let open = block_faults("<!-- when git -->\nB.");
    assert_eq!(open.len(), 1);
    assert!(open[0].contains("line 1"), "{open:?}");
    let nested = block_faults("<!-- when git -->\n<!-- when tool:x -->\n<!-- end -->");
    assert_eq!(nested.len(), 1, "{nested:?}");
    assert!(nested[0].contains("line 2"), "{nested:?}");
    let stray = block_faults("A.\r\n<!-- end -->\r\n");
    assert_eq!(stray.len(), 1);
    assert!(stray[0].contains("no block open"), "{stray:?}");
}

#[test]
fn a_text_ends_in_a_block_while_its_last_when_is_not_closed() {
    assert!(ends_in_block("A.\n<!-- when git -->\nB.\n"));
    assert!(!ends_in_block("A.\n<!-- when git -->\nB.\n<!-- end -->\n"));
    assert!(!ends_in_block("A.\n"));
}
