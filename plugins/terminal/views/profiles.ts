// The custom profiles dialog of the Terminal tab (wiki: Terminal plugin, Profiles; build step 19b;
// the mockup's settings page, its custom profile list and its editor `#dlg`). The + menu's
// **Custom profiles…** opens it on the list: each profile with Edit and Remove, and **Add a custom
// profile**. Edit and Add turn it into the editor (Name, Program, Arguments, Start in, Environment
// additions, Icon), checked with the core's limits before Save; Save and Cancel go back to the
// list. One dialog, its content drawn anew at each change, dropped when closed.
//
// Kept (`profiles.dialog`, `keptState`): the list open, or the editor with what was typed, so the
// tab shows it again after a tab switch, a reload or a restart (`restore`); never an environment
// value (custom.ts `KeptDraft`). Closed, saved or cancelled, it goes; it never saves by itself.
//
// The person's only: these handlers are the tab's, and an agent never sees a custom profile.

import { announce, call, el, fail, insert, keptState, remove, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import {
  LIMITS, commandLine, customProfilesOf, draftFromKept, draftOf, keptDraftOf, problemsOf, profileOf, readKeptDialog,
  type CustomProfile, type Draft, type Field, type KeptDialog, type Problem,
} from "./custom.ts";
import { reasonOf } from "./model.ts";
import type { Key, Strings } from "./strings.ts";

/** The icons of the shared catalogue this view has a word for; the others show their name. */
const LABELLED_ICONS = ["terminal", "square-terminal", "server", "cloud", "database", "container", "code", "git-branch", "monitor", "globe"] as const;

/** The dialog as the person left it: written 300 ms after a keystroke, removed at once when closed. */
const kept = keptState().field<KeptDialog | null>("profiles.dialog", null, readKeptDialog, { typed: true });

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

  /**
   * Shows the dialog as it was left (once the tab is drawn): the list, or the editor with what was
   * typed. A profile removed since falls back to the list; an environment row comes back with the
   * saved profile's value for its name, else empty.
   */
  async restore(): Promise<void> {
    await keptState().load();
    const was = kept.get();
    if (was === null) return;
    await this.show();
    if (was.view !== "editor") return;
    const profile = was.id === "" ? null : this.profiles.find((p) => p.id === was.id);
    if (profile !== undefined) this.editor(profile, draftFromKept(was.draft, profile));
  }

  close(): void {
    kept.clear();
    if (!this.open) return;
    this.open = false;
    send(remove(this.node, 0));
  }

  /** Puts `dialog` in place of the one shown. */
  private draw(dialog: ElementNode<"ui-dialog" | "ui-form-dialog">): void {
    send(...(this.open ? [remove(this.node, 0)] : []), insert(this.node, 0, dialog));
    this.open = true;
  }

  /** The list: each profile's name, its command line and folder, Edit and Remove; then Add. `error`: a failure to tell, in a toast. */
  private list(error = ""): void {
    const w = this.words;
    kept.set({ view: "list" });
    if (error !== "") fail(error, { id: "terminal-profiles" });
    const rows = this.profiles.map((p) => {
      const line = commandLine(p);
      // `between`: the text at the start, Edit and Remove at the row's end; a long command line is
      // cut with an ellipsis in its own column, so the buttons stay.
      return el("ui-row", { gap: 2, align: "center", justify: "between" }, [
        el("ui-stack", { gap: 0 }, [
          el("ui-text", { emphasis: "high", truncate: true }, [p.name]),
          el("ui-text", { size: "small", tone: "neutral", truncate: true }, [p.cwd === null ? line : w.t("custom.in", { command: line, folder: p.cwd })]),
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
      ]),
    ], { close: () => { this.close(); } }));
  }

  /** The editor of `profile`, or of a new one (`typed`: its fields as kept); Cancel and Escape go back to the list. */
  private editor(profile: CustomProfile | null, typed?: Draft): void {
    const w = this.words;
    const draft: Draft = typed ?? draftOf(profile);
    /** Each change is kept as a draft (never an environment value), until Save, Cancel or the close. */
    const keep = () => { kept.set({ view: "editor", id: profile?.id ?? "", draft: keptDraftOf(draft) }); };
    keep();
    // A failure of the backend: the line above the buttons. A problem of one field: that field's `error`.
    const back = () => { this.list(); };
    const errorSetters: Partial<Record<Field, (message: string | null) => MutationRecord>> = {};
    const field = (key: "name" | "program" | "args", label: Key, extra: { placeholder?: string; maxLength?: number; autoFocus?: boolean } = {}) => {
      const node = el("ui-text-field", { label: w.t(label), value: draft[key], ...extra }, [], { input: (p) => { draft[key] = p.value; keep(); }, submit: () => { void save(); } });
      errorSetters[key] = (message) => setProp(node, "error", message);
      return node;
    };
    /** Shows a problem on its field and clears the others; a field with no error of its own (the folder, whose shell-drawn field checks the path itself, and the NUL case) uses the line. */
    const showProblems = (found: Problem[]) => {
      const message = (f: string) => {
        const p = found.find((x) => x.field === f);
        return p ? w.t(p.key, p.vars) : null;
      };
      const records = Object.entries(errorSetters).map(([f, set]) => set(message(f)));
      const lines = found.filter((p) => errorSetters[p.field] === undefined).map((p) => w.t(p.key, p.vars));
      send(...records, setProp(dialog, "error", lines.length > 0 ? lines.join(" ") : null));
    };
    const save = async () => {
      if (this.busy) return;
      const found = problemsOf(draft);
      if (found.length > 0) return showProblems(found);
      const checked = profileOf(draft, profile?.id ?? "");
      if ("problem" in checked) return showProblems([checked.problem]);
      showProblems([]);
      this.busy = true;
      send(setProp(dialog, "busy", true));
      try {
        const answer = await call("save_profile", { profile: checked.profile });
        const list = customProfilesOf(answer);
        if (list !== null) this.profiles = list;
        announce(w.t("custom.saved", { name: checked.profile.name }));
        this.changed();
        this.list();
      } catch (e) {
        send(setProp(dialog, "busy", false), setProp(dialog, "error", w.t("failed.customSave", { reason: reasonOf(e) })));
      } finally {
        this.busy = false;
      }
    };
    // The folder: the shell checks a path and sends it once committed (typed and found, or chosen).
    const cwd = el("ui-path-field", { label: w.t("custom.cwd"), mode: "folder", value: draft.cwd, placeholder: w.t("custom.cwdHint") }, [], { change: (p) => { draft.cwd = p.path; keep(); } });
    const env = el(
      "ui-kv-editor",
      {
        label: w.t("custom.env"),
        entries: draft.env,
        nameLabel: w.t("custom.envName"),
        valueLabel: w.t("custom.envValue"),
        addLabel: w.t("custom.envAdd"),
        removeLabel: w.t("custom.envRemove", { name: "{name}" }),
        removeUnnamedLabel: w.t("custom.envRemoveUnnamed"),
      },
      [],
      { change: (p) => { draft.env = p.entries; keep(); } },
    );
    errorSetters.env = (message) => setProp(env, "error", message);
    // The icon is one of the shared catalogue; a name a file edited by hand holds stays choosable.
    const labels = Object.fromEntries(LABELLED_ICONS.map((name) => [name, w.t(`icon.${name}`)]));
    const icon = el("ui-icon-picker", { label: w.t("custom.icon"), value: draft.icon, labels }, [], { change: (p) => { draft.icon = p.value; keep(); } });
    errorSetters.icon = (message) => setProp(icon, "error", message);
    // The library's form dialog draws Save and Cancel, the busy state and the failure's line.
    // `showProblems` and `save` reach it only once it is on screen.
    const dialog: ElementNode<"ui-form-dialog"> = el("ui-form-dialog", { open: true, title: w.t("custom.editor"), size: "regular", submitLabel: w.t("save"), cancelLabel: w.t("cancel") }, [
      el("ui-stack", { gap: 3 }, [
        field("name", "custom.name", { maxLength: LIMITS.name, autoFocus: true }),
        field("program", "custom.program", { placeholder: w.t("custom.programHint") }),
        field("args", "custom.args", { placeholder: w.t("custom.argsHint") }),
        cwd,
        env,
        icon,
        el("ui-text", { size: "small", tone: "neutral" }, [w.t("custom.note")]),
      ]),
    ], { submit: () => { void save(); }, close: back });
    this.draw(dialog);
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
