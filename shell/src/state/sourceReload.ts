// Reload on a source row of Settings › Marketplace › Advanced: every plugin the source holds read
// again, with the row busy meanwhile, then a line of what came of it and the plugins kept as they
// were. What the new manifests ask for beyond the grants waits in `grants` for the confirmation
// (GrantNewDialog), which the row opens at once and can open again until each is granted.
//
// Two ways to read: plugin by plugin (`plugin.reload` for each key, state/pluginReload.ts: the
// shell's own folder row and a plugin's card), or by the server for a saved or derived local folder
// (`plugin.sourceReload`), which also finds the plugins the folder gained.

import { createSignal, type Accessor } from "solid-js";
import { workspaces } from "./client";
import { heldBackOfMany, withSentence } from "./installStrings";
import { reloadPlugin } from "./plugins";
import { reloadSourceFolder } from "./pluginSources";
import {
  newGrantsOf,
  reloadEach,
  reloadErrorText,
  reloadSummary,
  sourceReloadOutcomes,
  sourceReloadSummary,
  type NewGrant,
  type ReloadOutcome,
} from "./pluginReload";
import { rl } from "./pluginReloadStrings";

export interface SourceReload {
  busy: Accessor<boolean>;
  /** What the last Reload did, in one line; null before one. */
  summary: Accessor<string | null>;
  /** Why each plugin kept out was refused, by plugin key. */
  errors: Accessor<readonly { key: string; text: string }[]>;
  /** What is new and not granted yet, for the confirmation. */
  grants: Accessor<readonly NewGrant[]>;
  /** The confirmation is open. */
  asking: Accessor<boolean>;
  reload: () => Promise<void>;
  ask: () => void;
  /** The confirmation closed: what is left is what it did not grant. */
  answered: (left: readonly NewGrant[]) => void;
}

/** Reads the source, and says in a line what came of it. */
interface Reading {
  /** Names the source in the line a malformed answer leaves ("The source could not be reloaded."). */
  label: () => string;
  read: () => Promise<ReloadOutcome[]>;
  summarize: (outcomes: readonly ReloadOutcome[]) => string;
  /** A plugin's name by its id, for the sentence on where a plugin read does not run. */
  nameOf: (key: string) => string;
}

/** A workspace's name for the held-back sentence; its slug while the list does not hold it. */
const workspaceName = (slug: string): string => workspaces.list.find((w) => w.slug === slug)?.name ?? slug;

/** The line after a Reload: what `summarize` says, then where the plugins read do not run now (`heldBack`). */
function summaryOf(reading: Reading, outcomes: readonly ReloadOutcome[]): string {
  const read = outcomes.flatMap((o) => (o.ok ? [{ name: reading.nameOf(o.result.plugin), heldBack: o.result.heldBack }] : []));
  return withSentence(reading.summarize(outcomes), heldBackOfMany(read, workspaceName));
}

function createReload(reading: Reading): SourceReload {
  const [busy, setBusy] = createSignal(false);
  const [summary, setSummary] = createSignal<string | null>(null);
  const [errors, setErrors] = createSignal<readonly { key: string; text: string }[]>([]);
  const [grants, setGrants] = createSignal<readonly NewGrant[]>([]);
  const [asking, setAsking] = createSignal(false);
  const reload = async () => {
    if (busy()) return;
    setBusy(true);
    setAsking(false);
    try {
      const outcomes = await reading.read();
      setSummary(summaryOf(reading, outcomes));
      setErrors(outcomes.flatMap((o) => (o.ok ? [] : [{ key: o.key, text: o.error }])));
      const fresh = newGrantsOf(outcomes);
      setGrants(fresh);
      setAsking(fresh.length > 0);
    } catch (error: unknown) {
      // An answer the shell cannot read (a field missing): one error on the row, nothing half-applied.
      setSummary(null);
      setErrors([{ key: "reload", text: reloadErrorText(error, reading.label()) }]);
      setGrants([]);
    } finally {
      setBusy(false);
    }
  };
  return {
    busy,
    summary,
    errors,
    grants,
    asking,
    reload,
    ask: () => { if (grants().length > 0) setAsking(true); },
    answered: (left) => {
      setGrants(left);
      setAsking(false);
    },
  };
}

/** `keys` and `nameOf` are read when Reload is pressed: the plugins the source holds then. Plugin by plugin. */
export function createSourceReload(keys: () => readonly string[], nameOf: (key: string) => string): SourceReload {
  return createReload({
    label: () => rl("row.theSource"),
    read: () => reloadEach(keys(), reloadPlugin, nameOf),
    summarize: (outcomes) => reloadSummary(outcomes, nameOf),
    nameOf,
  });
}

/**
 * Reload of a local folder source the server lists (`plugin.sourceReload`): the plugins it read,
 * the folders it refused as errors, what is new beyond the grants for the confirmation. A failed
 * call (the source gone or off) is one error on the row. `nameOf`: a plugin's name by its id.
 */
export function createFolderReload(id: () => string, name: () => string, nameOf: (key: string) => string = (key) => key): SourceReload {
  return createReload({
    label: name,
    read: async () => {
      try {
        return sourceReloadOutcomes(await reloadSourceFolder(id()));
      } catch (error: unknown) {
        const text = reloadErrorText(error, name());
        return [{ key: id(), ok: false, error: text }];
      }
    },
    summarize: sourceReloadSummary,
    nameOf,
  });
}
