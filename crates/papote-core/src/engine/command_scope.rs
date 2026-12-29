//! What a confirmed gate card of `papote.run_trimmed` covers, and when a command line is too
//! long for its card.
//!
//! On a rule that asks once a turn, a confirmed card covers the later runs of the turn that do
//! the same thing ([`OnceScope`]): the same subcommand of the same program (`git status`, with
//! any other arguments after it), never another one (`git push`). Where the subcommand cannot be
//! told (options come first: `git -C x push`, `cargo +nightly`), or the program runs whatever
//! its arguments say (a shell, an interpreter, a launcher, or a script runner's `run`, `exec`,
//! `x`, `dlx`), the card covers only that exact command line. The card says which.
//!
//! The card shows the command line whole: one too long to show is refused, but only where a
//! card would be shown. A level that lets the program through runs it whatever its length.

use super::command_words::shell_words;
use super::drive::Run;
use super::gate::gate_answer;
use crate::card::{Card, CardBody};
use crate::card_text::{ARGUMENTS_MAX, code_span, visible};
use crate::command::input::RUN_TRIMMED;
use crate::ids::ToolCallId;
use crate::message::Role;
use crate::permission_items::{State, Verdict, strip_pathext};
use crate::plugin::large::classify_program;

/// Programs of the large list whose first argument is a subcommand of fixed meaning (`git
/// status`, `cargo build`, `docker ps`): their once-a-turn card covers that subcommand. Every
/// other program of the large list (a shell, an interpreter, a launcher) runs what its
/// arguments say, and its card covers only the exact command line.
const SUBCOMMAND_TOOLS: [&str; 21] = [
    "git", "cargo", "npm", "pnpm", "yarn", "make", "gmake", "nmake", "dotnet", "gradle", "mvn",
    "pip", "msbuild", "go", "gh", "rustup", "docker", "podman", "nerdctl", "kubectl", "helm",
];

/// Subcommands that run a script, a package's binary or a command line their own arguments
/// name (`npm run <any>`, `pnpm dlx <any>`, `docker exec <any>`): covered exactly.
const RUNS_ITS_ARGUMENTS: [&str; 7] = ["run", "run-script", "exec", "x", "dlx", "eval", "shell"];

/// What a confirmed once-a-turn card of a command covers for the rest of its turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum OnceScope {
    /// Every later run of this program with this first argument, whatever follows it.
    Subcommand {
        /// `argv[0]`.
        program: String,
        /// `argv[1]`.
        sub: String,
    },
    /// A later run of exactly this command line.
    Exact(Vec<String>),
}

impl OnceScope {
    /// The scope a card of `argv` gives.
    pub(super) fn of(argv: &[String]) -> Self {
        let exact = || OnceScope::Exact(argv.to_vec());
        let (Some(program), Some(sub)) = (argv.first(), argv.get(1)) else {
            return exact();
        };
        if runs_its_arguments(program)
            || sub.is_empty()
            || sub.starts_with(['-', '+', '/', '@'])
            || RUNS_ITS_ARGUMENTS.contains(&sub.to_ascii_lowercase().as_str())
        {
            return exact();
        }
        OnceScope::Subcommand {
            program: program.clone(),
            sub: sub.clone(),
        }
    }

    /// Whether this scope covers a later run of `argv`.
    pub(super) fn covers(&self, argv: &[String]) -> bool {
        match self {
            OnceScope::Subcommand { program, sub } => {
                argv.first() == Some(program) && argv.get(1) == Some(sub)
            }
            OnceScope::Exact(line) => line.as_slice() == argv,
        }
    }

    /// What the card says it covers, after "**Allow once** runs this call.".
    pub(super) fn card_text(&self) -> String {
        match self {
            OnceScope::Subcommand { program, sub } => format!(
                " It also covers every later run of {} (with any arguments after it) for the \
                 rest of this turn, with no new card; another subcommand asks again.",
                code_span(&format!("{program} {sub}"))
            ),
            OnceScope::Exact(_) => " It also covers a later run of this exact command line for \
                 the rest of this turn, with no new card; any other command asks again."
                .to_owned(),
        }
    }
}

/// Whether `program` (a bare name) runs what its arguments say, so its first argument is no
/// subcommand: a shell, an interpreter or a launcher of the large list.
fn runs_its_arguments(program: &str) -> bool {
    let lower = program.to_ascii_lowercase();
    let stem = strip_pathext(&lower);
    let bare = stem.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    classify_program(program).is_some()
        && !SUBCOMMAND_TOOLS.contains(&stem)
        && !SUBCOMMAND_TOOLS.contains(&bare)
}

/// Whether the level's `verdict` on the program of `argv` holds the call on the gate's card: an
/// Ask, unless it is "once a turn" and a confirmed card of this turn covers `argv`.
pub(super) fn gate_asks(run: &Run, cards: &[Card], argv: &[String], verdict: &Verdict) -> bool {
    verdict.state == State::Ask && !(verdict.once_a_turn && confirmed_in_turn(run, cards, argv))
}

/// The call's error when the gate's card would have to cut the command line `argv` to show it
/// (hidden characters count as the escapes the card shows): the person could not judge it.
pub(super) fn too_long_for_card(argv: &[String]) -> Option<String> {
    let shown = visible(&shell_words(argv));
    (shown.chars().count() > ARGUMENTS_MAX).then(|| {
        format!(
            "invalid params: the command line is over {ARGUMENTS_MAX} characters as the person \
             would read it on the card this level shows: write the long text to a file and pass \
             its path"
        )
    })
}

/// Whether a gate card of this turn was confirmed for a `papote.run_trimmed` call whose
/// [`OnceScope`] covers `argv`. Only that tool's cards count: a card confirmed for another tool
/// (a plugin's, whose input may hold an `argv` too) approved that call, not this program.
fn confirmed_in_turn(run: &Run, cards: &[Card], argv: &[String]) -> bool {
    let argv_of = |call: &ToolCallId| {
        run.history
            .iter()
            .filter(|m| m.turn_id == run.turn.id && m.role == Role::Assistant)
            .flat_map(|m| m.tool_calls())
            .find(|(id, _, _)| *id == call)
            .and_then(|(_, _, input)| {
                let words = input.get("argv")?.as_array()?;
                words
                    .iter()
                    .map(|s| s.as_str().map(str::to_owned))
                    .collect::<Option<Vec<String>>>()
            })
    };
    cards
        .iter()
        .filter(|k| k.turn_id == run.turn.id && is_run_trimmed_card(k))
        .filter(|k| gate_answer(k) == Some(Ok(())))
        .filter_map(|k| k.tool_call_id.as_ref())
        .filter_map(argv_of)
        .any(|confirmed| OnceScope::of(&confirmed).covers(argv))
}

/// Whether `card` is the gate's card of a `papote.run_trimmed` call.
fn is_run_trimmed_card(card: &Card) -> bool {
    matches!(&card.body, CardBody::Confirmation(d) if d.tool.as_deref() == Some(RUN_TRIMMED))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    fn covers(confirmed: &[&str], later: &[&str]) -> bool {
        OnceScope::of(&argv(confirmed)).covers(&argv(later))
    }

    #[test]
    fn a_subcommand_covers_itself_with_other_arguments_and_nothing_else() {
        assert!(covers(&["git", "status"], &["git", "status", "--short"]));
        assert!(covers(&["cargo", "test"], &["cargo", "test", "-p", "x"]));
        assert!(!covers(&["git", "status"], &["git", "push"]));
        assert!(!covers(&["git", "status"], &["gh", "status"]));
        assert!(covers(&["jq", ".a"], &["jq", ".a", "f.json"]));
    }

    #[test]
    fn options_first_cover_only_the_exact_line() {
        assert!(!covers(
            &["git", "-C", "x", "status"],
            &["git", "-C", "x", "push"]
        ));
        assert!(!covers(
            &["git", "-c", "alias.s=!sh", "s"],
            &["git", "-c", "alias.s=!rm", "s"]
        ));
        assert!(!covers(
            &["cargo", "+nightly", "build"],
            &["cargo", "+nightly", "run"]
        ));
        assert!(covers(
            &["git", "-C", "x", "status"],
            &["git", "-C", "x", "status"]
        ));
    }

    #[test]
    fn shells_interpreters_and_script_runners_cover_only_the_exact_line() {
        assert!(!covers(&["bash", "-c", "ls"], &["bash", "-c", "rm -rf ~"]));
        assert!(!covers(&["bash", "a.sh"], &["bash", "a.sh", "--evil"]));
        assert!(!covers(&["python3", "x.py"], &["python3", "x.py", "y"]));
        assert!(!covers(&["npm", "run", "build"], &["npm", "run", "deploy"]));
        assert!(!covers(
            &["npm", "run", "build"],
            &["npm", "run", "build", "--x"]
        ));
        assert!(!covers(&["pnpm", "dlx", "a"], &["pnpm", "dlx", "b"]));
        assert!(!covers(&["pnpm", "exec", "a"], &["pnpm", "exec", "b"]));
        assert!(!covers(&["Cargo.exe", "x", "a"], &["Cargo.exe", "x", "b"]));
        assert!(!covers(&["env", "a"], &["env", "a", "b"]));
        assert!(covers(&["bash", "-c", "ls"], &["bash", "-c", "ls"]));
        assert!(!covers(&["git"], &["git", "push"]));
    }

    #[test]
    fn the_card_says_the_scope_it_gives() {
        let sub = OnceScope::of(&argv(&["git", "status"])).card_text();
        assert!(
            sub.contains("` git status `") && sub.contains("another subcommand"),
            "{sub}"
        );
        let exact = OnceScope::of(&argv(&["bash", "-c", "ls"])).card_text();
        assert!(exact.contains("this exact command line"), "{exact}");
    }

    #[test]
    fn a_line_is_too_long_only_past_what_the_card_shows() {
        assert!(too_long_for_card(&argv(&["echo", &"a".repeat(ARGUMENTS_MAX - 5)])).is_none());
        let long = too_long_for_card(&argv(&["echo", &"a".repeat(ARGUMENTS_MAX)]));
        assert!(long.is_some_and(|e| e.contains("characters")));
        // Counted as shown: hidden characters are escapes of six characters or more.
        let hidden = "\u{200B}".repeat(ARGUMENTS_MAX / 8);
        assert!(too_long_for_card(&argv(&["echo", &hidden])).is_some());
    }
}
