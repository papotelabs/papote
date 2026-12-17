// The first start of a worktree preview (worktree-preview.mjs) gets a copy of dev-agent-test's
// database, so it opens on the same workspace and conversations as that copy rather than on an
// empty Papote. The copy is SQLite's own snapshot (VACUUM INTO, on a read-only connection), which
// is consistent while that copy of Papote runs and writes: never a file copy of a live database
// and its WAL. Nothing else of that folder is taken (no plugin data, no lock, no log).

import fs from "node:fs";
import { join } from "node:path";

/**
 * dev-agent-test's data folder: its Runner script sets CARGO_TARGET_DIR to `../target/agent`,
 * which cargo (run from the repository's root by papote-dev.mjs) reads from the root, so
 * `<main>/../target/agent/papote-dev-data`; `<main>/target/agent/papote-dev-data` too, should it
 * be read from shell/. The first holding a database, else null.
 * @param {string} mainDir The main checkout.
 */
export function devAgentTestData(mainDir) {
  return [join(mainDir, "..", "target", "agent", "papote-dev-data"), join(mainDir, "target", "agent", "papote-dev-data")]
    .find((d) => fs.existsSync(join(d, "papote.db"))) ?? null;
}

/**
 * Gives `dataDir` a snapshot of dev-agent-test's database when it has no database yet. Never
 * fails: what it could not do is said, and the data folder then starts empty.
 * @param {{ mainDir: string, dataDir: string, say: (text: string) => void }} options
 */
export async function seedData({ mainDir, dataDir, say }) {
  fs.mkdirSync(dataDir, { recursive: true });
  if (fs.existsSync(join(dataDir, "papote.db"))) return;
  const from = devAgentTestData(mainDir);
  if (!from) return say("no dev-agent-test data to start from: the data folder starts empty");
  const tmp = join(dataDir, "papote.db.seeding");
  try {
    // node:sqlite says once that it is experimental: not worth a line in an agent's output.
    const listeners = process.listeners("warning");
    process.removeAllListeners("warning");
    const { DatabaseSync } = await import("node:sqlite");
    await new Promise((resolve) => setImmediate(resolve));
    for (const l of listeners) process.on("warning", l);
    fs.rmSync(tmp, { force: true });
    const db = new DatabaseSync(join(from, "papote.db"), { readOnly: true });
    try {
      db.prepare("VACUUM INTO ?").run(tmp);
    } finally {
      db.close();
    }
    fs.renameSync(tmp, join(dataDir, "papote.db"));
    say(`seeded the data folder from dev-agent-test's (${from})`);
  } catch (e) {
    fs.rmSync(tmp, { force: true });
    say(`could not seed the data folder from ${from} (${e instanceof Error ? e.message : String(e)}): it starts empty`);
  }
}
