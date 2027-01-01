// What a workspace (or a plugin's `ui-avatar`) wears (logo mockup, chat-o.html, "Avatars"): its initial
// on a pale tile in one of five colourings, picked from its id, so it has a look from the moment it
// exists and keeps it. An agent's look is agentLook.ts's, from its role and field; it takes ROLE_ICONS.
// A workspace may instead wear a tangram figure chosen in Settings › This workspace (avatarChoice.ts):
// the figures and faceOf stay for that. Nothing is stored: every screen works it out again.
// Pure (no Solid, no DOM), so it can be tested. The drawing is Avatar.tsx's.

/** The figures, in the loader's order (tangramFigures.ts FIGURES): the hash's index into it. */
export const AVATAR_FIGURES = ["cat", "duck", "arrow", "fish", "heart", "swan", "house", "fox"] as const;

/** The figures a workspace may choose: the hash's, then Papote's square (the app icon), chosen only. */
export const AVATAR_FIGURE_CHOICES = [...AVATAR_FIGURES, "square"] as const;
export type AvatarFigure = (typeof AVATAR_FIGURE_CHOICES)[number];

/** The colourings anyone may get from the hash. Papote's own is not among them. */
export const AVATAR_COLOURINGS = ["fig", "lagoon", "sage", "iris", "honey"] as const;

/** The colourings a workspace may choose: the hash's, then Papote's (the app icon's), chosen only. */
export const AVATAR_COLOURING_CHOICES = [...AVATAR_COLOURINGS, "papote"] as const;
export type AvatarColouring = (typeof AVATAR_COLOURING_CHOICES)[number];

/** A face: a tangram figure in a colouring (a workspace's chosen avatar, or the configurator's start). */
export interface Face {
  readonly figure: AvatarFigure;
  readonly colouring: AvatarColouring;
}

const encoder = new TextEncoder();

/** FNV-1a, 32 bits, of the text's UTF-8 bytes, as an unsigned integer. */
export function fnv1a32(text: string): number {
  let hash = 0x811c9dc5;
  for (const byte of encoder.encode(text)) {
    hash ^= byte;
    hash = Math.imul(hash, 0x01000193);
  }
  return hash >>> 0;
}

/** The face an id picks: figure = h mod 8, colouring = ⌊h / 8⌋ mod 5. */
export function faceOf(id: string): Face {
  const h = fnv1a32(id);
  return {
    figure: AVATAR_FIGURES[h % AVATAR_FIGURES.length] ?? "cat",
    colouring: AVATAR_COLOURINGS[Math.floor(h / AVATAR_FIGURES.length) % AVATAR_COLOURINGS.length] ?? "fig",
  };
}

/**
 * A workspace's face, from its slug: the slug is set once, from the first name, and a rename
 * changes only the name (crates' workspace store), so it is the stable id the shell has.
 */
export function workspaceFace(slug: string): Face {
  return faceOf(slug);
}

/**
 * The colouring an id picks (a workspace's slug, a `ui-avatar`'s name): the face's, so a workspace keeps
 * the colours it wore when its fallback was a figure. Two ids may share one; nobody avoids it.
 */
export function colouringOf(id: string): AvatarColouring {
  return faceOf(id).colouring;
}

/**
 * The Lucide icon of each agent role, whatever plugin lends it (agentLook.ts finds an agent's role).
 * The engineer wears a hard hat: a wrench and the writer's pencil are both thin diagonals, alike at 24 px.
 */
export const ROLE_ICONS: Readonly<Record<string, string>> = {
  writer: "pencil",
  tester: "flask-conical",
  reviewer: "eye",
  debugger: "bug",
  designer: "palette",
  investigator: "shield",
  engineer: "hard-hat",
};

/** The icon of an agent with no known role. */
export const AGENT_ICON = "bot";

/**
 * The icon a plugin's `ui-avatar` bubble (NameAvatar) wears for `plugin.role` (or `role`) instead of
 * a letter: its role's (the last dotted part only), else `bot`. Agents themselves are agentLook.ts's.
 * Own keys only: a name such as `toString` must not reach Object's methods.
 */
export function agentIconOf(name: string): string {
  const role = name.slice(name.lastIndexOf(".") + 1).toLowerCase();
  return Object.hasOwn(ROLE_ICONS, role) ? ROLE_ICONS[role] ?? AGENT_ICON : AGENT_ICON;
}

/**
 * The letter a tile shows: the first letter or digit of the name's last dotted part (`plugin-dev.writer`
 * → W, `diet-planner` → D), upper-cased; `?` when it has none.
 */
export function initialOf(name: string): string {
  const last = name.slice(name.lastIndexOf(".") + 1);
  const found = /[\p{L}\p{N}]/u.exec(last) ?? /[\p{L}\p{N}]/u.exec(name);
  return found ? found[0].toLocaleUpperCase() : "?";
}
