// Back and Forward through the places visited in the Files tab (Alt Left, Alt Right, the mouse's back
// and forward buttons): a list of places, across files, and where the person is in it. A place is
// recorded when the person jumps (a definition, a reference, a symbol, a search result, a file
// opened), when the file shown changes, and when the cursor moves far inside a file. A short move
// only updates the place the person is at, so Back returns to where they were, not to a stale line.
// Pure: no worker.

/** A place: a file, a line (1-based) and a column (0-based). */
export interface Place {
  path: string;
  line: number;
  col: number;
}

/** A cursor move of at least this many lines is a jump of its own. */
export const BIG_JUMP_LINES = 20;
/** The places kept; the oldest go first. */
export const MAX_PLACES = 100;

/** The trail as the view's kept state holds it (views/kept.ts): the root it was walked in, the places, where the person is. */
export interface Trail {
  root: string;
  places: Place[];
  at: number;
}

/** The places kept across the view's restarts, at most: the newest. */
export const KEPT_PLACES = 50;

const isPlace = (v: unknown): v is Place => {
  const p = v as Partial<Place> | null;
  return typeof p === "object" && p !== null && typeof p.path === "string" && p.path !== "" && Number.isInteger(p.line) && Number.isInteger(p.col) && (p.line ?? 0) >= 1 && (p.col ?? -1) >= 0;
};

/** A trail as kept, or undefined for anything else; where the person is stays within its places. */
export function readTrail(v: unknown): Trail | undefined {
  const t = v as Partial<Trail> | null;
  if (typeof t !== "object" || t === null || typeof t.root !== "string" || !Array.isArray(t.places)) return undefined;
  const places = t.places.filter(isPlace).slice(-KEPT_PLACES).map((p) => ({ path: p.path, line: p.line, col: p.col }));
  if (places.length === 0) return undefined;
  const at = Number.isInteger(t.at) ? Math.min(places.length - 1, Math.max(0, t.at ?? 0)) : places.length - 1;
  return { root: t.root, places, at };
}

export class PlaceHistory {
  private places: Place[] = [];
  private at = -1;
  private readonly changed: () => void;

  /** `changed` is told after each change of the places or of where the person is (the tab keeps them). */
  constructor(changed: () => void = () => undefined) {
    this.changed = changed;
  }

  /** The places kept (`readTrail`): the newest {@link KEPT_PLACES} of them, with where the person is. */
  kept(root: string): Trail | null {
    if (this.places.length === 0) return null;
    const cut = Math.max(0, this.places.length - KEPT_PLACES);
    return { root, places: this.places.slice(cut), at: Math.max(0, this.at - cut) };
  }

  /** Brings back a kept trail, in place of what the list holds. */
  restore(trail: Trail): void {
    this.places = trail.places.map((p) => ({ ...p }));
    this.at = trail.at;
  }

  /** The place the person is at, or null before any. */
  get current(): Place | null {
    return this.places[this.at] ?? null;
  }

  get canBack(): boolean {
    return this.at > 0;
  }

  get canForward(): boolean {
    return this.at >= 0 && this.at < this.places.length - 1;
  }

  /** The places, oldest first (for tests). */
  get all(): readonly Place[] {
    return this.places;
  }

  /** Where the person is in the list (for tests). */
  get index(): number {
    return this.at;
  }

  /**
   * The person is going to `to`: the place they leave stays as it was last seen, and `to` follows
   * it, the places that were forward gone. A jump to the place already there records nothing.
   */
  jump(to: Place): void {
    const now = this.current;
    if (now && now.path === to.path && now.line === to.line && now.col === to.col) return;
    this.places = [...this.places.slice(0, this.at + 1), { ...to }].slice(-MAX_PLACES);
    this.at = this.places.length - 1;
    this.changed();
  }

  /**
   * The file shown is `path` (opened, a tab picked): recorded as a place at its top, unless it is
   * the file of the place the person is at (a jump already named it, or this is Back or Forward arriving).
   */
  visit(path: string): void {
    if (this.current?.path === path) return;
    this.jump({ path, line: 1, col: 0 });
  }

  /**
   * The cursor of `path` is at `line` and `col`. Inside the place's file a short move updates the
   * place; a move of `BIG_JUMP_LINES` or more is a jump. The cursor of another file than the place's
   * is ignored (that file is not the one the person is at; `visit` says when it is).
   */
  cursor(path: string, line: number, col: number): void {
    const now = this.current;
    if (!now) {
      this.jump({ path, line, col });
      return;
    }
    if (now.path !== path) return;
    if (Math.abs(line - now.line) >= BIG_JUMP_LINES) this.jump({ path, line, col });
    else {
      this.places[this.at] = { path, line, col };
      this.changed();
    }
  }

  /** One step: the place to go to, now the current one; null when there is nowhere to go. */
  move(direction: "back" | "forward"): Place | null {
    const next = this.at + (direction === "back" ? -1 : 1);
    const place = this.places[next];
    if (!place) return null;
    this.at = next;
    this.changed();
    return { ...place };
  }

  /** A file was renamed or moved: its places follow it (`to` gives a path's new name, or null when it is not concerned). */
  renamed(to: (path: string) => string | null): void {
    this.places = this.places.map((p) => ({ ...p, path: to(p.path) ?? p.path }));
    this.changed();
  }

  /** Forgets everything (the tab shows another root). */
  clear(): void {
    this.places = [];
    this.at = -1;
    this.changed();
  }
}
