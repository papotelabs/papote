//! Batch-file launchers (`pnpm.cmd`, `npm.cmd`, `yarn.cmd`) with plain arguments only (wiki:
//! Runner plugin, Where the processes live; Decisions, 5).
//!
//! Windows runs a `.bat` or `.cmd` file through `cmd.exe`, so its command line is read by a
//! shell: `&`, `|`, `<`, `>`, `^`, `%` and `"` mean something there. The standard library, which
//! starts a spec without extra pipes, quotes each argument for `cmd.exe` (CVE-2024-24576) as
//! `cmd.exe /e:ON /v:OFF /d /c ""C:\…\pnpm.cmd" args…"`. That guards the outer line only: the
//! launcher then hands `%*` on inside its own code (`pnpm.cmd` does it inside an `IF ( … )`
//! block, `npm.cmd` after `SETLOCAL`), and a launcher may `CALL` or turn delayed expansion on,
//! each a second reading the quoting was not written for. A spec that asks for
//! [`crate::Spec::require_plain_batch_args`] is therefore refused unless every argument is made
//! of characters no reading of `cmd.exe` gives a meaning to.

use crate::{ProcessError, Spec};
use std::ffi::OsString;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

/// The punctuation a launcher's argument may hold beside ASCII letters and digits: none of it
/// is an operator (`& | < > ( )`), an escape (`^`), an expansion (`% !`) or a quote (`"`) for
/// `cmd.exe`. Space, `=` and `,` split a batch file's `%1`…`%9`, which is why the standard
/// library quotes an argument holding them; `%*`, which every launcher uses, keeps them whole.
const PLAIN_PUNCTUATION: &str = r" _.:/\=@,+-";

/// Set to `1` for a batch file: `cmd.exe` then looks for the programs the file names on `PATH`
/// only, not first in the current folder, which may be a workspace an agent writes in.
pub(crate) const NO_CWD_IN_EXE_PATH: &str = "NoDefaultCurrentDirectoryInExePath";

/// `spec` with [`NO_CWD_IN_EXE_PATH`] set when its program is a batch file; `None` when it is
/// not one, and nothing changes.
pub(crate) fn with_batch_env(spec: &Spec) -> Option<Spec> {
    let wide: Vec<u16> = spec.program.as_os_str().encode_wide().collect();
    super::block::is_batch_file(&wide).then(|| spec.clone().env(NO_CWD_IN_EXE_PATH, "1"))
}

/// Whether `c` may appear in an argument handed to a batch launcher.
fn is_plain(c: char) -> bool {
    c.is_ascii_alphanumeric() || PLAIN_PUNCTUATION.contains(c)
}

/// Refuses `args` for the batch file `program` unless every character of every argument is
/// plain; a program that is not a batch file is not checked. The error names the first
/// argument at fault and its first character that is not plain (an argument that is not valid
/// Unicode is refused by its replacement character).
pub(crate) fn check(program: &Path, args: &[OsString]) -> Result<(), ProcessError> {
    let wide: Vec<u16> = program.as_os_str().encode_wide().collect();
    if !super::block::is_batch_file(&wide) {
        return Ok(());
    }
    for arg in args {
        let text = arg.to_string_lossy();
        if let Some(character) = text.chars().find(|&c| !is_plain(c)) {
            return Err(ProcessError::BatchArgument {
                program: program
                    .file_name()
                    .unwrap_or(program.as_os_str())
                    .to_string_lossy()
                    .into_owned(),
                arg: text.into_owned(),
                character,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_file_is_told_not_to_look_in_the_current_folder() {
        let spec = Spec::new(r"C:\npm\pnpm.cmd").env_clear();
        let with = with_batch_env(&spec).expect("a batch file");
        assert_eq!(with.env_var(NO_CWD_IN_EXE_PATH), Some("1".as_ref()));
        assert!(with_batch_env(&Spec::new(r"C:\bin\node.exe")).is_none());
        assert!(with_batch_env(&Spec::new("run.BAT")).is_some());
    }

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn plain_arguments_pass_a_launcher() {
        let ok = args(&[
            "run",
            "--filter=web",
            "dev",
            r"C:\work\a b\x.ts",
            "pkg@1.2.3",
            "a,b+c-d_e.f:g/h",
            "",
            "Zz09",
        ]);
        assert!(check(Path::new(r"C:\npm\pnpm.cmd"), &ok).is_ok());
    }

    #[test]
    fn each_character_cmd_reads_is_refused_and_named() {
        for bad in [
            "&", "|", "^", "%", "\"", "<", ">", "\n", "\r", "!", "(", ")", ";", "\t", "é", "~",
            "*", "'", "`", "$",
        ] {
            let arg = format!("a{bad}b");
            let error =
                check(Path::new(r"C:\npm\pnpm.CMD"), &args(&["ok", &arg])).expect_err("refused");
            let expected = bad.chars().next().unwrap_or_default();
            assert!(
                matches!(&error, ProcessError::BatchArgument { program, arg: a, character }
                    if program == "pnpm.CMD" && *a == arg && *character == expected),
                "{bad:?}: {error:?}"
            );
            let text = error.to_string();
            assert!(text.contains("pnpm.CMD is a batch file"), "{text}");
            assert!(text.contains(&format!("{expected:?}")), "{text}");
            assert!(!text.contains('\n'), "one line: {text}");
        }
    }

    #[test]
    fn a_program_that_is_not_a_batch_file_is_not_checked() {
        let shell_text = args(&["a&b", "%PATH%", "x|y"]);
        for program in [r"C:\node\node.exe", "pnpm", r"C:\tools.cmd\run.exe"] {
            assert!(check(Path::new(program), &shell_text).is_ok(), "{program}");
        }
        for program in [r"C:\x\run.bat", r"C:\x\run.cmd.", "y.Cmd"] {
            assert!(check(Path::new(program), &shell_text).is_err(), "{program}");
        }
    }

    #[test]
    fn an_argument_that_is_not_unicode_is_refused() {
        use std::os::windows::ffi::OsStringExt;
        let lone_surrogate = OsString::from_wide(&[u16::from(b'a'), 0xD800]);
        let error = check(Path::new("x.cmd"), &[lone_surrogate]).expect_err("refused");
        assert!(matches!(
            error,
            ProcessError::BatchArgument {
                character: '\u{FFFD}',
                ..
            }
        ));
    }
}
