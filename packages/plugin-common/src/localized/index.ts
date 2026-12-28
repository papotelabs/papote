// What a view holds that follows the person's language: its words and the backend client worded
// with them (the client's own failures are told in those words). `bind` makes both for a locale;
// the view asks for them again when the language changes.

/** The words of one locale and the backend client worded with them. */
export interface Bound<W, B> {
  w: W;
  backend: B;
}

export abstract class Localized<W, B> {
  protected w: W;
  protected backend: B;
  private readonly bind: (locale: string) => Bound<W, B>;

  protected constructor(locale: string, bind: (locale: string) => Bound<W, B>) {
    this.bind = bind;
    const bound = bind(locale);
    this.w = bound.w;
    this.backend = bound.backend;
  }

  /** Takes the words and the client of `locale`. */
  protected rebind(locale: string): void {
    const bound = this.bind(locale);
    this.w = bound.w;
    this.backend = bound.backend;
  }
}
