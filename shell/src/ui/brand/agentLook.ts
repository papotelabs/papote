// What an agent wears, the one place that decides it (Avatar.tsx's AgentAvatar draws it): the symbol is
// its role, the colour is its field. The role is the last part of its name after a dot or a hyphen, when
// it is a known one (`rust.debugger`, `ts-engineer`, `papote-wiki-writer`), drawn as that role's Lucide
// icon; any other agent wears `bot`. The field is the plugin its name points to: the part before the dot
// (`wiki.writer`), or for a workspace agent a hyphen-separated part equal to a plugin of the workspace
// (`papote-wiki-writer`), with a few aliases (`ts-engineer` is typescript's). The agent takes that
// plugin's mark colouring (Rust's agents take sage instead: its honey is nearly the Working chip's
// yellow); no field, or a plugin with no mark, gives a neutral grey. A plugin's own agents
// (`<plugin>.<role>`) carry its mark as a badge from 32 px. The Assistant is not decided here: it wears
// Papote's "o". An agent's own file may set its `icon` and its `color` (AgentEntry's), each on its own:
// what it sets wins over the name's rule, which gives the rest; the field and the badge stay the name's.
// Pure (no Solid, no DOM), so it can be tested.

import type { AgentColor } from "@bindings/AgentColor";
import type { PluginMark } from "@bindings/PluginMark";
import { AGENT_ICON, ROLE_ICONS, type AvatarColouring } from "./avatarFace";

/** An agent's colouring: a plugin's, or the neutral grey of an agent with no known field. */
export type AgentColouring = AvatarColouring | "neutral";

/** What an agent's own file sets of its look (AgentEntry's `icon` and `color`); absent: the name's rule. */
export interface FileLook {
  readonly icon?: string | undefined;
  readonly color?: AgentColor | undefined;
}

/** What an agent wears. */
export interface AgentLook {
  /** Its file's icon, else the Lucide icon of its role, else `bot`. */
  readonly icon: string;
  /** The icon its name gives (its role's, or `bot`): what it wears when its file's `icon` cannot be drawn. */
  readonly nameIcon: string;
  readonly colouring: AgentColouring;
  /** The plugin whose field it is in, or null. */
  readonly field: string | null;
  /** The mark of the plugin it belongs to (`<plugin>.<role>`), its badge from 32 px; null for any other agent. */
  readonly badge: PluginMark | null;
}

/** The plugins an agent's name can be resolved against: the workspace snapshot's (`PluginsSnapshot.plugins`). */
export type MarkedPlugins = Readonly<Record<string, { readonly mark?: PluginMark } | null | undefined>>;

/** Names a workspace agent may use for a plugin's field. */
export const FIELD_ALIASES: Readonly<Record<string, string>> = { ts: "typescript", js: "typescript" };

/** The colouring a field's agents take instead of their plugin mark's (only the agents: the plugin's own tile keeps its mark's). */
export const FIELD_COLOURINGS: Readonly<Record<string, AvatarColouring>> = { rust: "sage" };

/** Own keys only: a name such as `toString` or `__proto__` must not reach Object's methods. */
function own<T>(table: Readonly<Record<string, T>>, key: string): T | undefined {
  return Object.hasOwn(table, key) ? table[key] : undefined;
}

/** An agent's role: the last part of its name after a dot or a hyphen, lower-cased, when it is known; else null. */
export function agentRoleOf(name: string): string | null {
  const last = (name.split(/[.-]/).pop() ?? "").toLowerCase();
  return own(ROLE_ICONS, last) === undefined ? null : last;
}

/** The plugin a part of a name stands for in `plugins`: its own id, else its alias's. */
function pluginNamed(part: string, plugins: MarkedPlugins): string | null {
  if (Object.hasOwn(plugins, part)) return part;
  const alias = own(FIELD_ALIASES, part);
  return alias !== undefined && Object.hasOwn(plugins, alias) ? alias : null;
}

/**
 * The plugin whose field an agent is in: for `<plugin>.<role>`, the part before the last dot; for a
 * workspace agent (no dot), its first hyphen-separated part that names a plugin. Null when none does,
 * or when the workspace's plugins are not known.
 */
export function agentFieldOf(name: string, plugins: MarkedPlugins | null | undefined): string | null {
  if (!plugins) return null;
  const lower = name.toLowerCase();
  const dot = lower.lastIndexOf(".");
  if (dot >= 0) return dot > 0 ? pluginNamed(lower.slice(0, dot), plugins) : null;
  for (const part of lower.split("-")) {
    const plugin = part ? pluginNamed(part, plugins) : null;
    if (plugin) return plugin;
  }
  return null;
}

/** What the agent `name` wears by its name alone in a workspace whose plugins are `plugins`. */
function nameLookOf(name: string, plugins: MarkedPlugins | null | undefined): AgentLook {
  const role = agentRoleOf(name);
  const icon = role === null ? AGENT_ICON : own(ROLE_ICONS, role) ?? AGENT_ICON;
  const field = agentFieldOf(name, plugins);
  if (field === null || !plugins) return { icon, nameIcon: icon, colouring: "neutral", field: null, badge: null };
  const mark = plugins[field]?.mark ?? null;
  const colouring = own(FIELD_COLOURINGS, field) ?? mark?.colouring ?? "neutral";
  const ownAgent = name.toLowerCase().startsWith(`${field}.`) && name.lastIndexOf(".") === field.length;
  return { icon, nameIcon: icon, colouring, field, badge: ownAgent ? mark : null };
}

/**
 * What the agent `name` wears in a workspace whose plugins are `plugins` (null: not known, so no field):
 * `file`'s icon and colour where it sets them (null: its file is not known, or sets neither), the
 * name's rule for the rest.
 */
export function agentLookOf(name: string, plugins: MarkedPlugins | null | undefined, file?: FileLook | null): AgentLook {
  const look = nameLookOf(name, plugins);
  if (!file || (file.icon === undefined && file.color === undefined)) return look;
  return { ...look, icon: file.icon ?? look.icon, colouring: file.color ?? look.colouring };
}
