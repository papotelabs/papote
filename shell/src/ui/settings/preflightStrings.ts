// The words of Install and restart's pre-flight dialog (UpdatePreflight.tsx), as the other
// `*Strings.ts`: the shell's English catalogue for them, values put in by name (state/catalog.ts).
// Workspace names and versions are shown as they are.

import { catalogue } from "../../state/catalog";

const EN = {
  title: "Install Papote {version}?",
  meta: "{workspace} · running · last change {ago}",
  unknown: "Papote cannot tell whether conversations are running in {workspaces}. If one is, installing now stops it.",
  clear: "No conversation is running now.",
  wait: "Install when they finish",
  waitNote: "Papote waits for {whom}, then installs.",
  now: "Install now",
  nowNote: "They stop; you can resume them.",
  nowNoteClear: "Papote closes, installs and reopens.",
  cancel: "Cancel",
} as const;

/** The text of `key`, with `{name}` put in from `values`. */
export const pf = catalogue(EN).t;
