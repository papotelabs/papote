// "Ask about these lines" (wiki: Git plugin › Owners): from lines selected in the code editor or in
// a diff of the working tree, open the conversation that wrote them (the Git plugin's `owners`
// handler names them, most recent first) with a prepared prompt in its composer, unsent; with none
// left, a new conversation holds it as a draft. The flow takes its effects as `AskDeps`, so it is
// tested without a socket; askAboutStart.ts wires the real ones.

import type { ConversationState } from "@bindings/ConversationState";

/** The lines asked about: a file's, as the person sees them. */
export interface AskedLines {
  path: string;
  /** 1-based file lines, `from` ≤ `to`. */
  from: number;
  to: number;
  /** The selected code. */
  text: string;
}

/** The fence for `text`: three backticks, or one more than the longest run inside it. */
function fenceOf(text: string): string {
  const runs = text.match(/`+/g) ?? [];
  return "`".repeat(Math.max(3, ...runs.map((r) => r.length + 1)));
}

/** The language tag of a fenced block: the file's extension (`ts`, `rs`), none when it has none. */
export function languageTag(path: string): string {
  const name = path.slice(path.lastIndexOf("/") + 1);
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

/**
 * The prepared prompt: what is asked about, the code in a fenced block, then a blank line where the
 * cursor goes.
 */
export function promptOf(lines: AskedLines): string {
  const range = lines.from === lines.to ? `line ${lines.from}` : `lines ${lines.from}-${lines.to}`;
  const fence = fenceOf(lines.text);
  return `About \`${lines.path}\` ${range}:\n${fence}${languageTag(lines.path)}\n${lines.text}\n${fence}\n\n`;
}

/** The conversation ids of an `owners` answer, in its order (most recent first); none when it is not that shape. */
export function ownerIds(answer: unknown): string[] {
  if (typeof answer !== "object" || answer === null || !("owners" in answer) || !Array.isArray(answer.owners)) return [];
  const ids: string[] = [];
  for (const owner of answer.owners as unknown[]) {
    if (typeof owner !== "object" || owner === null || !("conversation" in owner)) continue;
    const id = owner.conversation;
    if (typeof id === "string" && id !== "" && !ids.includes(id)) ids.push(id);
  }
  return ids;
}

/** What the shell knows of a listed conversation. */
export interface Listed {
  workspace: string | null;
  state: ConversationState;
}

export interface AskDeps {
  /** The Git plugin's `owners` answer; rejects when it cannot answer (no Git plugin, a failure). */
  owners: (args: { path: string; start: number; end: number; folder?: string }) => Promise<unknown>;
  /** The listed conversation, or undefined when none is (deleted, hidden, never existed). */
  listed: (id: string) => Listed | undefined;
  /** Puts an ended or done conversation back on the person's turn; rejects when it may not. */
  reopen: (id: string) => Promise<void>;
  /** Creates a conversation in `workspace`. */
  create: (workspace: string) => Promise<string>;
  draftOf: (id: string) => string;
  setDraft: (id: string, text: string) => void;
  /** Opens the conversation, its composer focused with the cursor at the end. */
  open: (id: string, workspace: string) => void;
}

export interface Asked {
  conversation: string;
  /** A new conversation: no owner could be opened. */
  created: boolean;
}

/**
 * The first owner that still exists in `workspace` and can be opened (an ended or done one is
 * reopened), or null. An owner whose reopening is refused is passed over.
 */
export async function pickOwner(ids: readonly string[], workspace: string, deps: Pick<AskDeps, "listed" | "reopen">): Promise<string | null> {
  for (const id of ids) {
    const c = deps.listed(id);
    if (c === undefined || c.workspace !== workspace) continue;
    if (c.state === "ended" || c.state === "done") {
      try {
        await deps.reopen(id);
      } catch {
        continue;
      }
    }
    return id;
  }
  return null;
}

/**
 * Opens the conversation to ask in, its composer holding the prompt (after what was already
 * typed there), unsent. Rejects only when a new conversation cannot be created.
 */
export async function askAbout(lines: AskedLines, workspace: string, folder: string | null, deps: AskDeps): Promise<Asked> {
  let ids: string[] = [];
  try {
    ids = ownerIds(await deps.owners({ path: lines.path, start: lines.from, end: lines.to, ...(folder === null ? {} : { folder }) }));
  } catch {
    // No owners to name: a new conversation takes it.
  }
  const owner = await pickOwner(ids, workspace, deps);
  const conversation = owner ?? (await deps.create(workspace));
  const typed = deps.draftOf(conversation);
  deps.setDraft(conversation, typed === "" ? promptOf(lines) : `${typed.trimEnd()}\n\n${promptOf(lines)}`);
  deps.open(conversation, workspace);
  return { conversation, created: owner === null };
}
