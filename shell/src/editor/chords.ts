// Ctrl+K chords in the code editor (Ctrl+K Ctrl+F format the selection, Ctrl+K Ctrl+0 fold all,
// Ctrl+K Ctrl+J unfold all). Ctrl+K is the shell's own key, taken in capture to open the command
// palette (KeymapHost.tsx), so a chord cannot be a CodeMirror key sequence: the shell tells this
// module when Ctrl+K was pressed in an editor (`armChord`), and offers it the next key before
// anything else sees it (`takeChord`). The palette opens as it always does; a second key that is
// one of the view's chords closes it again and runs the chord, any other key lets it be.
//
// This module is in the start-up bundle, so it holds no CodeMirror import: the editor (chordKeys.ts,
// loaded on demand) registers each of its views here by DOM element.

/** What an editor offers the shell for chords: its second keys, running one, and taking the focus. */
export interface ChordHost {
  keys: () => readonly string[];
  run: (key: string) => boolean;
  focus: () => void;
}

/** How long the second key may follow Ctrl+K, in milliseconds. */
export const CHORD_MS = 1500;

interface Pending {
  host: ChordHost;
  until: number;
}

let pending: Pending | null = null;
const hosts = new Map<HTMLElement, ChordHost>();

/** Registers the editor whose root is `dom`; the returned function unregisters it. */
export function registerChordHost(dom: HTMLElement, host: ChordHost): () => void {
  hosts.set(dom, host);
  return () => {
    if (hosts.get(dom) !== host) return;
    hosts.delete(dom);
    if (pending?.host === host) pending = null;
  };
}

/** Ctrl+K pressed with `target` focused: when it is in an editor with chords, the next key may complete one. */
export function armChord(target: Element | null, now = Date.now()): void {
  pending = null;
  const dom = target?.closest<HTMLElement>(".cm-editor");
  const host = dom ? hosts.get(dom) : undefined;
  if (host && host.keys().length > 0) pending = { host, until: now + CHORD_MS };
}

/**
 * The key after Ctrl+K (`press`, as the shell names it, tested with `same`): when it completes a
 * chord of the view that Ctrl+K was pressed in, the function that focuses the view and runs it
 * (the shell closes the palette first), else null. Whatever the key is, the chord is over.
 */
export function takeChord(press: string, same: (a: string, b: string) => boolean, now = Date.now()): (() => void) | null {
  const p = pending;
  pending = null;
  if (!p || now > p.until) return null;
  const key = p.host.keys().find((k) => same(press, k));
  if (key === undefined) return null;
  const { host } = p;
  return () => { host.focus(); host.run(key); };
}
