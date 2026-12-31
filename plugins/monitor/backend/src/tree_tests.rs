use super::*;

fn row(pid: u32, parent: u32, start: u64) -> Row {
    Row {
        pid,
        parent: (parent != 0).then_some(parent),
        start,
    }
}

fn pids(members: &[Member]) -> Vec<u32> {
    members.iter().map(|m| m.pid).collect()
}

#[test]
fn the_tree_holds_the_root_and_its_descendants_only() {
    let rows = [
        row(1, 0, 10),   // the system
        row(100, 1, 20), // papote-server
        row(200, 100, 30),
        row(201, 100, 31),
        row(300, 200, 40),
        row(900, 1, 25), // elsewhere on the machine
        row(901, 900, 26),
    ];
    let tree = descendants(100, &rows);
    assert_eq!(pids(&tree), [100, 200, 201, 300]);
    assert_eq!(tree[0].parent, None);
    assert_eq!(
        tree[3],
        Member {
            pid: 300,
            parent: Some(200),
            depth: 2
        }
    );
}

#[test]
fn a_stale_parent_pid_reused_by_a_younger_process_is_not_followed() {
    // 500's real parent died; PID 200 was then reused by a child of the server, started after 500.
    let rows = [row(100, 0, 10), row(200, 100, 50), row(500, 200, 40)];
    assert_eq!(pids(&descendants(100, &rows)), [100, 200]);
}

#[test]
fn unknown_start_times_are_trusted_and_same_second_starts_allowed() {
    let rows = [row(100, 0, 10), row(200, 100, 0), row(300, 200, 10)];
    assert_eq!(pids(&descendants(100, &rows)), [100, 200, 300]);
}

#[test]
fn cycles_and_self_parents_end() {
    let rows = [
        row(100, 100, 10),
        row(200, 300, 20),
        row(300, 200, 20),
        row(400, 100, 20),
    ];
    assert_eq!(pids(&descendants(100, &rows)), [100, 400]);
}

#[test]
fn a_missing_root_is_an_empty_tree() {
    assert!(descendants(7, &[row(1, 0, 1)]).is_empty());
}

#[test]
fn draw_order_is_depth_first_heaviest_first() {
    let rows = [
        row(100, 0, 1),
        row(200, 100, 2),
        row(201, 100, 2),
        row(300, 200, 3),
        row(301, 201, 3),
    ];
    let tree = descendants(100, &rows);
    let weight = |pid| match pid {
        200 => 10,
        201 => 50,
        _ => 1,
    };
    assert_eq!(pids(&draw_order(&tree, weight)), [100, 201, 301, 200, 300]);
}

#[test]
fn draw_order_keeps_orphans_as_roots() {
    let members = [
        Member {
            pid: 5,
            parent: Some(4),
            depth: 2,
        },
        Member {
            pid: 1,
            parent: None,
            depth: 0,
        },
    ];
    assert_eq!(pids(&draw_order(&members, |_| 0)), [1, 5]);
}

#[test]
fn a_filter_keeps_the_ancestors_as_context() {
    let rows = [
        row(100, 0, 1),
        row(200, 100, 2),
        row(300, 200, 3),
        row(301, 200, 3),
        row(400, 100, 2),
    ];
    let tree = descendants(100, &rows);
    let (kept, context) = with_ancestors(&tree, &HashSet::from([300, 301]));
    assert_eq!(kept, HashSet::from([100, 200, 300, 301]));
    assert_eq!(context, HashSet::from([100, 200]));
    // A chosen ancestor is not context.
    let (_, context) = with_ancestors(&tree, &HashSet::from([200, 300]));
    assert_eq!(context, HashSet::from([100]));
}

fn process(pid: u32, parent: u32, start: u64) -> Listed {
    Listed {
        row: row(pid, parent, start),
        thread: false,
    }
}

fn thread(tid: u32, process: u32, start: u64) -> Listed {
    Listed {
        row: row(tid, process, start),
        thread: true,
    }
}

#[test]
fn a_thread_listed_as_an_entry_is_not_a_process_of_the_tree() {
    // As sysinfo lists a Linux table: papote-server's tokio workers beside it, its parent.
    let listed = [
        process(1, 0, 10),
        process(100, 1, 20), // papote-server
        thread(101, 100, 20),
        thread(102, 100, 21),
        process(200, 100, 30),
        thread(201, 200, 30),
        process(900, 1, 25), // elsewhere on the machine
        thread(901, 900, 25),
    ];
    let rows = processes(&listed);
    let all: Vec<u32> = rows.iter().map(|r| r.pid).collect();
    assert_eq!(all, [1, 100, 200, 900]);
    assert_eq!(pids(&descendants(100, &rows)), [100, 200]);
}

#[test]
fn a_child_whose_parent_is_recorded_as_a_thread_stays_in_the_tree() {
    let listed = [
        process(100, 0, 20),
        thread(101, 100, 20),
        process(300, 101, 40), // started by the thread 101 of 100
        thread(301, 300, 40),
    ];
    let rows = processes(&listed);
    assert_eq!(rows[1], row(300, 100, 40));
    let tree = descendants(100, &rows);
    assert_eq!(pids(&tree), [100, 300]);
    assert_eq!(tree[1].parent, Some(100));
}

#[test]
fn a_table_without_threads_is_kept_as_it_is() {
    // Windows and macOS: sysinfo never marks an entry as a thread there.
    let listed = [process(4, 0, 0), process(100, 4, 20), process(200, 100, 0)];
    let rows = processes(&listed);
    let expected: Vec<Row> = listed.iter().map(|l| l.row).collect();
    assert_eq!(rows, expected);
}
