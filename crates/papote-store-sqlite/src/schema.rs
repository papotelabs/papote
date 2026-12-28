//! The schema and its migrations, numbered by SQLite's `user_version`.

use papote_core::store::StoreError;
use rusqlite::Connection;

/// One script per version; version `i + 1` is `MIGRATIONS[i]`.
pub(crate) const MIGRATIONS: &[&str] = &[
    // 1: one table per record type; the record is the JSON `body`.
    "CREATE TABLE workspaces (
         slug TEXT PRIMARY KEY,
         body TEXT NOT NULL
     );
     CREATE TABLE conversations (
         id TEXT PRIMARY KEY,
         workspace TEXT NOT NULL,
         body TEXT NOT NULL
     );
     CREATE INDEX conversations_by_workspace ON conversations (workspace, id);
     CREATE TABLE messages (
         id TEXT PRIMARY KEY,
         conversation_id TEXT NOT NULL,
         body TEXT NOT NULL
     );
     CREATE INDEX messages_by_conversation ON messages (conversation_id, id);
     CREATE TABLE turns (
         id TEXT PRIMARY KEY,
         conversation_id TEXT NOT NULL,
         status TEXT NOT NULL,
         body TEXT NOT NULL
     );
     CREATE INDEX turns_by_status ON turns (status, id);
     CREATE TABLE cards (
         id TEXT PRIMARY KEY,
         conversation_id TEXT NOT NULL,
         turn_id TEXT NOT NULL,
         body TEXT NOT NULL
     );
     CREATE INDEX cards_by_conversation ON cards (conversation_id, id);",
    // 2: `conversations.workspace` nullable, for conversations outside any workspace
    // (`NULL`). SQLite cannot drop `NOT NULL`, so the table is rebuilt: create, copy, drop,
    // rename, then the index again (it went with the dropped table).
    "CREATE TABLE conversations_v2 (
         id TEXT PRIMARY KEY,
         workspace TEXT,
         body TEXT NOT NULL
     );
     INSERT INTO conversations_v2 (id, workspace, body)
         SELECT id, workspace, body FROM conversations;
     DROP TABLE conversations;
     ALTER TABLE conversations_v2 RENAME TO conversations;
     CREATE INDEX conversations_by_workspace ON conversations (workspace, id);",
    // 3: the plugins added to each workspace, with what was granted (`PluginGrant`), in the
    // order added. Kept here, the person's own, never in the workspace folder: a cloned
    // repository cannot add a plugin or grant it anything. No row: nothing added.
    "CREATE TABLE workspace_plugins (
         workspace TEXT NOT NULL,
         plugin TEXT NOT NULL,
         position INTEGER NOT NULL,
         body TEXT NOT NULL,
         PRIMARY KEY (workspace, plugin)
     );",
    // 4: the workspaces that existed before plugins were added per workspace, and whose
    // list has not been written since. Every plugin found was active in them, so at the next
    // start each gets, once, the plugins found then (`PluginGateway::load`); writing a
    // workspace's list removes its row. A workspace created later has none: nothing is added
    // to it until the person adds it. Separate from 3 so a database already at 3 gets it too;
    // a workspace that already has a list is not marked.
    "CREATE TABLE workspace_plugins_unseeded (
         workspace TEXT PRIMARY KEY
     );
     INSERT INTO workspace_plugins_unseeded (workspace)
         SELECT slug FROM workspaces
         WHERE slug NOT IN (SELECT DISTINCT workspace FROM workspace_plugins);",
    // 5: each conversation's agent and effort (`conversation.choose`). The record is JSON, so
    // the bodies written before get them in full: the Assistant, and `null` (the provider's
    // default effort).
    "UPDATE conversations SET body = json_set(body, '$.agent', 'assistant')
         WHERE json_type(body, '$.agent') IS NULL;
     UPDATE conversations SET body = json_set(body, '$.effort', json('null'))
         WHERE json_type(body, '$.effort') IS NULL;",
    // 6: each agent's default provider, model and effort per workspace (Settings › Agents),
    // the `AgentDefault` JSON as `body`. The person's own, never in the workspace folder. No
    // row: no default.
    "CREATE TABLE agent_defaults (
         workspace TEXT NOT NULL,
         agent TEXT NOT NULL,
         body TEXT NOT NULL,
         PRIMARY KEY (workspace, agent)
     );",
    // 7: nothing. It once wrote `"folder": null` into each workspace body for
    // `Workspace::folder`, but that field is `#[serde(default)]`, so a body without it already
    // loads with no folder (`null` until the person sets one); kept as a step so the numbers of
    // 8 and later stay what databases already record.
    "-- no-op: Workspace::folder defaults to null when absent",
    // 8: no plugin added anywhere (decided 2026-11-15: no backward compatibility for added
    // plugins while the project is a work in progress). Every grant (`PluginGrant`) goes, so
    // none is read in an older shape (no recorded backend kind or component hash), and the
    // one-time seeding of 4 goes with its table: no workspace is ever given the plugins found
    // again. Each workspace starts with no plugin; the person adds them. Nothing else hangs
    // off a grant here: the plugins' `${data}` and `${cache}` folders are files under the app
    // data, not rows, and are left on disk.
    "DELETE FROM workspace_plugins;
     DROP TABLE workspace_plugins_unseeded;",
    // 9: the plugins' Activity log (MVP scope, row 169), one row per `ActivityEntry`, keyed by
    // workspace and number, with the columns it is filtered, paged and pruned by. Each
    // workspace's last number is kept apart in `activity_numbers`, so numbering resumes after
    // it even when retention has removed every entry. The indexes serve `activity.list`'s
    // plugin and outcome filters and the prune by age.
    "CREATE TABLE activity (
         workspace TEXT NOT NULL,
         number INTEGER NOT NULL,
         at INTEGER NOT NULL,
         plugin TEXT NOT NULL,
         outcome TEXT NOT NULL,
         body TEXT NOT NULL,
         PRIMARY KEY (workspace, number)
     ) WITHOUT ROWID;
     CREATE INDEX activity_by_time ON activity (workspace, at);
     CREATE INDEX activity_by_plugin ON activity (workspace, plugin, number);
     CREATE INDEX activity_by_outcome ON activity (workspace, outcome, number);
     CREATE TABLE activity_numbers (
         workspace TEXT PRIMARY KEY,
         last INTEGER NOT NULL
     );",
    // 10: the person's own key bindings (Settings › Keyboard shortcuts): one override per
    // command, `owner` `papote` or a plugin id, `body` the JSON list of its keys (empty: no
    // key). The same in every workspace, so no workspace column; never in a workspace folder.
    "CREATE TABLE key_bindings (
         owner TEXT NOT NULL,
         command TEXT NOT NULL,
         body TEXT NOT NULL,
         PRIMARY KEY (owner, command)
     ) WITHOUT ROWID;",
    // 11: the person's approvals of `sensitive` plugin settings read from a workspace's
    // settings file (row 168 of MVP scope): the SHA-256 of the approved value's canonical JSON,
    // one per workspace, plugin and key. Never in the workspace folder, which a clone brings.
    "CREATE TABLE setting_approvals (
         workspace TEXT NOT NULL,
         plugin TEXT NOT NULL,
         key TEXT NOT NULL,
         hash TEXT NOT NULL,
         PRIMARY KEY (workspace, plugin, key)
     ) WITHOUT ROWID;",
    // 12: the core's command tool (`papote.run_trimmed`, rows 175–176 of MVP scope). Its own
    // workspace grant, owner `papote`, one row per workspace, the `CoreGrant` JSON as `body`:
    // beside `workspace_plugins`, never a row of it (every row there is read as an added
    // plugin), and never in the workspace folder. And the saved output of every run, numbered
    // per conversation (`out_<n>`), whole as kept, read back by `papote.read_output` and the
    // panel; `argv` is the JSON list run, `exit_code` NULL on a timeout.
    "CREATE TABLE core_grants (
         workspace TEXT PRIMARY KEY,
         body TEXT NOT NULL
     ) WITHOUT ROWID;
     CREATE TABLE command_outputs (
         conversation TEXT NOT NULL,
         number INTEGER NOT NULL,
         argv TEXT NOT NULL,
         exit_code INTEGER,
         text TEXT NOT NULL,
         PRIMARY KEY (conversation, number)
     );",
    // 13: the person's default provider (Settings › Providers & models, row 185 of MVP
    // scope): at most one row, the provider's id as saved, kept while that provider is not
    // available. Per computer, never in a workspace folder; no row: automatic.
    "CREATE TABLE provider_default (
         id INTEGER PRIMARY KEY CHECK (id = 1),
         provider TEXT NOT NULL
     );",
    // 14: deleting a conversation with Undo. `deleted_at` (ms since the epoch) is set while a
    // deletion is pending: the conversation is hidden from every reader and kept whole until
    // it is purged (its rows removed) or restored (back to NULL). NULL: not deleted.
    "ALTER TABLE conversations ADD COLUMN deleted_at INTEGER;",
    // 15: images attached to a person's message (row 188 of MVP scope), one row per image with
    // its bytes: never in the message body, which every step rereads and every snapshot sends.
    // `message_id` is NULL until a send ties the image to its message, in the message's own
    // transaction; `mime` is the type read from the bytes (`image/png`), `created_at` ms
    // since the epoch. Purged with the conversation; an unsent one older than a day is removed
    // at start (the partial index serves that).
    "CREATE TABLE attachments (
         id TEXT PRIMARY KEY,
         conversation_id TEXT NOT NULL,
         message_id TEXT,
         mime TEXT NOT NULL,
         width INTEGER NOT NULL,
         height INTEGER NOT NULL,
         size INTEGER NOT NULL,
         created_at INTEGER NOT NULL,
         bytes BLOB NOT NULL
     );
     CREATE INDEX attachments_by_conversation ON attachments (conversation_id);
     CREATE INDEX attachments_unsent ON attachments (created_at) WHERE message_id IS NULL;",
    // 16: what a conversation view shows before or beside its messages. A header's
    // `messageCount` is set from the messages it holds (the store keeps it on every commit
    // from here), and the turns of a conversation are read by it for its snapshot.
    "UPDATE conversations SET body = json_set(body, '$.messageCount',
         (SELECT COUNT(*) FROM messages WHERE messages.conversation_id = conversations.id));
     CREATE INDEX turns_by_conversation ON turns (conversation_id, id);",
    // 17: the person's notifications, the bell (row 190 of MVP scope), one row each, the
    // record the JSON `body`. Ids sort by time, so the newest first is `id DESC`. `workspace`
    // NULL outside any, `conversation` NULL for a plugin's notice; `at` ms since the epoch,
    // for the age limit; `read` 0 or 1, the only column that ever changes (and in `body`).
    // Instance-wide, never in a workspace folder; the oldest go past 500 or 30 days.
    "CREATE TABLE notifications (
         id TEXT PRIMARY KEY,
         workspace TEXT,
         conversation TEXT,
         at INTEGER NOT NULL,
         read INTEGER NOT NULL,
         body TEXT NOT NULL
     );
     CREATE INDEX notifications_unread ON notifications (workspace) WHERE read = 0;
     CREATE INDEX notifications_by_conversation ON notifications (conversation);",
    // 18: the tier mapping (Settings › Providers & models, wiki: Providers › Tiers): the model
    // the person maps each tier (`fast`, `balanced`, `best`) to, per provider. Only the
    // person's own choices: Papote's defaults are worked out from the provider's models, never
    // stored. Kept as given while the provider or model is gone. Per computer, like the
    // default provider; no row: Papote's default for that tier.
    "CREATE TABLE tier_models (
         provider TEXT NOT NULL,
         tier TEXT NOT NULL,
         model TEXT NOT NULL,
         PRIMARY KEY (provider, tier)
     );",
    // 19: the person's prepared-conversation presets (Settings › Prepared conversations),
    // per workspace: `id` `<plugin>.<entry>` for a change of a plugin's preset, `own.<n>` for
    // one of their own; `body` the `PresetChange` JSON. Never in a workspace folder; removed
    // with the workspace.
    "CREATE TABLE prepared_presets (
         workspace TEXT NOT NULL,
         id TEXT NOT NULL,
         body TEXT NOT NULL,
         PRIMARY KEY (workspace, id)
     ) WITHOUT ROWID;",
    // 20: retention of saved command outputs. `created_at` (ms since the epoch) dates each one;
    // the outputs saved before this step are dated at the migration, so a first prune never
    // removes them at once. `removed` is 1 once retention emptied the text: the row stays (its
    // number is never given twice, and a read says it was removed). The index serves the prune
    // by age.
    "ALTER TABLE command_outputs ADD COLUMN created_at INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE command_outputs ADD COLUMN removed INTEGER NOT NULL DEFAULT 0;
     UPDATE command_outputs SET created_at = CAST(strftime('%s', 'now') AS INTEGER) * 1000;
     CREATE INDEX command_outputs_by_time ON command_outputs (created_at);",
    // 21: the general agent default of each workspace (Settings › Agents): the provider, model,
    // effort and approval mode every agent of the workspace takes where nothing more specific
    // sets them, the `AgentDefault` JSON as `body`. The person's own, never in the workspace
    // folder; removed with the workspace. No row: none set.
    "CREATE TABLE general_agent_defaults (
         workspace TEXT PRIMARY KEY,
         body TEXT NOT NULL
     ) WITHOUT ROWID;",
    // 22: the person's approval levels (Settings › Agents & models › Approval levels): the built-in
    // levels they edited and the ones they made, the `ApprovalLevel` JSON as `body`, `position`
    // the order made. The same in every workspace, so no workspace column; never in a workspace
    // folder. Since 30, the template new workspaces are given. And what each workspace changes
    // in a level (`LevelOverride`), per workspace and level, folded into each workspace's own
    // levels and dropped by 30. No row: Papote's levels as shipped.
    "CREATE TABLE approval_levels (
         id TEXT PRIMARY KEY,
         position INTEGER NOT NULL,
         body TEXT NOT NULL
     ) WITHOUT ROWID;
     CREATE TABLE level_overrides (
         workspace TEXT NOT NULL,
         level TEXT NOT NULL,
         body TEXT NOT NULL,
         PRIMARY KEY (workspace, level)
     ) WITHOUT ROWID;",
    // 23: the person's Risk sizes table (Settings › Agents › Risk sizes), whole, as the
    // `RiskSizes` JSON; one row at most, the same in every workspace. No row: Papote's rows.
    "CREATE TABLE risk_sizes (
         id INTEGER PRIMARY KEY CHECK (id = 1),
         body TEXT NOT NULL
     );",
    // 24: MCP links (wiki: External MCP servers). `mcp_links`: one outside server, app-wide,
    // the `Link` JSON as `body` without its tools and never with a secret. `mcp_link_tools`:
    // the last tool list read of each link, a `LinkTool` JSON per tool (with the person's
    // approval, switch and size), `position` the server's order. `workspace_mcp_links`: where
    // each link is on, with the tools allowed to run there without asking (a JSON list, as a
    // plugin's `allowedTools`); removed with the workspace and with the link. The person's
    // own, never in a workspace folder: a cloned repository cannot add or turn on a link.
    "CREATE TABLE mcp_links (
         id TEXT PRIMARY KEY,
         body TEXT NOT NULL
     ) WITHOUT ROWID;
     CREATE TABLE mcp_link_tools (
         link TEXT NOT NULL,
         position INTEGER NOT NULL,
         body TEXT NOT NULL,
         PRIMARY KEY (link, position)
     ) WITHOUT ROWID;
     CREATE TABLE workspace_mcp_links (
         workspace TEXT NOT NULL,
         link TEXT NOT NULL,
         allowed_tools TEXT NOT NULL,
         PRIMARY KEY (workspace, link)
     ) WITHOUT ROWID;",
    // 25: the person's ratings of a conversation's replies and of the conversation itself.
    // `target` is `Feedback::key()` (`conversation`, or the rated message's id), `body` the
    // `Feedback` JSON; one per target, replaced when the person edits it, removed with the
    // conversation. Apart from the header, which a running turn writes back whole.
    "CREATE TABLE feedback (
         conversation_id TEXT NOT NULL,
         target TEXT NOT NULL,
         body TEXT NOT NULL,
         PRIMARY KEY (conversation_id, target)
     ) WITHOUT ROWID;",
    // 26: what the person keeps of a plugin per workspace, never in the workspace folder (which
    // may be in git). `plugin_view_state`: its views' state (`plugin.state.*`: filters, a manual
    // order, the active sub-view), `value` the compact JSON. `plugin_local_settings`: its
    // settings kept on this computer (an absolute folder), `value` the JSON. Both go with the
    // workspace, and a plugin's rows go when it leaves the workspace's added list.
    "CREATE TABLE plugin_view_state (
         workspace TEXT NOT NULL,
         plugin TEXT NOT NULL,
         key TEXT NOT NULL,
         value TEXT NOT NULL,
         PRIMARY KEY (workspace, plugin, key)
     ) WITHOUT ROWID;
     CREATE TABLE plugin_local_settings (
         workspace TEXT NOT NULL,
         plugin TEXT NOT NULL,
         key TEXT NOT NULL,
         value TEXT NOT NULL,
         PRIMARY KEY (workspace, plugin, key)
     ) WITHOUT ROWID;",
    // 27: adding a tool to a conversation is an act of the approval level, `tool.add:<tool>`
    // (wiki: Permissions and approval levels › 11). Papote's levels gained `tool.add:*` → Ask;
    // a level the person saved before has no such row, so one that allows everything would let
    // an agent add tools silently. Each gets the row once, last of its rules (right above
    // Everything else), unless it has a `tool.add` row already. *Never ask* as edited is left
    // as it is: Papote's has no such row either.
    "UPDATE approval_levels
        SET body = json_insert(body, '$.rules[#]', json('{\"item\":\"tool.add:*\",\"state\":\"ask\"}'))
      WHERE id <> 'never'
        AND NOT EXISTS (
            SELECT 1 FROM json_each(approval_levels.body, '$.rules') AS r
             WHERE json_extract(r.value, '$.item') LIKE 'tool.add:%'
        );",
    // 28: automations (wiki: Automated notes), per workspace, plugin and key (the Dashboard's
    // panel id). `automation_approvals`: the person's approval to run one on this computer, the
    // hash of what they approved (prompt, agent, provider, model, effort, trigger), as a
    // `sensitive` setting's (11); never in the workspace folder, which a clone brings.
    // `automation_runs`: one row per run, `run` the turn's id; times are ms since the epoch
    // (UTC); `ended_at`, `ok` and `error` are NULL while it runs, and the unique partial index
    // holds an automation to one run going. `automation_schedule`: what the scheduler keeps
    // between runs, when the trigger is next due and the due time of the last run skipped.
    // All three go with the workspace and with the plugin when it leaves the added list.
    "CREATE TABLE automation_approvals (
         workspace TEXT NOT NULL,
         plugin TEXT NOT NULL,
         key TEXT NOT NULL,
         hash TEXT NOT NULL,
         PRIMARY KEY (workspace, plugin, key)
     ) WITHOUT ROWID;
     CREATE TABLE automation_runs (
         run TEXT PRIMARY KEY,
         workspace TEXT NOT NULL,
         plugin TEXT NOT NULL,
         key TEXT NOT NULL,
         conversation TEXT NOT NULL,
         started_at INTEGER NOT NULL,
         ended_at INTEGER,
         ok INTEGER,
         error TEXT
     );
     CREATE INDEX automation_runs_by_key
         ON automation_runs (workspace, plugin, key, started_at);
     CREATE UNIQUE INDEX automation_runs_open
         ON automation_runs (workspace, plugin, key) WHERE ended_at IS NULL;
     CREATE TABLE automation_schedule (
         workspace TEXT NOT NULL,
         plugin TEXT NOT NULL,
         key TEXT NOT NULL,
         next_due INTEGER,
         last_skipped INTEGER,
         PRIMARY KEY (workspace, plugin, key)
     ) WITHOUT ROWID;",
    // 29: the runs of automations removed (a revoke, a purge, a plugin leaving the added list,
    // a workspace deleted) whose hidden conversations are not yet known gone, as their
    // `automation_runs` rows were: written in the transaction that removes those rows, and
    // dropped once the conversation is purged, so a cleanup cut off is tried again. Not kept
    // per workspace: it outlives the workspace it names.
    crate::automations::CLEANUP_MIGRATION,
    // 30: approval levels per workspace (spec: Approval levels per workspace). A workspace
    // owns its whole set of levels, `workspace_levels` (the `ApprovalLevel` JSON as `body`,
    // `position` the order made), and its Always deny list, `workspace_always_deny` (one item
    // per row, `position` its order); both go with the workspace. `approval_levels` stays as
    // the template new workspaces are given, with `template_always_deny`. Each workspace then
    // gets its levels, the shared ones with its overrides applied, and its core grant's Blocked
    // items as its Always deny list ([`crate::levels_migration::per_workspace`], run in this
    // step's transaction after the script), and `level_overrides` is dropped.
    "CREATE TABLE workspace_levels (
         workspace TEXT NOT NULL,
         id TEXT NOT NULL,
         position INTEGER NOT NULL,
         body TEXT NOT NULL,
         PRIMARY KEY (workspace, id)
     ) WITHOUT ROWID;
     CREATE TABLE workspace_always_deny (
         workspace TEXT NOT NULL,
         position INTEGER NOT NULL,
         item TEXT NOT NULL,
         PRIMARY KEY (workspace, position)
     ) WITHOUT ROWID;
     CREATE TABLE template_always_deny (
         position INTEGER PRIMARY KEY,
         item TEXT NOT NULL
     );",
    // 31: Papote keeps no grant of its own (spec: Approval levels per workspace, part 2): the
    // conversation's level and the workspace's Always deny list answer every program and host
    // of `papote.run_trimmed`. Step 30 already moved each grant's Blocked items to Always deny,
    // and its Granted programs and hosts never decided anything a level did not: the table goes.
    "DROP TABLE core_grants;",
    // 32: files of any type attached to a message, in the `attachments` table beside the
    // images, so the ties, the removal and the purges serve both. `kind` is `image` or
    // `file`; a file's row is its record alone: `name` it is placed under, `size`, and no
    // bytes (`bytes` empty, `mime` empty, `width` and `height` 0). Its bytes wait in the data
    // folder until placed in the working folder, never here.
    "ALTER TABLE attachments ADD COLUMN kind TEXT NOT NULL DEFAULT 'image';
     ALTER TABLE attachments ADD COLUMN name TEXT;",
    // 33: connected accounts (design: Connected accounts › 6), app-wide like the MCP links.
    crate::accounts::MIGRATION,
    // 34: *Never ask* never asks and *Only most important* is what *Never ask* was: a built-in
    // level stored as a former preset, never edited, becomes today's
    // ([`crate::presets_migration::current_presets`], run after this empty script).
    "-- 34: code only",
    // 35: the same again, now also for a former preset with only **Always allow**'s Allow rows
    // on top, which 34 took for an edited copy and kept: *Never ask* still asked about hosts.
    "-- 35: code only",
    // 36: the exact texts of the instructions model calls were given, kept once under their
    // fingerprint, and the conversations naming each (the Instructions details of a reply).
    crate::prompt_texts::MIGRATION,
    // 37: the Web Push subscriptions of a remote backend's browsers, and the access key's
    // fingerprint they were saved under.
    crate::push::MIGRATION,
];

/// What a step does that its script cannot: run right after it, in its transaction.
type CodeStep = fn(&Connection) -> rusqlite::Result<()>;

/// The steps that run code after their script, by the version they bring the database to.
const CODE_STEPS: &[(usize, CodeStep)] = &[
    (30, crate::levels_migration::per_workspace),
    (34, crate::presets_migration::current_presets),
    (35, crate::presets_migration::current_presets),
];

/// The data version this build writes: the number of [`MIGRATIONS`].
pub(crate) const LATEST: usize = MIGRATIONS.len();

/// The data version the database is at (SQLite's `user_version`; 0 for a new file).
pub(crate) fn version(conn: &Connection) -> rusqlite::Result<usize> {
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    // A negative user_version is not one this build wrote; read it as newer than known.
    Ok(usize::try_from(version).unwrap_or(usize::MAX))
}

/// Brings the database to the latest version, one transaction per step. A database newer
/// than this build is refused rather than misread. The file store goes through
/// [`crate::upgrade`], which snapshots first; this is the in-memory path.
pub fn migrate(conn: &mut Connection) -> Result<(), StoreError> {
    let backend = |e: rusqlite::Error| StoreError::Backend(e.to_string());
    let current = version(conn).map_err(backend)?;
    if current > LATEST {
        return Err(StoreError::Backend(
            crate::OpenError::NewerData {
                found: current,
                known: LATEST,
            }
            .to_string(),
        ));
    }
    run_steps(conn, MIGRATIONS, current).map_err(backend)
}

/// Runs `scripts[from..]`, each in its own transaction with the version it brings the
/// database to, and the code of that version ([`CODE_STEPS`]) after its script, so a failed
/// step leaves the database at the last step that succeeded. `scripts` is [`MIGRATIONS`]
/// except in tests, which add a step that fails.
pub(crate) fn run_steps(
    conn: &mut Connection,
    scripts: &[&str],
    from: usize,
) -> rusqlite::Result<()> {
    for (i, script) in scripts.iter().enumerate().skip(from) {
        let tx = conn.transaction()?;
        tx.execute_batch(script)?;
        for (_, code) in CODE_STEPS.iter().filter(|(v, _)| *v == i + 1) {
            code(&tx)?;
        }
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}
