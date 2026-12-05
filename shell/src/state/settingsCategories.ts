// Finding a Settings category by its address segment. Pure: the list itself, with its pages, is
// ui/settings/categories.ts.

/** The address segments of the categories this build has, in the left list's order. */
export const SETTINGS_CATEGORY_IDS = ["general", "this-workspace", "providers", "agents", "secrets", "marketplace", "notifications", "appearance", "keyboard-shortcuts", "prepared-conversations", "experimental"] as const;
export type SettingsCategoryId = (typeof SETTINGS_CATEGORY_IDS)[number];

/** `/settings` alone opens This workspace (wiki: URL format), though General comes first in the list. */
export const DEFAULT_CATEGORY: SettingsCategoryId = "this-workspace";

/** The category `/settings/<id>` names, `/settings` alone the default; none for an unknown id. */
export function findCategory<C extends { id: string }>(list: readonly C[], id: string | null): C | undefined {
  const wanted = id ?? DEFAULT_CATEGORY;
  return list.find((c) => c.id === wanted);
}
