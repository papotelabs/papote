// The icon picker's rules, apart from its drawing (IconPicker.tsx): when a list is long enough for
// a search field, which icons a search keeps, the order a long list opens in, and where a key moves.

/** A list of more icons than this gets a search field, a count and a scrolling grid. */
export const LONG_LIST = 48;
/** A long grid draws this many icons at first, and this many more each time it is scrolled near its end. */
export const BATCH = 120;
/** In a long list, a chosen icon further than this from the start opens first, so it shows. */
export const PIN_AFTER = 30;

/** The stop a key moves to from stop `at` of `n`, or null when the key moves nothing. */
export function targetStop(key: string, at: number, n: number): number | null {
  if (key === "ArrowRight" || key === "ArrowDown") return (at + 1) % n;
  if (key === "ArrowLeft" || key === "ArrowUp") return (at - 1 + n) % n;
  if (key === "Home") return 0;
  if (key === "End") return n - 1;
  return null;
}

/** A long list as it opens: `chosen` moved first when it is not among the first PIN_AFTER (or not there at all). */
export function pinChosen(names: readonly string[], chosen: string): string[] {
  if (chosen === "") return [...names];
  const at = names.indexOf(chosen);
  if (at >= 0 && at < PIN_AFTER) return [...names];
  return [chosen, ...names.filter((n) => n !== chosen)];
}

/** What a search looks in for one icon: its name (with and without dashes), its label and its tags. */
export function searchText(name: string, label: string | undefined, tags: string | undefined): string {
  return [name, name.replaceAll("-", " "), label ?? "", tags ?? ""].join("\n").toLowerCase();
}

/** The names whose search text holds every word of `query`, in their order; all of them for a blank query. */
export function matchIcons(names: readonly string[], query: string, textOf: (name: string) => string): string[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter((w) => w !== "");
  if (words.length === 0) return [...names];
  return names.filter((name) => {
    const text = textOf(name);
    return words.every((w) => text.includes(w));
  });
}
