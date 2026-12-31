use super::Sampler;
use crate::owners::Owners;
use std::collections::HashSet;
use std::sync::mpsc;
use std::thread;

/// The thread IDs of this process but its main one, from `/proc/self/task`.
fn my_threads(me: u32) -> HashSet<u32> {
    std::fs::read_dir("/proc/self/task")
        .expect("/proc/self/task")
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
        .filter(|tid| *tid != me)
        .collect()
}

#[test]
fn the_threads_of_a_process_are_not_listed_as_processes() {
    const THREADS: usize = 4;
    let (ready_tx, ready_rx) = mpsc::channel();
    let mut stops = Vec::new();
    let mut handles = Vec::new();
    for i in 0..THREADS {
        let ready = ready_tx.clone();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        stops.push(stop_tx);
        let handle = thread::Builder::new()
            .name(format!("monitor-task-{i}"))
            .spawn(move || {
                // std names the thread before it runs this.
                ready.send(()).expect("the test waits");
                let _ = stop_rx.recv();
            })
            .expect("a thread");
        handles.push(handle);
    }
    for _ in 0..THREADS {
        ready_rx.recv().expect("each thread starts");
    }
    let me = std::process::id();
    let threads = my_threads(me);
    assert!(threads.len() >= THREADS, "{threads:?}");

    let mut sampler = Sampler::new().expect("a sampler");
    let (snapshot, others) = sampler.sample(0, true, &Owners::default());

    assert!(
        snapshot.procs.iter().any(|p| p.pid == me),
        "this process is in its parent's tree"
    );
    let listed: Vec<(u32, &str)> = snapshot
        .procs
        .iter()
        .map(|p| (p.pid, p.name.as_str()))
        .chain(others.iter().map(|o| (o.pid, o.name.as_str())))
        .filter(|(pid, _)| threads.contains(pid))
        .collect();
    assert!(listed.is_empty(), "threads listed as processes: {listed:?}");

    drop(stops);
    for handle in handles {
        handle.join().expect("each thread ends");
    }
}
