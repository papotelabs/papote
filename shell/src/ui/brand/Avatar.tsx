// A workspace's or an agent's avatar (logo mockup, chat-o.html, "Avatars"): its initial (an agent: its
// role's icon, avatarFace.ts's agentIconOf) on a pale tile in one of five colourings, a bubble for an agent (round, its bottom-left corner the tail), a rounded
// square for a workspace. The Assistant, Papote's own, wears the wordmark's tangerine bubble "o"
// instead. A workspace may wear what was chosen in Settings › This workspace: a tangram figure on its
// tile (from 32 px the pieces show a thin gap in the tile's colour; below, each piece is stroked in its
// own colour so no seam shows; a figure is never drawn below 20 px), a figure made in the
// configurator, drawn the same way from its own places, or an image. Avatars never move: the motion
// belongs to the turn (TurnMark.tsx). An agent `<plugin>.<role>` of a plugin that has a `mark` in the
// workspace it is shown in (`workspace` of AgentAvatar) wears the plugin's strong colouring on its
// bubble, its role as a flat tangram glyph and, from 32 px, the plugin's mark in a round badge
// (pluginLook.ts decides; mockups plugin-avatars). Decorative: the name beside it says whose it is.

import type { AvatarPlace } from "@bindings/AvatarPlace";
import type { WorkspaceAvatar as AvatarChoice } from "@bindings/WorkspaceAvatar";
import { For, Match, Show, Switch, createMemo } from "solid-js";
import { ASSISTANT } from "../../state/pame";
import { usePlugins } from "../../state/plugins";
import { LucideIcon } from "../lib/Icon";
import { SICO_STROKE } from "../lib/look";
import { cx } from "../lib/native";
import { agentIconOf, colouringOf, initialOf, type AvatarColouring, type Face } from "./avatarFace";
import { avatarShown } from "./avatarChoice";
import {
  AVATAR_ASSISTANT, AVATAR_BADGE, AVATAR_FRAMED, AVATAR_FRAMED_BUBBLE, AVATAR_IMAGE, AVATAR_INITIAL, AVATAR_INITIAL_SIZE, AVATAR_LETTER, AVATAR_PAINT,
  AVATAR_SHAPE, AVATAR_SIZE, AVATAR_SOFT,
  type AvatarSize,
} from "./avatarLook";
import { BADGE_BOX, FULL_BOX, PluginMark, TIGHT_BOX } from "./PluginMark";
import { pluginAgentLookOf, showsBadge, type PluginAgentLook } from "./pluginLook";
import { PARALLELOGRAM } from "./avatarBoard";
import { COLOURINGS, FIGURES, PIECES, shapePoints } from "./tangramFigures";

export type { AvatarSize } from "./avatarLook";

type Kind = keyof typeof AVATAR_SHAPE;

interface Piece {
  readonly points: string;
  readonly transform: string;
  readonly pair: boolean;
}

/** What a figure tile draws: a built-in figure, or a figure made in the configurator. */
type TileFace = Face | { readonly figure: "custom"; readonly colouring: AvatarColouring; readonly places: readonly AvatarPlace[] };

/** A made figure's pieces; the parallelogram mirrored with scale(-1, 1), applied first. */
function piecesOfPlaces(places: readonly AvatarPlace[]): readonly Piece[] {
  return PIECES.map((piece, i) => {
    const p = places[i] ?? { x: 0, y: 0, angle: 0, mirrored: false };
    const mirror = p.mirrored && i === PARALLELOGRAM ? " scale(-1 1)" : "";
    return { points: shapePoints(piece.shape), transform: `translate(${p.x} ${p.y}) rotate(${p.angle})${mirror}`, pair: COLOURINGS.plumPair.has(piece.id) };
  });
}

/** A figure's pieces, worked out once per figure. */
const piecesCache = new Map<string, readonly Piece[]>();
function piecesOf(figure: Face["figure"]): readonly Piece[] {
  const known = piecesCache.get(figure);
  if (known) return known;
  const places = FIGURES[figure]?.places ?? [];
  const pieces = PIECES.map((piece, i) => {
    const [x, y, a] = places[i] ?? [0, 0, 0];
    return { points: shapePoints(piece.shape), transform: `translate(${x} ${y}) rotate(${a})`, pair: COLOURINGS.plumPair.has(piece.id) };
  });
  piecesCache.set(figure, pieces);
  return pieces;
}

/** The room round a 13-unit figure on its rounded square (the mockup's viewBox). */
const FIGURE_BOX = { box: "-1.5 -1.5 16 16", units: 16 } as const;
/** The gap between pieces where it shows, in figure units: the mockup's 0.3 of the 13-unit frame. */
const GAP = 0.3;
/** Where gaps close, each piece's own-colour stroke, about half a pixel wide, covers the seams. */
const SEAM_PX = 0.5;

/** A tangram figure on a workspace's tile: only what a workspace chose (or the configurator shows). */
function FigureTile(props: { face: TileFace; size: AvatarSize; class?: string }) {
  const pieces = createMemo(() => {
    const face = props.face;
    return face.figure === "custom" ? piecesOfPlaces(face.places) : piecesOf(face.figure);
  });
  const gapsOpen = () => props.size >= 32;
  const seam = () => (SEAM_PX * FIGURE_BOX.units) / props.size;
  const fillOf = (pair: boolean) => (pair ?"var(--av-pair)" : "var(--av-pieces)");
  return (
    <span
      class={cx(AVATAR_SHAPE.workspace, AVATAR_SIZE[props.size], AVATAR_PAINT[props.face.colouring], props.class)}
      aria-hidden="true"
      data-avatar="workspace"
      data-figure={props.face.figure}
      data-colouring={props.face.colouring}
    >
      <svg viewBox={FIGURE_BOX.box}>
        <g stroke-linejoin="round" stroke-width={gapsOpen() ? GAP : seam()}>
          <For each={pieces()}>
            {(piece) => (
              <polygon
                points={piece.points}
                transform={piece.transform}
                fill={fillOf(piece.pair)}
                stroke={gapsOpen() ? "var(--av-tile)" : fillOf(piece.pair)}
              />
            )}
          </For>
        </g>
      </svg>
    </span>
  );
}

/**
 * An initial on a pale tile, its colouring picked from `id`. The initial is drawn by CSS from
 * `data-initial`, not as a text node: a button's visible text would otherwise start with it, and
 * axe's label-content-name-mismatch reads a button named "Sample C" that shows "S Sample C" as wrong.
 */
function InitialTile(props: { id: string; name: string; kind: Kind; size: AvatarSize; class?: string }) {
  const colouring = createMemo(() => colouringOf(props.id));
  return (
    <span
      class={cx(AVATAR_SHAPE[props.kind], AVATAR_SIZE[props.size], AVATAR_SOFT[colouring()], AVATAR_INITIAL, AVATAR_INITIAL_SIZE[props.size], props.class)}
      aria-hidden="true"
      data-avatar={props.kind}
      data-colouring={colouring()}
    >
      <Show when={props.kind === "agent" ? agentIconOf(props.name) : null} fallback={<span class={AVATAR_LETTER} data-initial={initialOf(props.name)} />}>
        {(mark) => <LucideIcon name={mark()} class={cx(SICO_STROKE, "inline-[1.5em] block-[1.5em]")} />}
      </Show>
    </span>
  );
}

/**
 * A workspace's avatar: the one chosen in Settings › This workspace (`avatar`, the record's, or
 * avatarOfWorkspace's where only the slug is known), else its initial on the colouring its slug
 * picks. An image fills the same rounded tile, cropped to it.
 */
export function WorkspaceAvatar(props: { slug: string; avatar: AvatarChoice | null | undefined; size: AvatarSize; class?: string }) {
  const shown = createMemo(() => (props.avatar ? avatarShown(props.slug, props.avatar) : null));
  const image = () => { const v = shown(); return v?.kind === "image" ? v.src : null; };
  const figure = (): TileFace | null => {
    const v = shown();
    if (v?.kind === "face") return v.face;
    return v?.kind === "custom" ? { figure: "custom", colouring: v.colouring, places: v.places } : null;
  };
  return (
    <Switch fallback={<InitialTile id={props.slug} name={props.slug} kind="workspace" size={props.size} class={props.class} />}>
      <Match when={image()}>
        {(src) => (
          <span
            class={cx(AVATAR_SHAPE.workspace, AVATAR_SIZE[props.size], AVATAR_IMAGE, props.class)}
            aria-hidden="true"
            data-avatar="workspace"
            data-avatar-image=""
          >
            <img src={src()} alt="" draggable={false} />
          </span>
        )}
      </Match>
      <Match when={figure()}>{(f) => <FigureTile face={f()} size={props.size} class={props.class} />}</Match>
    </Switch>
  );
}

/** A made figure as a workspace's tile, before it is saved: the configurator's preview. */
export function CustomFigureAvatar(props: { colouring: AvatarColouring; places: readonly AvatarPlace[]; size: AvatarSize; class?: string }) {
  return <FigureTile face={{ figure: "custom", colouring: props.colouring, places: props.places }} size={props.size} class={props.class} />;
}

/** A built-in figure as a workspace's tile: the configurator's starting points. */
export function FigureAvatar(props: { face: Face; size: AvatarSize; class?: string }) {
  return <FigureTile face={props.face} size={props.size} class={props.class} />;
}

/** The Assistant's: the wordmark's bubble "o" in tangerine (the mockup's favicon drawing), no tile. */
function AssistantMark(props: { size: AvatarSize; class?: string }) {
  return (
    <span class={cx(AVATAR_ASSISTANT, AVATAR_SIZE[props.size], props.class)} aria-hidden="true" data-avatar="agent" data-colouring="papote">
      <svg viewBox="0 0 32 32">
        <circle cx="18" cy="14" r="10.5" fill="none" stroke="var(--logo-acc)" stroke-width="7" />
        <path d="M6 19 L15 27 L2.5 31 Z" fill="var(--logo-acc)" stroke="var(--logo-acc)" stroke-width="1.2" stroke-linejoin="round" />
      </svg>
    </span>
  );
}

/**
 * A plugin's agent (`<plugin>.<role>`, its plugin in the workspace and with a mark): a bubble in the
 * plugin's colouring (the strong tile colours), the role as a flat tangram glyph (the Lucide role icon
 * for a role without one), and from 32 px the plugin's mark in a round badge at the bottom-right.
 */
function PluginAgentTile(props: { name: string; size: AvatarSize; look: PluginAgentLook; class?: string }) {
  const colouring = () => props.look.mark.colouring;
  const glyph = () => (
    <Show
      when={props.look.glyph}
      fallback={
        <span class={cx(AVATAR_INITIAL, AVATAR_INITIAL_SIZE[props.size], "[--av-initial:var(--av-pair)]")}>
          <LucideIcon name={agentIconOf(props.name)} class={cx(SICO_STROKE, "inline-[1.5em] block-[1.5em]")} />
        </span>
      }
    >
      {(pieces) => <PluginMark pieces={pieces()} box={props.size <= 20 ? TIGHT_BOX : FULL_BOX} />}
    </Show>
  );
  return (
    <Show
      when={showsBadge(props.size)}
      fallback={
        <span
          class={cx(AVATAR_SHAPE.agent, AVATAR_SIZE[props.size], AVATAR_PAINT[colouring()], props.class)}
          aria-hidden="true"
          data-avatar="agent"
          data-colouring={colouring()}
          data-plugin={props.look.plugin}
        >
          {glyph()}
        </span>
      }
    >
      <span
        class={cx(AVATAR_FRAMED, AVATAR_SIZE[props.size], AVATAR_PAINT[colouring()], props.class)}
        aria-hidden="true"
        data-avatar="agent"
        data-colouring={colouring()}
        data-plugin={props.look.plugin}
      >
        <span class={AVATAR_FRAMED_BUBBLE}>{glyph()}</span>
        <span class={AVATAR_BADGE} data-avatar-badge="">
          <PluginMark pieces={props.look.mark.pieces} box={BADGE_BOX} />
        </span>
      </span>
    </Show>
  );
}

/**
 * An agent's avatar, from its name: its initial in a bubble; the Assistant's is Papote's "o". With
 * `workspace` (whose plugins are read), an agent `<plugin>.<role>` of a plugin that has a mark wears
 * that plugin's look instead (PluginAgentTile); without a workspace, a plugin or a mark, nothing changes.
 */
export function AgentAvatar(props: { name: string; size: AvatarSize; class?: string; workspace?: string | null }) {
  const plugins = usePlugins(() => props.workspace ?? null);
  const look = createMemo(() => (props.name === ASSISTANT ? null : pluginAgentLookOf(props.name, plugins().data?.plugins)));
  return (
    <Switch fallback={<InitialTile id={props.name} name={props.name} kind="agent" size={props.size} class={props.class} />}>
      <Match when={props.name === ASSISTANT}>
        <AssistantMark size={props.size} class={props.class} />
      </Match>
      <Match when={look()}>{(l) => <PluginAgentTile name={props.name} size={props.size} look={l()} class={props.class} />}</Match>
    </Switch>
  );
}

/**
 * An avatar picked from any name, for a plugin's `ui-avatar`: its initial on a colouring, never
 * Papote's "o" (only its Assistant wears it, so no view can pass for it). `circle` as an agent's
 * bubble, `square` as a workspace's.
 */
export function NameAvatar(props: { name: string; shape: "circle" | "square"; size: AvatarSize; class?: string }) {
  return <InitialTile id={props.name} name={props.name} kind={props.shape === "square" ? "workspace" : "agent"} size={props.size} class={props.class} />;
}
