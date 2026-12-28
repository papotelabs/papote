// The strip of open files above the file pane (wiki: Files plugin › The tab; the mockup's
// `.edtabs`): one `ui-tab` per open file, its icon and name (with its folder when two open files
// share a name), a dot while it has unsaved edits, a lock when read-only, a ✕, and the
// owner-named menu `files.editor-tab` on a right-click. Drawn from a TabList (tabList.ts): the
// strip says what the person did (`select`, `close`); a drag reorders it here. A text a reply was
// sent (sent.ts) has a tab too: its title, a lock, a ✕, no menu.
//
// A tab's node is kept while its file stays at its place, its props set when they change, so the
// focus stays on it; a tab that moves is drawn anew (a removed node cannot be inserted again). The
// strip itself is there only while a file is open: with none, the pane shows its "pick a file".

import { el, insert, remove, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { iconOf, nameOf } from "./address.ts";
import { isSent, sentTitle } from "./sent.ts";
import type { Strings } from "./strings.ts";
import type { TabList } from "./tabList.ts";

/** The place of the tabs' menu (the manifest's `shell.menu` entries name it). */
export const TAB_MENU = "files.editor-tab";

/** What the strip needs from the tab. */
export interface StripHooks {
  strings(): Strings;
  /** Whether `path` has unsaved edits; whether it is shown read-only. */
  dirty(path: string): boolean;
  readOnly(path: string): boolean;
  /** The person picked the tab of `path`, or asked to close it (✕, a middle click, Delete). */
  select(path: string): void;
  close(path: string): void;
  /** The strip was drawn again: its tabs, their order or their marks may have changed. */
  synced?(): void;
}

type TabProps = {
  key: string;
  label: string;
  icon: string;
  dot: boolean;
  lock: boolean;
  closable: true;
  current: boolean;
  /** The tab's menu and its facts: a file's only (a text a reply was sent, sent.ts, has none). */
  menu?: string;
  menuContext?: { path: string; dirty: boolean; others: boolean; right: boolean };
};

interface Drawn {
  path: string;
  node: ElementNode<"ui-tab">;
  props: TabProps;
}

/** Whether prop `name` is the same in `a` and `b`: the scalars by `===`, the menu context by its fields. */
function same(name: keyof TabProps, a: TabProps, b: TabProps): boolean {
  if (name !== "menuContext") return a[name] === b[name];
  const [x, y] = [a.menuContext, b.menuContext];
  if (x === undefined || y === undefined) return x === y;
  return x.path === y.path && x.dirty === y.dirty && x.others === y.others && x.right === y.right;
}

export class EditorTabs {
  /** Holds the strip while a file is open. */
  readonly node = el("ui-stack", {});
  private strip: ElementNode<"ui-tabs"> | null = null;
  private drawn: Drawn[] = [];
  private readonly tabs: TabList;
  private readonly hooks: StripHooks;

  constructor(tabs: TabList, hooks: StripHooks) {
    this.tabs = tabs;
    this.hooks = hooks;
  }

  /** Draws what changed in the list and the marks since the last call. */
  sync(): void {
    send(...this.records());
    this.hooks.synced?.();
  }

  /** The words changed: the strip's label and each tab's. */
  relabel(): void {
    const out: MutationRecord[] = this.strip ? [setProp(this.strip, "label", this.hooks.strings().t("tabsLabel"))] : [];
    send(...out, ...this.records());
  }

  /** A rename: the drawn tabs take their new paths, so their nodes stay. */
  renamed(rename: (path: string) => string): void {
    for (const d of this.drawn) d.path = rename(d.path);
  }

  private records(): MutationRecord[] {
    const want = this.tabs.paths;
    if (want.length === 0) {
      if (!this.strip) return [];
      this.strip = null;
      this.drawn = [];
      return [remove(this.node, 0)];
    }
    if (!this.strip) {
      this.drawn = want.map((p) => this.make(p));
      this.strip = el("ui-tabs", { label: this.hooks.strings().t("tabsLabel"), reorderable: true }, this.drawn.map((d) => d.node), {
        select: ({ key }) => this.hooks.select(key),
        close: ({ key }) => this.hooks.close(key),
        reorder: ({ key, to }) => {
          this.tabs.reorder(key, to);
          this.sync();
        },
      });
      return [insert(this.node, 0, this.strip)];
    }
    return this.update(this.strip, want);
  }

  /** Brings the drawn tabs to `want`: removes, inserts and sets props, keeping nodes in place. */
  private update(strip: ElementNode<"ui-tabs">, want: readonly string[]): MutationRecord[] {
    const out: MutationRecord[] = [];
    for (let i = this.drawn.length - 1; i >= 0; i--) {
      const d = this.drawn[i];
      if (d && !want.includes(d.path)) {
        out.push(remove(strip, i));
        this.drawn.splice(i, 1);
      }
    }
    want.forEach((path, i) => {
      const d = this.drawn[i];
      if (d?.path === path) {
        const next = this.propsOf(path);
        for (const name of Object.keys(next) as (keyof TabProps)[]) {
          if (!same(name, d.props, next)) out.push(setProp(d.node, name, next[name]));
        }
        d.props = next;
        return;
      }
      const old = this.drawn.findIndex((x) => x.path === path);
      if (old >= 0) {
        out.push(remove(strip, old));
        this.drawn.splice(old, 1);
      }
      const made = this.make(path);
      this.drawn.splice(i, 0, made);
      out.push(insert(strip, i, made.node));
    });
    return out;
  }

  private make(path: string): Drawn {
    const props = this.propsOf(path);
    return { path, props, node: el("ui-tab", props) };
  }

  private propsOf(path: string): TabProps {
    const s = this.hooks.strings();
    const current = path === this.tabs.current;
    // A text a reply was sent: its title, always locked, closed by its ✕ (a file's menu acts on a path).
    if (isSent(path)) return { key: path, label: sentTitle(path, s, true), icon: iconOf(path, false), dot: false, lock: true, closable: true, current };
    const folder = this.tabs.folderShown(path);
    const name = nameOf(path);
    const dirty = this.hooks.dirty(path);
    return {
      key: path,
      label: folder === null ? name : s.t("tabWithFolder", { name, folder: folder === "" ? "/" : folder }),
      icon: iconOf(path, false),
      dot: dirty,
      lock: this.hooks.readOnly(path),
      closable: true,
      current,
      menu: TAB_MENU,
      menuContext: { path, dirty, others: this.tabs.paths.length > 1, right: this.tabs.rightOf(path).length > 0 },
    };
  }
}
