// The avatar configurator's English (AvatarMaker.tsx, AvatarBoard.tsx), in one place until the shell
// has an i18n layer: each string by key, values through functions, nothing concatenated in a component.

import type { AvatarColouring } from "../brand/avatarFace";
import type { FigureProblem } from "../brand/avatarBoard";

export const MAKER_TEXT = {
  open: "Make your own…",
  title: "Make your own figure",
  intro: "Drag the seven pieces into a figure.",
  keys: "Or tab to a piece: the arrows move it (Shift for small steps), R and Shift+R or Q and E turn it, F flips the parallelogram.",
  board: "Board: the avatar's frame",
  pieces: ["large triangle 1", "large triangle 2", "medium triangle", "small triangle 1", "small triangle 2", "square", "parallelogram"] as const,
  selected: (piece: string) => `Selected: ${piece}`,
  noneSelected: "No piece selected: press or tab to one.",
  rotateLeft: "Turn left 45°",
  rotateRight: "Turn right 45°",
  flip: "Flip the parallelogram",
  pieceTools: "Selected piece",
  colouring: "Colouring",
  colourings: { fig: "Fig", lagoon: "Lagoon", sage: "Sage", iris: "Iris", honey: "Honey", papote: "Papote" } satisfies Record<AvatarColouring, string>,
  startFrom: "Start from a figure",
  startFromFigure: (figure: string) => `Start from ${figure}`,
  reset: "Reset",
  resetDetail: "Back to where the figure was when this opened",
  preview: "Preview at the sizes it is shown",
  overlap: (a: string, b: string) => `The ${a} and the ${b} overlap. That is allowed, but the figure may read less clearly.`,
  problem: {
    "too-big": "The figure is larger than the avatar's frame. Bring the pieces closer together, then save.",
    "out-of-range": "A piece is outside the area the avatar may use. Move it back, then save.",
  } satisfies Record<FigureProblem, string>,
  refused: (message: string) => `The avatar was not saved: ${message}`,
  cancel: "Cancel",
  save: "Save avatar",
  saving: "Saving…",
} as const;

/** A piece's accessible name, by its index in PIECES' order. */
export function pieceName(index: number): string {
  return MAKER_TEXT.pieces[index] ?? MAKER_TEXT.pieces[0];
}
