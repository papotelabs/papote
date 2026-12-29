//! The bytes `CreateProcessW` is handed when this crate starts a child itself: the command
//! line, the environment block and the C runtime's inherited descriptor table. Pure, so each
//! is tested without starting anything.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::OsStrExt;

/// The C runtime's flag for an open descriptor.
pub(crate) const FOPEN: u8 = 0x01;
/// The C runtime's flag for a pipe.
pub(crate) const FPIPE: u8 = 0x08;

/// The command line `program args…`, quoted as the MSVC runtime's `CommandLineToArgvW` rules
/// read it back (the rules Rust's standard library writes): the program always quoted, an
/// argument quoted when empty or holding a space or tab, a quote escaped with a backslash and
/// the backslashes before a quote doubled. NUL-terminated. A program name holding a quote, or
/// any NUL, is refused: it cannot be written so the child reads it back.
///
/// A batch file (`.bat`, `.cmd`) is refused too: `CreateProcessW` runs it through `cmd.exe`,
/// which reads `&`, `|`, `<` and `>` in these arguments as commands, whatever this quoting says
/// (CVE-2024-24576, "BatBadBut", which the standard library guards against and this path,
/// which builds the line itself, must too).
pub(crate) fn command_line(
    program: &OsStr,
    args: &[OsString],
    forced: &[usize],
) -> io::Result<Vec<u16>> {
    let mut line = Vec::new();
    let program: Vec<u16> = program.encode_wide().collect();
    if program.contains(&u16::from(b'"')) {
        return Err(invalid("a program name cannot hold a quote"));
    }
    if is_batch_file(&program) {
        return Err(invalid(
            "a batch file (.bat or .cmd) cannot be started here: cmd.exe would run what its \
             arguments hold after & or |",
        ));
    }
    line.push(u16::from(b'"'));
    line.extend_from_slice(&program);
    line.push(u16::from(b'"'));
    for (index, arg) in args.iter().enumerate() {
        line.push(u16::from(b' '));
        append_arg(&mut line, arg, forced.contains(&index));
    }
    if line.contains(&0) {
        return Err(invalid("a command line cannot hold a NUL"));
    }
    line.push(0);
    Ok(line)
}

/// Whether `CreateProcessW` would run `program` as a batch file. With no application name it
/// appends `.exe` to a name with no extension, so only a name that ends in `.bat` or `.cmd`
/// (in any case) is one; Windows drops trailing dots and spaces from a file name, so
/// `run.cmd.` and `run.cmd ` are `run.cmd` too.
pub(crate) fn is_batch_file(program: &[u16]) -> bool {
    let end = program
        .iter()
        .rposition(|&c| c != u16::from(b'.') && c != u16::from(b' '))
        .map_or(0, |i| i + 1);
    let name = upper(&program[..end]);
    [".BAT", ".CMD"]
        .iter()
        .any(|ext| name.ends_with(&ext.encode_utf16().collect::<Vec<u16>>()))
}

/// `arg` written as one quoted command-line argument, for `raw_arg` (the standard library
/// quotes a comma-only argument not at all).
pub(crate) fn quoted_arg(arg: &OsStr) -> OsString {
    use std::os::windows::ffi::OsStringExt;
    let mut line = Vec::new();
    append_arg(&mut line, arg, true);
    OsString::from_wide(&line)
}

fn append_arg(line: &mut Vec<u16>, arg: &OsStr, force: bool) {
    let arg: Vec<u16> = arg.encode_wide().collect();
    let quote = force
        || arg.is_empty()
        || arg
            .iter()
            .any(|&c| c == u16::from(b' ') || c == u16::from(b'\t'));
    if quote {
        line.push(u16::from(b'"'));
    }
    let mut backslashes = 0usize;
    for &c in &arg {
        if c == u16::from(b'\\') {
            backslashes += 1;
        } else {
            if c == u16::from(b'"') {
                // The backslashes before a quote are doubled, and the quote escaped.
                line.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes + 1));
            }
            backslashes = 0;
        }
        line.push(c);
    }
    if quote {
        // Backslashes before the closing quote are doubled, or it would be escaped.
        line.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes));
        line.push(u16::from(b'"'));
    }
}

/// The environment block for a child: `base` (this process's variables, or none) with
/// `changes` applied in order, names compared without case as Windows does; sorted by name
/// without case, as `CreateProcessW` asks; `NAME=value` entries each NUL-terminated, then a
/// final NUL.
pub(crate) fn environment_block(
    base: impl IntoIterator<Item = (OsString, OsString)>,
    changes: &[(OsString, Option<OsString>)],
) -> io::Result<Vec<u16>> {
    let mut vars: Vec<(Vec<u16>, Vec<u16>)> = base
        .into_iter()
        .map(|(k, v)| (k.encode_wide().collect(), v.encode_wide().collect()))
        .collect();
    for (key, value) in changes {
        let key: Vec<u16> = key.encode_wide().collect();
        vars.retain(|(k, _)| upper(k) != upper(&key));
        if let Some(value) = value {
            vars.push((key, value.encode_wide().collect()));
        }
    }
    vars.sort_by_key(|(k, _)| upper(k));
    let mut block = Vec::new();
    for (key, value) in vars {
        if key.is_empty()
            || key[1..].contains(&u16::from(b'='))
            || key.contains(&0)
            || value.contains(&0)
        {
            return Err(invalid(
                "an environment variable's name or value cannot be written",
            ));
        }
        block.extend_from_slice(&key);
        block.push(u16::from(b'='));
        block.extend_from_slice(&value);
        block.push(0);
    }
    if block.is_empty() {
        // An empty block is still two NULs.
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

/// A name in upper case, for comparing and sorting without case (ASCII letters; the rest kept).
fn upper(name: &[u16]) -> Vec<u16> {
    name.iter()
        .map(|&c| {
            if (u16::from(b'a')..=u16::from(b'z')).contains(&c) {
                c - 32
            } else {
                c
            }
        })
        .collect()
}

/// The C runtime's inherited descriptor table for `STARTUPINFO.lpReserved2`: a 32-bit count,
/// then one flag byte per descriptor, then one handle per descriptor, unaligned (the layout of
/// the MSVC runtime, which libuv writes as `child_stdio_buffer`). `entries[fd]` is the flags
/// and handle value of descriptor `fd`; an unused one is `(0, -1)` (`INVALID_HANDLE_VALUE`).
pub(crate) fn crt_table(entries: &[(u8, isize)]) -> Vec<u8> {
    let count = entries.len() as u32;
    let mut table = Vec::with_capacity(4 + entries.len() * (1 + size_of::<isize>()));
    table.extend_from_slice(&count.to_le_bytes());
    table.extend(entries.iter().map(|(flags, _)| *flags));
    for (_, handle) in entries {
        table.extend_from_slice(&handle.to_le_bytes());
    }
    table
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(wide: &[u16]) -> String {
        String::from_utf16_lossy(wide)
    }

    #[test]
    fn arguments_are_quoted_as_the_runtime_reads_them_back() {
        let args: Vec<OsString> = [
            "plain",
            "",
            "two words",
            r#"say "hi""#,
            r"C:\a b\",
            r"back\\slash",
            r#"q\"x"#,
        ]
        .iter()
        .map(OsString::from)
        .collect();
        let line = command_line(OsStr::new(r"C:\Program Files\b.exe"), &args, &[]).expect("line");
        assert_eq!(
            text(&line),
            "\"C:\\Program Files\\b.exe\" plain \"\" \"two words\" \"say \\\"hi\\\"\" \
             \"C:\\a b\\\\\" back\\\\slash q\\\\\\\"x\0"
        );
        assert!(command_line(OsStr::new("a\"b"), &[], &[]).is_err());
        assert!(command_line(OsStr::new("a"), &[OsString::from("x\0")], &[]).is_err());
    }

    #[test]
    fn a_forced_argument_is_quoted_with_or_without_a_space() {
        let args: Vec<OsString> = ["/select,", r"C:\a,b\c", r"C:\a, b\", "x,y"]
            .iter()
            .map(OsString::from)
            .collect();
        let line = command_line(OsStr::new("e.exe"), &args, &[1, 2]).expect("line");
        assert_eq!(
            text(&line),
            "\"e.exe\" /select, \"C:\\a,b\\c\" \"C:\\a, b\\\\\" x,y\0"
        );
        // Not forced: the global rule, a comma alone is not quoted.
        let plain = command_line(OsStr::new("e.exe"), &args[..2], &[]).expect("line");
        assert_eq!(text(&plain), "\"e.exe\" /select, C:\\a,b\\c\0");
        assert_eq!(
            quoted_arg(OsStr::new(r"C:\a,b")),
            OsString::from("\"C:\\a,b\"")
        );
        assert_eq!(quoted_arg(OsStr::new("")), OsString::from("\"\""));
    }

    #[test]
    fn a_batch_file_is_refused_however_its_extension_is_written() {
        let args = [OsString::from("x & calc")];
        for program in [
            r"C:\tools\run.bat",
            r"C:\tools\run.CMD",
            "run.Bat",
            r"C:\tools\run.cmd.",
            r"C:\tools\run.cmd . .",
            r"\\?\C:\tools\run.bat",
        ] {
            let refused = command_line(OsStr::new(program), &args, &[]);
            assert!(
                refused.is_err_and(|e| e.to_string().contains("batch file")),
                "{program}"
            );
        }
        for program in [
            r"C:\tools\run.exe",
            r"C:\tools\run",
            r"C:\tools.cmd\run.exe",
            r"C:\tools\run.cmdx",
            "batch",
        ] {
            assert!(
                command_line(OsStr::new(program), &args, &[]).is_ok(),
                "{program}"
            );
        }
    }

    #[test]
    fn the_environment_applies_changes_without_case_and_sorts() {
        let base = [
            (OsString::from("Path"), OsString::from("C:\\x")),
            (OsString::from("b"), OsString::from("1")),
            (OsString::from("SECRET"), OsString::from("s")),
        ];
        let changes = [
            (OsString::from("PATH"), Some(OsString::from("C:\\y"))),
            (OsString::from("secret"), None),
            (OsString::from("A"), Some(OsString::from("2"))),
        ];
        let block = environment_block(base, &changes).expect("block");
        assert_eq!(text(&block), "A=2\0b=1\0PATH=C:\\y\0\0");
        let empty = environment_block(Vec::new(), &[]).expect("empty");
        assert_eq!(empty, vec![0, 0]);
        let bad = [(OsString::from("a=b"), Some(OsString::from("1")))];
        assert!(environment_block(Vec::new(), &bad).is_err());
    }

    #[test]
    fn the_descriptor_table_is_count_flags_then_handles() {
        let table = crt_table(&[(0, -1), (0, -1), (FOPEN | FPIPE, 0x2C)]);
        let width = size_of::<isize>();
        assert_eq!(table.len(), 4 + 3 + 3 * width);
        assert_eq!(&table[..4], &3u32.to_le_bytes());
        assert_eq!(&table[4..7], &[0x00, 0x00, 0x09]);
        assert_eq!(&table[7..7 + width], &(-1isize).to_le_bytes());
        assert_eq!(&table[7 + width..7 + 2 * width], &(-1isize).to_le_bytes());
        assert_eq!(&table[7 + 2 * width..], &0x2Cisize.to_le_bytes());
    }
}
