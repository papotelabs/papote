// The header search's draft (state/palette.ts): a palette open with a text or a kind narrowed to
// when the page went comes back open with it, its row chosen too. Closing the palette is a cancel:
// the draft goes at once. Kept for the workspace it was typed in (the address it opened over), and
// never when it opened over a secret conversation.

import { isRecord } from "../api/patch";
import { keptRead, keptSignal } from "./kept";
import { workspaceOfAddress } from "./placeMemory";
import { conversationOfAddress, isSecretId } from "./secretConversation";

/** What the palette held: its text, the kind narrowed to (null: All), the row chosen. */
export interface PaletteDraft {
  text: string;
  kind: string | null;
  row: string | null;
}

interface Stored extends PaletteDraft {
  /** The workspace it was typed in; null: a page outside any workspace. */
  workspace: string | null;
}

const MAX_TEXT = 2000;
const MAX_KEY = 500;
const text = keptRead.text(MAX_TEXT);
const key = keptRead.text(MAX_KEY);

const orNull = (v: unknown, read: (v: unknown) => string | undefined): string | null | undefined =>
  (v === null ? null : read(v));

function readStored(v: unknown): Stored | null | undefined {
  if (!isRecord(v)) return undefined;
  const t = text(v.text);
  const kind = orNull(v.kind, key);
  const row = orNull(v.row, key);
  const workspace = orNull(v.workspace, key);
  if (t === undefined || kind === undefined || row === undefined || workspace === undefined) return undefined;
  return { text: t, kind, row, workspace };
}

const [stored, setStored] = keptSignal<Stored | null>("frame.palette.draft", null, readStored, { draft: true });

/** The draft to open again over `address`: null when none, or when it was typed in another workspace. */
export function readPaletteDraft(address: string): PaletteDraft | null {
  const s = stored();
  if (s === null) return null;
  if (s.workspace !== workspaceOfAddress(address)) {
    setStored(null);
    return null;
  }
  return { text: s.text, kind: s.kind, row: s.row };
}

/**
 * Keeps what the palette, opened over `address`, holds: null (closed) or an empty one removes the
 * draft at once; one opened over a secret conversation is never kept.
 */
export function keepPaletteDraft(draft: PaletteDraft | null, address: string): void {
  const open = conversationOfAddress(address);
  const secret = open !== null && isSecretId(open);
  if (draft === null || secret || (draft.text === "" && draft.kind === null)) {
    if (stored() !== null) setStored(null);
    return;
  }
  if (draft.text.length > MAX_TEXT) return;
  const fits = (v: string | null) => (v !== null && v.length <= MAX_KEY ? v : null);
  setStored({ text: draft.text, kind: fits(draft.kind), row: fits(draft.row), workspace: workspaceOfAddress(address) });
}
