// The workspace Rename dialog's draft (WorkspaceDialogs.tsx): the name typed and not saved, with
// the workspace and the menu (Home's cards or the switcher, by its id) it was opened from. The
// dialog left open with a name typed comes back open with it after a reload; saving or cancelling
// removes it at once. One dialog shows at a time, so one draft is kept. A dialog with no menu id
// keeps none.

import { isRecord } from "../../api/patch";
import { keptRead, keptSignal } from "../../state/kept";

export interface RenameDraft {
  /** The workspace menu's id (createWorkspaceMenu's `id`). */
  menu: string;
  slug: string;
  text: string;
}

const short = keptRead.text(200);

function readDraft(v: unknown): RenameDraft | undefined {
  if (!isRecord(v)) return undefined;
  const menu = short(v.menu);
  const slug = short(v.slug);
  const text = short(v.text);
  return menu === undefined || slug === undefined || text === undefined ? undefined : { menu, slug, text };
}

const [draft, setDraft] = keptSignal<RenameDraft | null>("frame.workspace.rename", null, readDraft, { draft: true });

/** The draft left in the menu `menu`; null when none was. */
export function renameDraftOf(menu: string | undefined): RenameDraft | null {
  const d = draft();
  return menu !== undefined && d?.menu === menu ? d : null;
}

/** Keeps `text`, typed for `slug` from `menu`: the name it has now (`current`) removes the draft. */
export function keepRenameDraft(menu: string | undefined, slug: string, text: string, current: string): void {
  if (menu === undefined) return;
  if (text === current || short(text) === undefined) clearRenameDraft(menu);
  else setDraft({ menu, slug, text });
}

/** Saved or cancelled in the menu `menu`: its draft goes at once. */
export function clearRenameDraft(menu: string | undefined): void {
  if (renameDraftOf(menu) !== null) setDraft(null);
}
