// Whether a control stands in a page toolbar's one row (nav/PageHeader.tsx provides it): a select
// there shows its label inline, before its value (`Whitespace: All`), rather than above it.

import { createContext, useContext } from "solid-js";

export const ControlRowContext = createContext(false);

/** Whether the caller is drawn in a page toolbar's row; read it once, where the control is made. */
export function inControlRow(): boolean {
  return useContext(ControlRowContext);
}
