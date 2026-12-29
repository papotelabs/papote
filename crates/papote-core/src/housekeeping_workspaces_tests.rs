//! The `workspaces` guide: its reserved id, and the ten use cases it is built from at compile
//! time (`workspace_recipes.md`, then the pages of `docs/use-cases/`).

use super::*;

/// The cases `workspace_recipes.md` holds, each under a `##` heading, in its order.
const SHORT: [&str; 7] = [
    "Groceries and meal planning",
    "Inbox triage",
    "Job search",
    "Content and social posting",
    "Small business: quotes and invoices",
    "Research and reading watch",
    "Home and family organisation",
];

/// The cases that are pages of `docs/use-cases/`, each under its own `#` heading, in order.
const PAGES: [&str; 3] = ["A software project", "Personal budget", "Trip planning"];

/// The lines of `text` that are a heading of `level` (`"#"`, `"##"`), without their marks.
fn headings<'a>(text: &'a str, level: &str) -> Vec<&'a str> {
    text.lines()
        .filter_map(|line| line.strip_prefix(level)?.strip_prefix(' '))
        .collect()
}

/// The guide as its two shapes: the introduction with the short cases, then the pages.
fn shapes() -> (&'static str, &'static str) {
    let pages = WORKSPACE_RECIPES.find("\n# ").map_or(0, |at| at + 1);
    WORKSPACE_RECIPES.split_at(pages)
}

/// `workspaces` is Papote's catalogue of use cases, and no plugin can take that id.
#[test]
fn workspaces_names_the_use_case_catalogue() {
    assert!(crate::plugin::names::RESERVED_IDS.contains(&WORKSPACES_GUIDE_ID));
    assert!(crate::plugin::names::PluginId::parse("workspaces").is_err());
    assert_eq!(builtin_guide("workspaces"), Some(WORKSPACE_RECIPES));
}

/// Ten cases, each once: a case kept in `workspace_recipes.md` beside its page, or a page
/// embedded twice, would give an agent two texts for one case.
#[test]
fn the_guide_holds_each_of_the_ten_cases_once() {
    let (short, pages) = shapes();
    assert_eq!(headings(short, "#"), ["Workspace use cases"]);
    assert_eq!(headings(short, "##"), SHORT);
    assert_eq!(headings(pages, "#"), PAGES);
    let parts = headings(pages, "##");
    for case in SHORT.iter().chain(&PAGES) {
        assert!(!parts.contains(case), "{case} is a case, not a page's part");
    }
}

/// Each page is whole, from its title to its last part, and a blank line parts it from what
/// comes before; the introduction says how an agent reads a page written for the person.
#[test]
fn the_pages_are_embedded_whole_and_the_introduction_says_how_to_read_them() {
    let (short, pages) = shapes();
    let parts = headings(pages, "##");
    for part in ["What to ask", "What the Assistant will ask", "Start small"] {
        let named = parts.iter().filter(|p| **p == part).count();
        assert_eq!(named, PAGES.len(), "{part}");
    }
    for case in PAGES {
        let title = format!("\n\n# {case}\n");
        assert!(WORKSPACE_RECIPES.contains(&title), "{case}");
    }
    let intro = short.split("\n## ").next().unwrap_or_default();
    for said in ["\"The Assistant\" is the agent", "\"You\" is the person"] {
        assert!(intro.contains(said), "{said}");
    }
}
