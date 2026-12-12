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
