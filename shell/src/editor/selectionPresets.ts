// The code editor's `menu` place (wiki: Prepared conversations › New places, `files.editor-selection`):
// the presets it offers at the selection's facts, and their right-click items, which come after the
// editor's own (proposal, Undo … Select all, Find, Replace) under a line, then Configure…, as the
// mockup prepared-conversations-files draws them. EditorSurface.tsx declares them; SelectionWand.tsx
// is the wand under the selection; placePresets.ts reads the presets. Pure: tested without a page.

import { normalizePlace } from "../plugins/contributions";
import { needsOf, type PresetItem } from "../state/preparedMenu";
import { pst } from "../state/preparedSettingsStrings";
import { SEPARATOR, type MenuEntry } from "../ui/lib/contextMenu";

/** Where the editor stands as a place: from the node's `menu` prop and the view's plugin. */
export interface EditorPlace {
  /** None (Home's No workspace): no presets. */
  workspace: string | null;
  /** The place, as `normalizePlace` writes it. */
  place: string;
  /** The plugin whose view holds the editor: its `when` and the menu's order. */
  owner: string;
}

/** The node's `menu` prop as a place; null when it names none. */
export function editorPlaceOf(menu: unknown, workspace: string | null, plugin: string): EditorPlace | null {
  if (typeof menu !== "string" || menu.trim() === "") return null;
  return { workspace, place: normalizePlace(plugin, menu.trim()), owner: plugin };
}

/**
 * The presets' right-click items: a line, one item per preset (greyed with "needs …" when the place
 * lacks a fact), then Configure…; nothing when the place offers none.
 */
export function presetEntries(items: readonly PresetItem[], pick: (item: PresetItem) => void, configure: () => void): MenuEntry[] {
  if (items.length === 0) return [];
  return [
    SEPARATOR,
    ...items.map((item): MenuEntry => ({
      id: item.id,
      label: item.preset.title,
      icon: item.icon,
      detail: needsOf(item),
      disabled: item.missing.length > 0,
      run: () => { pick(item); },
    })),
    { id: "prepared.configure", label: pst("configure"), icon: "settings", run: configure },
  ];
}
