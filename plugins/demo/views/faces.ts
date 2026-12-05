// The faces of the dice, which another plugin lends. The backend asks dice-faces for them through
// the slot `demo.face` (backend/src/faces.rs) and puts them on each roll as `faces`; this file only
// draws what it was given. A roll with no faces (dice-faces off or failing, or a roll made before
// faces existed) is drawn with plain numbers, and `facesWhy` says why when the backend knows.

import type { Roll } from "../shared/types.ts";
import type { Strings } from "./strings.ts";

/** The face of die `i`, when dice-faces gave one and it is text. */
function faceOf(roll: Roll, i: number): string | undefined {
  const face = Array.isArray(roll.faces) ? roll.faces[i] : undefined;
  return typeof face === "string" && face !== "" ? face : undefined;
}

/** A die as the person reads it: its face beside its number, its number alone without a face. */
export function dieText(s: Strings, roll: Roll, i: number): string {
  const n = s.count(roll.rolls[i] ?? 0);
  const face = faceOf(roll, i);
  return face ? `${face} ${n}` : n;
}

/** All the dice of a roll, `⚀ 1 + ⚅ 6`. */
export function diceText(s: Strings, roll: Roll): string {
  return roll.rolls.map((_, i) => dieText(s, roll, i)).join(" + ");
}

/** Why a roll shows plain numbers, in the view's words; `null` when nothing is to be said. */
export function whyPlain(s: Strings, roll: Roll): string | null {
  return typeof roll.facesWhy === "string" && roll.facesWhy !== "" ? s.t("facesWhy", { reason: roll.facesWhy }) : null;
}
