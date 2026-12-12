// The right-click menus of Settings' rows (ui/lib/contextMenu.ts): each holds the row's own
// buttons, as they stand (greyed where the button is), then copies. Built from plain facts, so the
// tests read them; the rows declare them with `contextMenu`. Text in one place, by key: the shell
// has no i18n layer yet (wiki: UI component guidelines › 1, "How the shell does it").

import { fill } from "../../state/catalog";
import { secx } from "../../state/secretStrings";
import { SEPARATOR, type MenuEntry } from "../lib/contextMenu";
import { copyText } from "../lib/textMenu";

const EN = {
  "provider.detect": "Detect again",
  "provider.makeDefault": "Make default",
  "shortcut.change": "Change…",
  "shortcut.reset": "Reset",
  "shortcut.copyId": "Copy command id",
  "setting.reset": "Reset to default",
  "setting.copyKey": "Copy key",
  "secret.copyRef": "Copy reference",
  "secret.openSettings": "Open {plugin}'s settings",
  "plugin.open": "Open",
  "plugin.page": "Open store page",
  "plugin.settings": "Open settings",
  "plugin.reload": "Reload",
  "plugin.add": "Add to {workspace}…",
  "plugin.remove": "Remove…",
  "plugin.copyId": "Copy plugin id",
} as const;

export type SettingsMenuKey = keyof typeof EN;

/** `entries` when `on`, else none: a group that only some rows have. */
const when = (on: boolean, ...entries: MenuEntry[]): MenuEntry[] => (on ? entries : []);

export function smt(key: SettingsMenuKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}

/** A provider row: Detect again (the page's Detect), and Make default where the row offers it. */
export function providerEntries(
  f: { busy: boolean; forced: boolean; offersDefault: boolean },
  ops: { detect: () => void; makeDefault: () => void },
): MenuEntry[] {
  return [
    ...when(f.offersDefault, { id: "provider.make-default", label: smt("provider.makeDefault"), disabled: f.busy || f.forced, run: ops.makeDefault }, SEPARATOR),
    { id: "provider.detect", label: smt("provider.detect"), icon: "refresh-cw", disabled: f.busy, run: ops.detect },
  ];
}

/** A shortcut row: Change… (as a press on its keys), Reset when yours | Copy command id. */
export function shortcutEntries(
  f: { id: string; locked: boolean; yours: boolean; busy: boolean },
  ops: { change: () => void; reset: () => void },
): MenuEntry[] {
  return [
    ...when(!f.locked, { id: "shortcut.change", label: smt("shortcut.change"), icon: "keyboard", disabled: f.busy, run: ops.change }),
    ...when(!f.locked && f.yours, { id: "shortcut.reset", label: smt("shortcut.reset"), icon: "rotate-ccw", disabled: f.busy, run: ops.reset }),
    SEPARATOR,
    { id: "shortcut.copy-id", label: smt("shortcut.copyId"), icon: "copy", run: () => { void copyText(f.id); } },
  ];
}

/** Any plugin setting's row: Reset to default when the file overrides it | Copy key. */
export function settingEntries(f: { key: string; overridden: boolean; disabled: boolean }, reset: () => void): MenuEntry[] {
  return [
    ...when(f.overridden, { id: "setting.reset", label: smt("setting.reset"), icon: "rotate-ccw", disabled: f.disabled, run: reset }),
    SEPARATOR,
    { id: "setting.copy-key", label: smt("setting.copyKey"), icon: "copy", run: () => { void copyText(f.key); } },
  ];
}

/** A secret setting's facts, for its menu; `shown` whether its value is on the page now. */
interface SecretSettingFacts { reference: string; locked: boolean; isSet: boolean; busy: boolean; known: boolean | null; editing: boolean; shown?: boolean }
/** Its buttons' actions; Show and Hide where the row offers them. */
interface SecretSettingOps { unlock: () => void; open: () => void; clear: () => void; show?: () => void; hide?: () => void }

/** Show, or Hide while the value is shown, when the row offers them and the value is set. */
function revealEntries(f: SecretSettingFacts, ops: SecretSettingOps): MenuEntry[] {
  if (!f.isSet) return [];
  if (f.shown === true && ops.hide) return [{ id: "secret.hide", label: secx("setting.hide"), icon: "eye-off", run: ops.hide }];
  if (ops.show) return [{ id: "secret.show", label: secx("setting.show"), icon: "eye", disabled: f.busy || f.known === false, run: ops.show }];
  return [];
}

/** The row's own buttons: Unlock… when locked, none while editing, else Show, Set… / Replace… and Clear. */
function secretOwnEntries(f: SecretSettingFacts, ops: SecretSettingOps): MenuEntry[] {
  if (f.locked) return [{ id: "secret.unlock", label: secx("setting.unlock"), icon: "lock", run: ops.unlock }];
  if (f.editing) return [];
  return [
    ...revealEntries(f, ops),
    { id: f.isSet ? "secret.replace" : "secret.set", label: secx(f.isSet ? "setting.replace" : "setting.setButton"), icon: "pencil", disabled: f.busy || f.known === false, run: ops.open },
    ...when(f.isSet, { id: "secret.clear", label: secx("setting.clear"), icon: "trash-2", danger: true, disabled: f.busy, run: ops.clear }),
  ];
}

/** A secret setting's row, as its buttons: Unlock…, or Show / Hide, Set… / Replace…, Clear | Copy reference. */
export function secretSettingEntries(f: SecretSettingFacts, ops: SecretSettingOps): MenuEntry[] {
  return [...secretOwnEntries(f, ops), SEPARATOR, { id: "secret.copy-ref", label: smt("secret.copyRef"), icon: "copy", run: () => { void copyText(f.reference); } }];
}

/** The store card: Unlock… or Lock now, as its button. */
export function storeEntries(state: string, busy: boolean, ops: { unlock: () => void; lock: () => void }): MenuEntry[] {
  if (state === "locked") return [{ id: "store.unlock", label: secx("store.unlock"), icon: "lock", run: ops.unlock }];
  if (state === "open" || state === "novault-open") return [{ id: "store.lock", label: secx("store.lockNow"), icon: "lock", disabled: busy, run: ops.lock }];
  return [];
}

/** A secret kept, on Settings › Secrets: Open its plugin's settings | Copy reference. */
export function keptSecretEntries(f: { reference: string; pluginName: string }, openSettings: () => void): MenuEntry[] {
  return [
    { id: "secret.open-settings", label: smt("secret.openSettings", { plugin: f.pluginName }), icon: "settings", run: openSettings },
    SEPARATOR,
    { id: "secret.copy-ref", label: smt("secret.copyRef"), icon: "copy", run: () => { void copyText(f.reference); } },
  ];
}

/** A Marketplace card, as its buttons: Open, Open store page | Open settings, Reload | Add… / Remove… | Copy plugin id. */
export function pluginCardEntries(
  f: { id: string; added: boolean; refused: boolean; hasTab: boolean; removeBlocked: boolean; reloading: boolean; workspaceName: string },
  ops: { open: () => void; page: () => void; settings: () => void; reload: () => void; change: () => void },
): MenuEntry[] {
  const live = f.added && !f.refused;
  return [
    ...when(live && f.hasTab, { id: "plugin.open", label: smt("plugin.open"), icon: "arrow-right", run: ops.open }),
    { id: "plugin.page", label: smt("plugin.page"), icon: "package", run: ops.page },
    SEPARATOR,
    ...when(live, { id: "plugin.settings", label: smt("plugin.settings"), icon: "settings", run: ops.settings }),
    ...when(live, { id: "plugin.reload", label: smt("plugin.reload"), icon: "refresh-cw", disabled: f.reloading, run: ops.reload }),
    SEPARATOR,
    ...when(!f.refused && f.added, { id: "plugin.remove", label: smt("plugin.remove"), icon: "trash-2", danger: true, disabled: f.removeBlocked, run: ops.change }),
    ...when(!f.refused && !f.added, { id: "plugin.add", label: smt("plugin.add", { workspace: f.workspaceName }), icon: "plus", run: ops.change }),
    SEPARATOR,
    { id: "plugin.copy-id", label: smt("plugin.copyId"), icon: "copy", run: () => { void copyText(f.id); } },
  ];
}
