// An avatar's classes (Avatar.tsx): a tinted tile, rounded square for a workspace, a bubble (round,
// its bottom-left corner squared off as the tail) for an agent, at one of a few sizes. An initial's
// tile takes the pale colourings (chat-o.html's k-* classes: --av-<colouring>-soft and -initial); a
// chosen tangram figure keeps the stronger ones (--av-<colouring>-tile, -pair, -pieces), as do a
// plugin's mark tile (PluginLogo.tsx) and an agent's bubble, role icon and badge (an agent with no
// field: a neutral grey of the theme's own tokens). The tokens are base.css's and theme.css's, so
// light and dark switch at run time.

import { cx } from "../lib/native";
import type { AvatarColouring } from "./avatarFace";
import type { AgentColouring } from "./agentLook";

export type AvatarSize = 16 | 20 | 24 | 28 | 32 | 40 | 64;

const TILE = "inline-grid flex-none place-items-center overflow-hidden bg-(--av-tile)";

/**
 * The tile's shape: the mockup's 28 % rounded square for a workspace, a bubble for an agent. Only the
 * workspace's stretches its drawing to the tile: an agent's role icon keeps its own size (AGENT_ROLE_ICON).
 */
export const AVATAR_SHAPE = {
  workspace: cx(TILE, "rounded-[28%] [&>svg]:block [&>svg]:inline-full [&>svg]:block-full"),
  agent: cx(TILE, "rounded-[50%_50%_50%_14%]"),
} as const;

/** The mockup's px sizes, in rem so the avatar follows the text size. */
export const AVATAR_SIZE: Record<AvatarSize, string> = {
  16: "inline-[1rem] block-[1rem]",
  20: "inline-[1.25rem] block-[1.25rem]",
  24: "inline-[1.5rem] block-[1.5rem]",
  28: "inline-[1.75rem] block-[1.75rem]",
  32: "inline-[2rem] block-[2rem]",
  40: "inline-[2.5rem] block-[2.5rem]",
  64: "inline-[4rem] block-[4rem]",
};

/** An initial: rounded, bold, half the tile's height (the mockup's .ci-av). */
export const AVATAR_INITIAL =
  "text-(--av-initial) font-bold leading-none tracking-normal normal-case select-none font-rounded";
/** The initial itself: CSS generated content from `data-initial`, so it is no text of the page (Avatar.tsx). */
export const AVATAR_LETTER = "before:content-[attr(data-initial)]";
export const AVATAR_INITIAL_SIZE: Record<AvatarSize, string> = {
  16: "text-[0.5rem]",
  20: "text-[0.625rem]",
  24: "text-[0.75rem]",
  28: "text-[0.875rem]",
  32: "text-[1rem]",
  40: "text-[1.25rem]",
  64: "text-[2rem]",
};

/** Each colouring's pale tile and the initial's ink, every class written whole. */
export const AVATAR_SOFT: Record<AvatarColouring, string> = {
  fig: "[--av-tile:var(--av-fig-soft)] [--av-initial:var(--av-fig-initial)]",
  lagoon: "[--av-tile:var(--av-lagoon-soft)] [--av-initial:var(--av-lagoon-initial)]",
  sage: "[--av-tile:var(--av-sage-soft)] [--av-initial:var(--av-sage-initial)]",
  iris: "[--av-tile:var(--av-iris-soft)] [--av-initial:var(--av-iris-initial)]",
  honey: "[--av-tile:var(--av-honey-soft)] [--av-initial:var(--av-honey-initial)]",
  papote: "[--av-tile:var(--av-papote-soft)] [--av-initial:var(--av-papote-initial)]",
};

/** The Assistant's: Papote's bubble "o" alone, no tile, in the logo's tangerine. */
export const AVATAR_ASSISTANT = "inline-block flex-none [&>svg]:block [&>svg]:inline-full [&>svg]:block-full";

/** An image avatar: the picture fills the tile, cropped to it (it was cut square, but a server may
 *  hold another), on the neutral surface while it loads. */
export const AVATAR_IMAGE = "bg-surface-2 [&>img]:block [&>img]:inline-full [&>img]:block-full [&>img]:object-cover";

/** A plugin agent's frame from 32 px: the bubble inside it, the plugin-mark badge hanging off its bottom-right corner. */
export const AVATAR_FRAMED = "relative inline-block flex-none";
/** The bubble filling that frame. */
export const AVATAR_FRAMED_BUBBLE = cx(AVATAR_SHAPE.agent, "inline-full block-full");
/**
 * The badge (the mockup's 18 px on 40): about 45 % of the avatar, on the page ground with a ring of
 * it, so its ground tone is the page's; its ink and accent are the frame's colouring.
 */
export const AVATAR_BADGE =
  "absolute inset-be-[-10%] end-[-12.5%] inline-[45%] block-[45%] overflow-hidden rounded-full bg-(--av-tile) [--av-tile:var(--bg)] shadow-[0_0_0_1.5px_var(--bg)] [&>svg]:block [&>svg]:inline-full [&>svg]:block-full";

/** A chosen figure's tile, pair and pieces (an agent's bubble and icon too), every class written whole. */
export const AVATAR_PAINT: Record<AvatarColouring, string> = {
  fig: "[--av-tile:var(--av-fig-tile)] [--av-pair:var(--av-fig-pair)] [--av-pieces:var(--av-fig-pieces)]",
  lagoon: "[--av-tile:var(--av-lagoon-tile)] [--av-pair:var(--av-lagoon-pair)] [--av-pieces:var(--av-lagoon-pieces)]",
  sage: "[--av-tile:var(--av-sage-tile)] [--av-pair:var(--av-sage-pair)] [--av-pieces:var(--av-sage-pieces)]",
  iris: "[--av-tile:var(--av-iris-tile)] [--av-pair:var(--av-iris-pair)] [--av-pieces:var(--av-iris-pieces)]",
  honey: "[--av-tile:var(--av-honey-tile)] [--av-pair:var(--av-honey-pair)] [--av-pieces:var(--av-honey-pieces)]",
  // Its tile is the dark panel's own colour, so it gets a 1 px edge to stay a tile.
  papote: "[--av-tile:var(--av-papote-tile)] [--av-pair:var(--av-papote-pair)] [--av-pieces:var(--av-papote-pieces)] shadow-[inset_0_0_0_1px_var(--border-strong)]",
};

/** An agent's bubble: its field's strong colouring, or for no field a neutral grey (a raised ground, the second text ink). */
export const AGENT_PAINT: Record<AgentColouring, string> = {
  ...AVATAR_PAINT,
  neutral: "[--av-tile:var(--raised-2)] [--av-pair:var(--text-2)] [--av-pieces:var(--muted)]",
};

/**
 * An agent's role icon in its bubble: three quarters of it (18 px on 24), Lucide's stroke 2, in the
 * colouring's ink. Not `sico`: a list that sizes and greys its `.sico` icons must leave it alone.
 */
export const AGENT_ROLE_ICON =
  "block flex-none inline-[75%] block-[75%] fill-none stroke-current stroke-2 [stroke-linecap:round] [stroke-linejoin:round] text-(--av-pair)";
