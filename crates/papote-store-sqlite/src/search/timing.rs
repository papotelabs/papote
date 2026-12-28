//! How long the search takes on a large database. Not a check: it prints what it measured.
//!
//! `cargo test --release -p papote-store-sqlite --lib search::timing -- --ignored --nocapture`
//! (`PAPOTE_SEARCH_TIMING_CONVERSATIONS` sets the size; 2000 by default). The database is a
//! file written as version 38 left one: each conversation holds 100 messages of prose and 50
//! tool results of 2 KB, so the index is first filled by the backfill, which is timed too.

use crate::SqliteStore;
use papote_core::conversation_search::SearchQuery;
use papote_core::ids::{ConversationId, MessageId, WorkspaceSlug};
use papote_core::store::{ChangeSet, Store};
use std::time::{Duration, Instant};

/// A small generator, the same at every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// An index below `n`, the low ones far more often (as words are in a language).
    fn skewed(&mut self, n: usize) -> usize {
        let u = (self.next() % 1_000_000) as f64 / 1_000_000.0;
        ((u * u * u) * n as f64) as usize
    }
}

fn vocabulary(rng: &mut Rng) -> Vec<String> {
    const PARTS: [&str; 24] = [
        "ta", "re", "mi", "con", "ver", "sa", "tion", "pro", "le", "ku", "né", "ou", "st", "an",
        "di", "plu", "gin", "work", "tree", "bu", "ild", "é", "zo", "qua",
    ];
    (0..6000)
        .map(|_| {
            let parts = 1 + rng.next() % 4;
            (0..parts)
                .map(|_| PARTS[(rng.next() % 24) as usize])
                .collect()
        })
        .collect()
}

fn prose(rng: &mut Rng, words: &[String]) -> String {
    let n = 40 + rng.next() % 50;
    let picked: Vec<&str> = (0..n)
        .map(|_| words[rng.skewed(words.len())].as_str())
        .collect();
    picked.join(" ")
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement, run by hand"]
async fn timings_on_a_large_database() {
    let conversations: u32 = std::env::var("PAPOTE_SEARCH_TIMING_CONVERSATIONS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2000);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let words = vocabulary(&mut rng);
    let header = crate::tests::records().conversations.remove(0);
    let base = crate::tests::records().messages.remove(0);
    let tool_result = "x".repeat(2000);
    let mut prose_bytes = 0usize;
    {
        // Written past the store, as rows the index has never seen.
        drop(SqliteStore::open(&path).unwrap());
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        let tx = conn.transaction().unwrap();
        let mut n = 0u64;
        for c in 0..conversations {
            let mut conv = header.clone();
            conv.id = ConversationId::parse(&format!("c_{c:026}")).unwrap();
            // One conversation in ten is in another workspace.
            let slug = if c % 10 == 0 { "ops" } else { "dev" };
            conv.workspace = Some(WorkspaceSlug::parse(slug).unwrap());
            conv.title = prose(&mut rng, &words).chars().take(40).collect();
            conv.updated_at = papote_core::time::Timestamp(i64::from(c));
            tx.execute(
                "INSERT INTO conversations (id, workspace, body) VALUES (?1, ?2, ?3)",
                [
                    conv.id.as_str(),
                    slug,
                    &serde_json::to_string(&conv).unwrap(),
                ],
            )
            .unwrap();
            for i in 0..150 {
                n += 1;
                let mut m = base.clone();
                m.id = MessageId::parse(&format!("m_{n:026}")).unwrap();
                m.conversation_id = conv.id.clone();
                let body = if i % 3 == 2 {
                    // A tool result: its role is all the backfill reads of it.
                    format!(r#"{{"role":"tool","content":"{tool_result}"}}"#)
                } else {
                    let text = prose(&mut rng, &words);
                    prose_bytes += text.len();
                    m.blocks = vec![papote_core::message::Block::Text { text }];
                    serde_json::to_string(&m).unwrap()
                };
                tx.execute(
                    "INSERT INTO messages (id, conversation_id, body) VALUES (?1, ?2, ?3)",
                    [m.id.as_str(), conv.id.as_str(), &body],
                )
                .unwrap();
            }
        }
        tx.commit().unwrap();
    }
    let size = |p: &std::path::Path| std::fs::metadata(p).map_or(0, |m| m.len()) / (1024 * 1024);
    let before = size(&path);
    let store = SqliteStore::open(&path).unwrap();
    let started = Instant::now();
    let read = store.finish_search_index().await.unwrap();
    let backfill = started.elapsed();
    {
        let conn = store.conn.lock().unwrap();
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
    }
    eprintln!(
        "{conversations} conversations, {read} messages ({} MB of prose), database {before} MB \
         then {} MB with the index; backfill {backfill:.1?} ({:.0} messages/s)",
        prose_bytes / (1024 * 1024),
        size(&path),
        read as f64 / backfill.as_secs_f64(),
    );

    let dev = WorkspaceSlug::parse("dev").unwrap();
    let common = words[0].clone();
    let rare = words[5990].clone();
    let queries = [
        ("most common word", common.clone()),
        ("rare word", rare.clone()),
        ("two words", format!("{} {}", words[3], words[40])),
        (
            "three words, one short",
            format!("{} {} a", words[7], words[90]),
        ),
        ("common word and two letters", format!("{common} re")),
        ("accents typed without", "plugin ne".to_owned()),
        ("no match, long", "zzzzqqqqxxxx".repeat(10)),
        ("one letter", "a".to_owned()),
        ("two letters, common", "re".to_owned()),
        ("two letters, absent", "zq".to_owned()),
        ("emoji", "🚀".to_owned()),
    ];
    for (name, typed) in &queries {
        let query = SearchQuery::parse(typed).unwrap();
        let mut times = Vec::new();
        let mut total = 0;
        for _ in 0..9 {
            let started = Instant::now();
            let answer = store.search_conversations(&dev, &query, 20).await.unwrap();
            times.push(started.elapsed());
            total = answer.total;
        }
        let shown: String = typed.chars().take(24).collect();
        eprintln!(
            "{name:32} {shown:26} total {total:5}  median {:.2?}",
            median(times)
        );
    }

    // What a commit of one prose message costs with the index, a search running beside it.
    let mut times = Vec::new();
    for i in 0..50u32 {
        let mut m = base.clone();
        m.id = MessageId::parse(&format!("m_9{i:025}")).unwrap();
        m.conversation_id = ConversationId::parse(&format!("c_{:026}", 1)).unwrap();
        m.blocks = vec![papote_core::message::Block::Text {
            text: prose(&mut rng, &words),
        }];
        let searching = {
            let store = store.clone();
            let dev = dev.clone();
            let query = SearchQuery::parse(&common).unwrap();
            tokio::spawn(async move { store.search_conversations(&dev, &query, 20).await })
        };
        let started = Instant::now();
        store
            .commit(ChangeSet {
                messages: vec![m],
                ..Default::default()
            })
            .await
            .unwrap();
        times.push(started.elapsed());
        searching.await.unwrap().unwrap();
    }
    eprintln!(
        "commit of one message beside a search: median {:.2?}",
        median(times)
    );
}
