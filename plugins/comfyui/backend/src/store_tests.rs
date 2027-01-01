use super::*;
use crate::jobs::{Image, State};
use crate::testing::{Fake, job};
use serde_json::json;

/// A run going whose inputs hold `kib` KiB of text, as a workflow with long text inputs makes.
fn big(fake: &Fake, n: usize, kib: usize) -> Job {
    let p = fake.plugin();
    let mut j = job(&format!("rbig{n:04}"), &p.workflows[0], Some("c1"), 0, vec![Image::new(crate::host::uuid(n as u64 + 1, 7), Some(1))]);
    j.values.insert("text".into(), json!("x".repeat(kib * 1024)));
    j
}

fn stored_ids(fake: &Fake) -> Vec<String> {
    let text = fake.w().files.get("jobs.json").cloned().unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    v["jobs"].as_array().unwrap().iter().map(|j| j["id"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn a_run_is_refused_when_it_could_not_be_kept_with_every_run_going() {
    let fake = Fake::up();
    let mut jobs: Vec<Job> = (0..18).map(|n| big(&fake, n, 48)).collect();
    // 18 runs going of 48 KiB, each image of which may still grow, and one more run or image:
    // past what can be read back.
    assert_eq!(admit(&mut jobs, &big(&fake, 20, 48)), Err(FULL.into()));
    assert_eq!(admit_image(&jobs, 0, &Image::new(crate::host::uuid(99, 7), None)), Err(FULL.into()));
    assert_eq!(jobs.len(), 18, "none dropped");
    // Once they ended, they make room.
    for j in &mut jobs {
        j.images[0].state = State::Done;
    }
    assert_eq!(admit(&mut jobs, &big(&fake, 20, 48)), Ok(()));
    assert_eq!(admit_image(&jobs, 0, &Image::new(crate::host::uuid(99, 7), None)), Ok(()));
}

#[test]
fn every_run_going_is_saved_and_the_newest_ended_ones_that_fit() {
    let fake = Fake::up();
    let mut jobs: Vec<Job> = (0..30).map(|n| big(&fake, n, 48)).collect();
    // The oldest ended; the newest of them too; the two in between go on.
    for n in [0, 1, 2, 29] {
        jobs[n].images[0].state = State::Done;
    }
    for j in jobs.iter_mut().skip(3).take(26).filter(|j| j.id != "rbig0015" && j.id != "rbig0016") {
        j.images[0].state = State::Failed;
    }
    save_jobs(&mut fake.clone(), &jobs).unwrap();
    let kept = stored_ids(&fake);
    assert!(kept.contains(&"rbig0015".to_owned()) && kept.contains(&"rbig0016".to_owned()), "the runs going: {kept:?}");
    assert!(kept.contains(&"rbig0029".to_owned()) && !kept.contains(&"rbig0000".to_owned()), "the newest ended: {kept:?}");
    let order: Vec<usize> = kept.iter().map(|id| id[4..].parse().unwrap()).collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "in order: {order:?}");
    assert_eq!(load_jobs(&mut fake.clone()).len(), kept.len());
}
