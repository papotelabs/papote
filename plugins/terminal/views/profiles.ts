// The custom profiles dialog of the Terminal tab (wiki: Terminal plugin, Profiles; build step 19b;
// the mockup's settings page, its custom profile list and its editor `#dlg`). The + menu's
// **Custom profiles…** opens it on the list: each profile with Edit and Remove, and **Add a custom
// profile**. Edit and Add turn it into the editor (Name, Program, Arguments, Start in, Environment
// additions, Icon), checked with the core's limits before Save; Save and Cancel go back to the
// list. One dialog, its content drawn anew at each change, dropped when closed.
//
// The person's only: these handlers are the tab's, and an agent never sees a custom profile.

import { announce, call, el, insert, remove, send, setText, text, type ElementNode } from "@papote/plugin/view";
import { ICONS, LIMITS, commandLine, customProfilesOf, draftOf, profileOf, type CustomProfile, type Draft } from "./custom.ts";
import { reasonOf } from "./model.ts";
import type { Key, Strings } from "./strings.ts";

export class ProfilesDialog {
  /** Where the dialog goes while open; empty while shut. */
  readonly node = el("ui-stack", {}, []);
  private open = false;
  private busy = false;
  private profiles: CustomProfile[] = [];
  private readonly words: Strings;
  private readonly changed: () => void;

  /** `changed`: a profile was saved or removed, so the + menu reads the profiles again. */
  constructor(words: Strings, changed: () => void) {
    this.words = words;
    this.changed = changed;
  }

  /** Opens on the list, read anew; a failure shows in the list's error line. */
  async show(): Promise<void> {
    let why = "";
    try {
      const list = customProfilesOf(await call("custom_profiles", {}));
      if (list === null) why = this.words.t("failed.customList", { reason: this.words.t("otherAnswer") });
      else this.profiles = list;
    } catch (e) {
      why = this.words.t("failed.customList", { reason: reasonOf(e) });
    }
    this.list(why);
  }

  close(): void {
    if (!this.open) return;
    this.open = false;
    send(remove(this.node, 0));
  }

  /** Puts `dialog` in place of the one shown. */
  private draw(dialog: ElementNode<"ui-dialog">): void {
    send(...(this.open ? [remove(this.node, 0)] : []), insert(this.node, 0, dialog));
    this.open = true;
  }

  /** The list: each profile's name, its command line and folder, Edit and Remove; then Add. */
  private list(error = ""): void {
    const w = this.words;
    const rows = this.profiles.map((p) => {
      const line = commandLine(p);
      // `between`: the text at the start, Edit and Remove at the row's end; the library has no
      // truncation prop, so a long command line wraps in its own column and the buttons stay.
      return el("ui-row", { gap: 2, align: "center", justify: "between" }, [
        el("ui-stack", { gap: 0 }, [
          el("ui-text", { emphasis: "high" }, [p.name]),
          el("ui-text", { size: "small", tone: "neutral" }, [p.cwd === null ? line : w.t("custom.in", { command: line, folder: p.cwd })]),
        ]),
        el("ui-row", { gap: 1, justify: "end" }, [
          el("ui-button", { size: "small", emphasis: "low", icon: "pencil", label: w.t("custom.editLabel", { name: p.name }) }, [w.t("custom.edit")], { press: () => { this.editor(p); } }),
          el("ui-button", { size: "small", emphasis: "low", label: w.t("custom.removeLabel", { name: p.name }) }, [w.t("custom.remove")], { press: () => { void this.drop(p); } }),
        ]),
      ]);
    });
    const body = rows.length > 0 ? rows : [el("ui-text", { tone: "neutral" }, [w.t("custom.none")])];
    const add = el("ui-button", { size: "small", icon: "plus" }, [w.t("custom.add")], { press: () => { this.editor(null); } });
    this.draw(el("ui-dialog", { open: true, title: w.t("custom.title"), size: "regular" }, [
      el("ui-stack", { gap: 3 }, [
        el("ui-text", { size: "small", tone: "neutral" }, [w.t("custom.intro")]),
        el("ui-stack", { gap: 2 }, body),
        el("ui-row", {}, [add]),
        el("ui-text", { tone: "danger", size: "small" }, [error]),
        el("ui-row", { gap: 2, justify: "end" }, [el("ui-button", { tone: "primary" }, [w.t("custom.done")], { press: () => { this.close(); } })]),
      ]),
    ], { close: () => { this.close(); } }));
  }

  /** The editor of `profile`, or of a new one; Cancel and Escape go back to the list. */
  private editor(profile: CustomProfile | null): void {
    const w = this.words;
    const draft: Draft = draftOf(profile);
    const error = text("");
    const back = () => { this.list(); };
    const field = (key: "name" | "program" | "args" | "cwd", label: Key, extra: { placeholder?: string; maxLength?: number; autoFocus?: boolean } = {}) =>
      el("ui-text-field", { label: w.t(label), value: draft[key], ...extra }, [], { input: (p) => { draft[key] = p.value; }, submit: () => { void save(); } });
    const save = async () => {
      if (this.busy) return;
      const checked = profileOf(draft, profile?.id ?? "");
      if ("problem" in checked) return void send(setText(error, w.t(checked.problem.key, checked.problem.vars)));
      this.busy = true;
      try {
        const answer = await call("save_profile", { profile: checked.profile });
        const list = customProfilesOf(answer);
        if (list !== null) this.profiles = list;
        announce(w.t("custom.saved", { name: checked.profile.name }));
        this.changed();
        this.list();
      } catch (e) {
        send(setText(error, w.t("failed.customSave", { reason: reasonOf(e) })));
      } finally {
        this.busy = false;
      }
    };
    // An icon the list does not offer (a file edited by hand) stays choosable.
    const icons: string[] = (ICONS as readonly string[]).includes(draft.icon) ? [...ICONS] : [draft.icon, ...ICONS];
    const options = icons.map((i) => ({ value: i, label: (ICONS as readonly string[]).includes(i) ? w.t(`icon.${i}` as Key) : i }));
    this.draw(el("ui-dialog", { open: true, title: w.t("custom.editor"), size: "regular" }, [
      el("ui-stack", { gap: 3 }, [
        field("name", "custom.name", { maxLength: LIMITS.name, autoFocus: true }),
        field("program", "custom.program", { placeholder: w.t("custom.programHint") }),
        field("args", "custom.args", { placeholder: w.t("custom.argsHint") }),
        field("cwd", "custom.cwd", { placeholder: w.t("custom.cwdHint") }),
        el("ui-text-area", { label: w.t("custom.env"), value: draft.env, rows: 3 }, [], { input: (p) => { draft.env = p.value; } }),
        el("ui-select", { label: w.t("custom.icon"), value: draft.icon, options }, [], { change: (p) => { draft.icon = p.value; } }),
        el("ui-text", { size: "small", tone: "neutral" }, [w.t("custom.note")]),
        el("ui-text", { tone: "danger", size: "small" }, [error]),
        el("ui-row", { gap: 2, justify: "end" }, [
          el("ui-button", { emphasis: "low" }, [w.t("cancel")], { press: back }),
          el("ui-button", { tone: "primary" }, [w.t("save")], { press: () => { void save(); } }),
        ]),
      ]),
    ], { close: back }));
  }

  /** Removes `profile` at once; a session already started from it runs on. */
  private async drop(profile: CustomProfile): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      const list = customProfilesOf(await call("remove_profile", { id: profile.id }));
      this.profiles = list ?? this.profiles.filter((p) => p.id !== profile.id);
      announce(this.words.t("custom.removed", { name: profile.name }));
      this.changed();
      this.list();
    } catch (e) {
      this.list(this.words.t("failed.customRemove", { name: profile.name, reason: reasonOf(e) }));
    } finally {
      this.busy = false;
    }
  }
}
