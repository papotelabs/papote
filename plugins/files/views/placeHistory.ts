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

export class PlaceHistory {
  private places: Place[] = [];
  private at = -1;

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
    else this.places[this.at] = { path, line, col };
  }

  /** One step: the place to go to, now the current one; null when there is nowhere to go. */
  move(direction: "back" | "forward"): Place | null {
    const next = this.at + (direction === "back" ? -1 : 1);
    const place = this.places[next];
    if (!place) return null;
    this.at = next;
    return { ...place };
  }

  /** A file was renamed or moved: its places follow it (`to` gives a path's new name, or null when it is not concerned). */
  renamed(to: (path: string) => string | null): void {
    this.places = this.places.map((p) => ({ ...p, path: to(p.path) ?? p.path }));
  }

  /** Forgets everything (the tab shows another root). */
  clear(): void {
    this.places = [];
    this.at = -1;
  }
}
