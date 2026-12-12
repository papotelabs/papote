// The presets the code editor's `menu` place offers, read from the workspace's plugins and the
// person's presets (preparedMenu.ts `presetsAt`), for its right-click items and its floating wand.

import { usePlugins, workFacts } from "../state/plugins";
import { presetsAt, type PresetItem } from "../state/preparedMenu";
import { usePresets } from "../state/preparedPresets";
import type { EditorPlace } from "./selectionPresets";

/** Reads, when called, the presets `place` offers at `context`, visible and in order. Call it in a component. */
export function usePlacePresets(place: () => EditorPlace | null): (context: Readonly<Record<string, unknown>>) => PresetItem[] {
  const workspace = () => place()?.workspace ?? null;
  const plugins = usePlugins(workspace);
  const presets = usePresets(workspace);
  return (context) => {
    const p = place();
    const at = p?.workspace ?? null;
    if (!p || at === null) return [];
    const data = plugins().data;
    return presetsAt(presets(), data, { workspace: at, place: p.place, context, file: workFacts(data).file });
  };
}
