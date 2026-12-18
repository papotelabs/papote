use super::*;
use crate::testing::temp_dir;

fn chunk(c: u64, text: &str) -> Value {
    json!({ "c": c, "stream": "stdout", "ts": 1, "text": text })
}

#[test]
fn records_are_appended_and_read_back_in_pages_without_the_cores_cursor() {
    let logs = Logs::new(temp_dir("stored"));
    assert!(logs.page("x_1", None).unwrap().is_none());
    let (at, next) = logs.append("x_1", &[chunk(2, "a\n"), chunk(4, "b\n")]).unwrap();
    assert_eq!(at, 0);
    let (at2, _) = logs.append("x_1", &[chunk(6, "c\n")]).unwrap();
    assert_eq!(at2, next);
    let page = logs.page("x_1", None).unwrap().unwrap();
    assert_eq!(
        page.records,
        [
            json!({ "stream": "stdout", "ts": 1, "text": "a\n" }),
            json!({ "stream": "stdout", "ts": 1, "text": "b\n" }),
            json!({ "stream": "stdout", "ts": 1, "text": "c\n" })
        ]
    );
    assert_eq!((page.next, page.size, page.skipped), (logs.size("x_1"), logs.size("x_1"), 0));
    let from_second = logs.page("x_1", Some(at2)).unwrap().unwrap();
    assert_eq!(from_second.records.len(), 1);
    assert!(logs.page("x_1", Some(3)).is_err(), "a place inside a record is refused");
}

#[test]
fn a_page_holds_whole_records_and_the_next_one_goes_on() {
    let logs = Logs::new(temp_dir("stored"));
    let line = "x".repeat(1000);
    let records: Vec<Value> = (0..400).map(|i| chunk(i, &line)).collect();
    logs.append("x_1", &records).unwrap();
    let first = logs.page("x_1", Some(0)).unwrap().unwrap();
    assert!(first.next < first.size && first.next <= PAGE_BYTES);
    let (mut count, mut next) = (first.records.len(), first.next);
    while next < first.size {
        let page = logs.page("x_1", Some(next)).unwrap().unwrap();
        assert_eq!(page.from, next);
        count += page.records.len();
        next = page.next;
    }
    assert_eq!(count, 400);
}

#[test]
fn a_long_log_is_shown_from_its_last_bytes() {
    let logs = Logs::new(temp_dir("stored"));
    let line = "y".repeat(10_000);
    let records: Vec<Value> = (0..500).map(|i| chunk(i, &line)).collect();
    logs.append("x_1", &records).unwrap();
    let page = logs.page("x_1", None).unwrap().unwrap();
    assert!(page.skipped > 0 && page.from == page.skipped);
    assert!(logs.size("x_1") - page.from <= SHOWN_BYTES);
}

#[test]
fn resume_gives_the_last_cursor_and_cuts_a_line_cut_short() {
    let dir = temp_dir("stored");
    let logs = Logs::new(&dir);
    assert_eq!(logs.resume("x_1").unwrap(), Resume::default());
    logs.append("x_1", &[chunk(7, "a\n")]).unwrap();
    let whole = logs.size("x_1");
    let mut f = OpenOptions::new().append(true).open(dir.join("logs/x_1.log")).unwrap();
    f.write_all(b"{\"c\":9,").unwrap();
    assert_eq!(logs.resume("x_1").unwrap(), Resume { cursor: 7, size: whole, ended: false });
    assert_eq!(logs.size("x_1"), whole);
    logs.append("x_1", &[end_record(9, &json!({ "state": "stopped" }))]).unwrap();
    assert!(logs.resume("x_1").unwrap().ended);
}

#[test]
fn an_end_record_says_who_stopped_the_run_when_papote_did() {
    let run = json!({ "state": "stopped", "endedAt": 5, "exitCode": null, "stoppedBy": "worktree-end", "pid": 7 });
    assert_eq!(end_record(3, &run), json!({ "c": 3, "end": { "state": "stopped", "endedAt": 5, "stoppedBy": "worktree-end" } }));
}

#[test]
fn only_run_ids_name_files() {
    assert!(is_run_id("x_01JD3X9A2K0000000000000000"));
    for bad in ["", "x_", "../x_1", "x_1/..", "y_1", "x_1.log", "x_a-b"] {
        assert!(!is_run_id(bad), "{bad}");
    }
}
