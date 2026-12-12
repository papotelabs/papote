// Where each row of a log sits (wiki: Log widget, "Wrapping" and "Very long output"): the rows are
// the lines shown (all held lines, or the filter's), in order. Wrap off, every row is one density
// height and a place is arithmetic. Wrap on, a row's height is estimated (cells ÷ columns) until it
// is drawn and measured; the tops are a prefix sum, extended from the last row when rows were only
// appended (appending costs the new rows), built again whole when the rows or a height changed
// otherwise; the widget keeps the first line on screen where it was across the change. Pure: no DOM.

export interface RowSource {
  /** Rows shown. */
  count: number;
  /** The `i`th row's line number. */
  lineAt(i: number): number;
  /** Wrap on: a row's estimated height in pixels, before it is measured. */
  estimate(line: number): number;
}

/** Measured heights kept at most (the rows drawn lately). */
const MEASURED_MAX = 4000;

export class RowLayout {
  private src: RowSource = { count: 0, lineAt: () => 0, estimate: () => 0 };
  private rowH = 22;
  private wrap = false;
  private tops = new Float64Array(1);
  private dirty = true;
  /** Rows whose tops (and the next one's) are right; the lines of the first and last of them. */
  private built = 0;
  private builtFirst = Number.NaN;
  private builtLast = Number.NaN;
  private readonly measured = new Map<number, number>();

  /**
   * The rows of this frame. Rows only appended (the same first and last built line at the same
   * places): the tops are extended from the last built row, which may be an open line that grew.
   * Anything else (lines dropped from the front, another filter, a new height or wrap): built whole.
   */
  configure(src: RowSource, rowH: number, wrap: boolean): void {
    const same = rowH === this.rowH && wrap === this.wrap;
    this.src = src;
    this.rowH = rowH;
    if (wrap !== this.wrap) this.measured.clear();
    this.wrap = wrap;
    const n = this.built;
    const appended = same && n > 0 && src.count >= n && src.lineAt(0) === this.builtFirst && src.lineAt(n - 1) === this.builtLast;
    this.built = appended ? n - 1 : 0;
    this.dirty = true;
  }

  /** The width, density, filter or find changed: every wrapped height is estimated again. */
  forgetMeasured(): void {
    this.measured.clear();
    this.built = 0;
    this.dirty = true;
  }

  /** A drawn row's measured height; answers whether it differed from what was used. */
  measure(line: number, height: number): boolean {
    if (!this.wrap || height <= 0) return false;
    const h = Math.max(this.rowH, Math.round(height));
    const was = this.measured.get(line);
    if (was === h) return false;
    if (was === undefined && h === Math.max(this.rowH, Math.round(this.src.estimate(line)))) {
      this.remember(line, h);
      return false;
    }
    this.remember(line, h);
    this.built = 0;
    this.dirty = true;
    return true;
  }

  get count(): number { return this.src.count; }

  /** The rows' total height. */
  get height(): number {
    if (!this.wrap) return this.src.count * this.rowH;
    this.build();
    return this.tops[this.src.count] ?? 0;
  }

  /** Row `i`'s top. */
  top(i: number): number {
    if (!this.wrap) return i * this.rowH;
    this.build();
    return this.tops[Math.max(0, Math.min(this.src.count, i))] ?? 0;
  }

  /** Row `i`'s height. */
  heightOf(i: number): number {
    return this.wrap ? this.top(i + 1) - this.top(i) : this.rowH;
  }

  /** The row at `y` (clamped to the rows). */
  indexAt(y: number): number {
    const n = this.src.count;
    if (n === 0) return 0;
    if (!this.wrap) return Math.max(0, Math.min(n - 1, Math.floor(y / this.rowH)));
    this.build();
    let lo = 0;
    let hi = n - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if ((this.tops[mid] ?? 0) <= y) lo = mid;
      else hi = mid - 1;
    }
    return lo;
  }

  private heightOfLine(line: number): number {
    return this.measured.get(line) ?? Math.max(this.rowH, Math.round(this.src.estimate(line)));
  }

  private build(): void {
    if (!this.dirty) return;
    const n = this.src.count;
    if (this.tops.length < n + 1) {
      const grown = new Float64Array(Math.max(n + 1, this.tops.length * 2));
      grown.set(this.tops.subarray(0, this.built + 1));
      this.tops = grown;
    }
    const from = Math.min(this.built, n);
    let y = from === 0 ? 0 : (this.tops[from] ?? 0);
    this.tops[0] = 0;
    for (let i = from; i < n; i += 1) {
      y += this.heightOfLine(this.src.lineAt(i));
      this.tops[i + 1] = y;
    }
    this.built = n;
    this.builtFirst = n > 0 ? this.src.lineAt(0) : Number.NaN;
    this.builtLast = n > 0 ? this.src.lineAt(n - 1) : Number.NaN;
    this.dirty = false;
  }

  private remember(line: number, h: number): void {
    this.measured.delete(line);
    this.measured.set(line, h);
    if (this.measured.size > MEASURED_MAX) {
      const oldest = this.measured.keys().next().value;
      if (oldest !== undefined) this.measured.delete(oldest);
    }
  }
}

/** A wrapped line's estimated height: its cells over the columns that fit, at least one row. */
export function estimateHeight(cells: number, columns: number, rowH: number): number {
  return Math.max(1, Math.ceil(cells / Math.max(1, columns))) * rowH;
}

/** Where to scroll to bring a row at `top`, `h` high, into a view `viewH` high at `scrollTop`: null when it is in view already. */
export function nearestTop(top: number, h: number, scrollTop: number, viewH: number): number | null {
  if (top < scrollTop) return top;
  return top + h > scrollTop + viewH ? top + h - viewH : null;
}
