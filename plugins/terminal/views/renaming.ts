// The inline rename of a strip tab (wiki: Terminal plugin, Built: rename and the tab menu; step 18
// part 1), moved out of `tab.ts`: a double-click, F2 or the menu's Rename turns the tab's label into
// a field; keeping it sends the backend's `rename` (core `terminal.rename`), Reset name sends
// `name: null`. The core's refusal shows in the error line, and the name stays.

import { announce, call, send } from "@papote/plugin/view";
import { nameOf, reasonOf, renameTo, tabLabel, type Profile, type Session } from "./model.ts";
import type { Strings } from "./strings.ts";
import type { Strip } from "./strip.ts";

/** What a rename reads of the tab and asks of it. */
export interface RenameHost {
  sessions: () => readonly Session[];
  profiles: () => readonly Profile[];
  words: () => Strings;
  strip: () => Strip;
  showError: (message: string) => void;
  refresh: () => Promise<void>;
}

export class Renaming {
  /** The session whose tab is a field. */
  private editing: string | null = null;

  private readonly host: RenameHost;

  constructor(host: RenameHost) {
    this.host = host;
  }

  private find(id: string): Session | undefined {
    return this.host.sessions().find((s) => s.id === id);
  }

  /** A double-click, F2 or the menu's Rename: the tab's label becomes a field holding the name shown. */
  start(id: string): void {
    const session = this.find(id);
    // A restored tab has no session in the core to rename (its menu hides Rename).
    if (!session || session.restored) return;
    const strip = this.host.strip();
    if (this.editing !== null && this.editing !== id) send(...strip.end(this.editing));
    this.editing = id;
    send(...strip.edit(id, nameOf(session, this.host.profiles())));
  }

  /** The field was left without a new name. */
  cancel(id: string): void {
    if (this.editing === id) this.editing = null;
    send(...this.host.strip().end(id));
  }

  /**
   * The field of `id` was kept with `typed`, or Reset name asked the automatic name (`typed` null).
   * The core's refusal shows in the error line, and the name stays.
   */
  async finish(id: string, typed: string | null): Promise<void> {
    if (this.editing === id) this.editing = null;
    const { showError } = this.host;
    const profiles = this.host.profiles(), words = this.host.words(), strip = this.host.strip();
    const session = this.find(id);
    if (!session || session.restored) return;
    const name = typed === null ? clearedName(session) : renameTo(session, typed, profiles);
    if (name === undefined) return void send(...strip.end(id));
    let answer: unknown;
    try {
      answer = await call("rename", { session: id, name });
    } catch (e) {
      send(...strip.end(id));
      showError(words.t("failed.rename", { name: nameOf(session, profiles), reason: reasonOf(e) }));
      return;
    }
    showError("");
    // The core's answer is the name now (null: the profile's), shown at once, before the listing.
    const kept = typeof answer === "object" && answer !== null && "name" in answer && typeof answer.name === "string" ? answer.name : null;
    const renamed = { ...session, name: kept };
    send(...strip.end(id, tabLabel(renamed, profiles, words)));
    announce(words.t("announce.renamed", { name: nameOf(renamed, profiles) }));
    await this.host.refresh();
  }
}

/** The name to send when no text was typed: the automatic one (`null`), or no change when it already is. */
function clearedName(session: Session): null | undefined {
  return session.name === null ? undefined : null;
}
