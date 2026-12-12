use super::*;

fn log_of(chunks: &[&[u8]]) -> LineLog {
    let mut log = LineLog::new(100);
    for chunk in chunks {
        log.push(chunk);
    }
    log
}

#[test]
fn colours_titles_and_modes_are_removed() {
    let log = log_of(&[b"\x1b]0;title\x07\x1b[?25l\x1b[1;31mred\x1b[0m plain   \r\n"]);
    let read = log.since(0);
    assert_eq!(read.text, "red plain\n");
    assert_eq!((read.from, read.cursor, read.dropped_chars), (0, 10, 0));
}

#[test]
fn a_sequence_or_a_character_cut_between_chunks_is_kept_whole() {
    let log = log_of(&[b"a\x1b[3", b"2mb\xc3", b"\xa9c\r", b"\n"]);
    assert_eq!(log.since(0).text, "abéc\n");
}

#[test]
fn a_carriage_return_overwrites_so_a_progress_bar_is_one_line() {
    let log = log_of(&[b"10%\r20%\r100% done\r\n"]);
    assert_eq!(log.since(0).text, "100% done\n");
}

#[test]
fn the_consoles_moves_and_erasures_along_a_line_are_followed() {
    // Cursor forward for spaces, erase to the end, erase characters, column, backspace, tab.
    let log = log_of(&[
        b"a\x1b[3Cb\r\n",
        b"hello world\r\x1b[6C\x1b[K!\r\n",
        b"abcdef\r\x1b[2C\x1b[2X\r\n",
        b"xyz\x1b[2Gq\x08\x08Z\r\n",
        b"a\tb\r\n",
    ]);
    assert_eq!(
        log.since(0).text,
        "a   b\nhello !\nab  ef\nZqz\na       b\n"
    );
}

#[test]
fn an_absolute_jump_ends_the_line() {
    let log = log_of(&[b"\x1b[Hfirst\x1b[5;3Hsecond\r\n"]);
    assert_eq!(log.since(0).text, "first\n  second\n");
}

#[test]
fn a_full_screen_program_is_left_out() {
    let log = log_of(&[
        b"$ vim\r\n\x1b[?1049h\x1b[Hscreen of vim\r\n~\r\n",
        b"\x1b[?1049l$ ",
    ]);
    assert_eq!(log.since(0).text, "$ vim\n$");
}

#[test]
fn a_cursor_reads_what_came_after_it_and_the_prompt_again() {
    let mut log = log_of(&[b"one\r\ntwo\r\nPS> "]);
    let first = log.since(0);
    assert_eq!(first.text, "one\ntwo\nPS>");
    assert_eq!(first.cursor, 8);
    log.push(b"dir\r\nthree\r\n");
    let next = log.since(first.cursor);
    assert_eq!(next.text, "PS> dir\nthree\n");
    assert_eq!((next.from, next.cursor), (8, 22));
    assert_eq!(log.since(next.cursor).text, "");
    assert_eq!(
        log.since(5).text,
        "wo\nPS> dir\nthree\n",
        "from inside a line"
    );
    assert_eq!(log.since(999).from, 22, "past the end reads from the end");
}

#[test]
fn the_tail_counts_the_line_being_written() {
    let log = log_of(&[b"a\r\nb\r\nc\r\n$ "]);
    assert_eq!(log.tail(2).text, "c\n$");
    assert_eq!(log.tail(1).text, "$");
    assert_eq!(log.tail(10).text, "a\nb\nc\n$");
    let finished = log_of(&[b"a\r\nb\r\n"]);
    assert_eq!(finished.tail(1).text, "b\n");
    assert_eq!(finished.tail(1).from, 2);
}

#[test]
fn the_oldest_lines_go_first_and_a_read_says_how_much_was_lost() {
    let mut log = LineLog::new(2);
    log.push(b"aa\nbb\ncc\n");
    let read = log.since(0);
    assert_eq!(read.text, "bb\ncc\n");
    assert_eq!((read.from, read.dropped_chars), (3, 3));
}

#[test]
fn a_line_without_end_is_cut_at_the_longest_kept() {
    let log = log_of(&[&vec![b'x'; MAX_LINE_CHARS + 10]]);
    let read = log.since(0);
    assert_eq!(read.cursor, MAX_LINE_CHARS as u64 + 1);
    assert_eq!(read.text.len(), MAX_LINE_CHARS + 1 + 10);
}
