// The go-ahead a plugin view's `conversation.start` needs (ui/cards/StartConversationsDialog.tsx):
// the list is prepared by the server (`conversation.startPrepare`: checked, kept under a one-time
// token, nothing started), then the card, drawn by the shell from that answer alone, waits for the
// person. Start sends `conversation.start` with the token; Cancel (or Escape) sends
// `conversation.startCancel` and the view hears a `declined` refusal. One card shows at a time, the
// others wait their turn in order; a view with a card already waiting is refused a second
// (`invalid`), so one view cannot pile up cards.

import type { ConversationStartPrepared } from "@bindings/ConversationStartPrepared";
import type { StartConversation, StartResult } from "@papote/plugin";
import { createSignal } from "solid-js";
import { VIEW_ACT_WORDS, ViewActRefusal } from "../plugins/viewActs";
import { connection } from "./client";
import { scs } from "./conversationStartStrings";

/** What the card draws: the plugin's name and the list the server kept. */
export interface StartCardData {
  pluginName: string;
  conversations: ConversationStartPrepared[];
}

interface Pending {
  card: StartCardData;
  key: string;
  workspace: string;
  plugin: string;
  token: string;
  answer: { resolve: (result: StartResult) => void; reject: (error: unknown) => void };
}

const [queue, setQueue] = createSignal<Pending[]>([]);
const [sending, setSending] = createSignal(false);
/** The views (`workspace/plugin`) that have a start waiting: being prepared or in the queue. */
const waiting = new Set<string>();

/** The card to show now (the first of the queue); null when none waits. */
export function startCard(): StartCardData | null {
  return queue()[0]?.card ?? null;
}

/** Whether Start was pressed and `conversation.start` has not answered: the card cannot be closed meanwhile. */
export const startSending = sending;

/** Drops a prepared list on the server, best effort: it expires by itself when this fails. */
function dropToken(workspace: string, plugin: string, token: string): void {
  connection.request("conversation.startCancel", { workspace, plugin, token }).catch(() => undefined);
}

const declined = () => new ViewActRefusal("declined", VIEW_ACT_WORDS.declined);

/**
 * Asks the server to check `conversations` and shows the go-ahead card for what it kept. Resolves
 * with the conversations started once the person presses Start; rejects with a `declined`
 * {@link ViewActRefusal} on Cancel or when `signal` aborts (the view ended: its queued or open card
 * goes, its prepared list is dropped, and a prepare still in flight is dropped when it answers),
 * `invalid` for a second ask of the same view while one waits, or the server's refusal as it came
 * (-32602, -32001; on a partial failure of Start its `data.started` lists what did start).
 */
export function askStart(workspace: string, plugin: string, pluginName: string, conversations: StartConversation[], signal?: AbortSignal): Promise<StartResult> {
  const key = `${workspace}/${plugin}`;
  if (waiting.has(key)) return Promise.reject(new ViewActRefusal("invalid", scs("busy")));
  if (signal?.aborted === true) return Promise.reject(declined());
  waiting.add(key);
  return new Promise<StartResult>((resolve, reject) => {
    let entry: Pending | null = null;
    // Whether the promise is settled: what comes after (an abort, a late prepare) changes nothing.
    let over = false;
    const settle = <T,>(fn: (value: T) => void) => (value: T) => {
      over = true;
      signal?.removeEventListener("abort", abort);
      fn(value);
    };
    function abort(): void {
      if (over) return;
      const mine = entry;
      // Start is on its way: its answer frees the view's key and closes the card.
      if (mine !== null && sending() && queue()[0] === mine) {
        settle(reject)(declined());
        return;
      }
      waiting.delete(key);
      if (mine !== null) {
        setQueue((now) => now.filter((e) => e !== mine));
        dropToken(workspace, plugin, mine.token);
      }
      settle(reject)(declined());
    }
    signal?.addEventListener("abort", abort, { once: true });
    connection.request("conversation.startPrepare", { workspace, plugin, conversations }).then(
      (prepared) => {
        if (over) {
          dropToken(workspace, plugin, prepared.token);
          return;
        }
        entry = { key, workspace, plugin, token: prepared.token, card: { pluginName, conversations: prepared.conversations }, answer: { resolve: settle(resolve), reject: settle(reject) } };
        const queued = entry;
        setQueue((now) => [...now, queued]);
      },
      (error: unknown) => {
        if (over) return;
        waiting.delete(key);
        settle(reject)(error);
      },
    );
  });
}

function leave(entry: Pending): void {
  waiting.delete(entry.key);
  setQueue((now) => now.filter((e) => e !== entry));
}

/** Start: sends `conversation.start` with the card's token; the view hears what started, or the server's refusal. */
export async function confirmStart(): Promise<void> {
  const entry = queue()[0];
  if (entry === undefined || sending()) return;
  setSending(true);
  try {
    const { started } = await connection.request("conversation.start", { workspace: entry.workspace, plugin: entry.plugin, token: entry.token });
    leave(entry);
    entry.answer.resolve({ started });
  } catch (error) {
    leave(entry);
    entry.answer.reject(error);
  } finally {
    setSending(false);
  }
}

/** Cancel, Escape or the close button: drops the prepared list (best effort) and the view hears `declined`. Nothing while Start is sending. */
export function cancelStart(): void {
  const entry = queue()[0];
  if (entry === undefined || sending()) return;
  leave(entry);
  dropToken(entry.workspace, entry.plugin, entry.token);
  entry.answer.reject(declined());
}
