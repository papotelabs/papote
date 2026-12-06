// The Monitor tab (wiki: Monitor plugin › The tab), run by the shell in a Web Worker: the frame
// (frame.ts) around one page (pages/*.ts), fed by the polling store (shared/poller.ts).
//
// - The address is the truth: `/w/<workspace>/monitor[/<page>[/…]]?range=10m|1h|24h`. The page
//   and the range are read from the tab's context; choosing one navigates, so Back and Forward
//   move between pages, and the range is kept per window, as each window has its own address.
// - Polling runs only while the tab is shown (`hidden` pauses it, `visible` reads at once).
// - Each answer updates the frame and the page in place, batched once per turn of the event loop.

import { ROOT_ID, call, el, insert, navigate, onContext, onDispose, onEnvironmentChange, onInit, onVisibilityChange, remove, send, type MutationRecord, type ViewSize } from "@papote/plugin/view";
import { Frame, type FrameEnv } from "./frame.ts";
import { diskPage } from "./pages/disk.ts";
import { memoryPage } from "./pages/memory.ts";
import { overviewPage } from "./pages/overview.ts";
import { processesPage } from "./pages/processes.ts";
import { isRange, type Range } from "./shared/answers.ts";
import { formats, type Formats } from "./shared/format.ts";
import { Holder, type Drawn } from "./shared/live.ts";
import { pageLink, pageOf, pagePath, type Page, type PageEnv, type PageId } from "./shared/page.ts";
import { Poller, SOURCES, type Snapshot, type Source } from "./shared/poller.ts";
import { sharedWords, type SharedWords } from "./shared/strings.ts";

const PAGES: Record<PageId, Page> = { overview: overviewPage, processes: processesPage, memory: memoryPage, disk: diskPage };
/** What the header shows on every page. */
const HEADER_SOURCES: readonly Source[] = ["processes", "addresses", "alerts"];
/** The range when the address names none (the mockup's). */
export const DEFAULT_RANGE: Range = "10m";

interface Address {
  page: PageId;
  /** The path after the page's id. */
  rest: string[];
  query: Record<string, string>;
  range: Range;
}

/** The tab's context read as an address; anything malformed reads as the overview. */
export function addressOf(context: Record<string, unknown>): Address {
  const path = Array.isArray(context.path) ? context.path.filter((s): s is string => typeof s === "string") : [];
  const query: Record<string, string> = {};
  if (typeof context.query === "object" && context.query !== null) {
    for (const [k, v] of Object.entries(context.query)) if (typeof v === "string") query[k] = v;
  }
  const page = pageOf(path);
  const range = isRange(query.range) ? query.range : DEFAULT_RANGE;
  return { page, rest: page === "overview" ? path : path.slice(1), query: { ...query, range }, range };
}

let size: ViewSize = "regular";
let locale = "en";
let words: SharedWords = sharedWords(locale);
let format: Formats = formats("en");
let address: Address = addressOf({});
let poller: Poller | null = null;
let mounted: { locale: string; frame: Frame; notice: Holder<Snapshot>; page: Holder<PageEnv> } | null = null;
let scheduled = false;

/** Whether the address asks for the computer's other processes: the Processes page, `?all=1`. */
export function wantsAll(a: Address): boolean {
  return a.page === "processes" && a.query.all === "1";
}

/** Tells the poller what the address wants to read. */
function syncPoller(): void {
  poller?.setAll(wantsAll(address));
  poller?.want([...HEADER_SOURCES, ...PAGES[address.page].sources]);
}

const now = (s: Snapshot) => s.processes?.sampledAt ?? Math.floor(Date.now() / 1000);

function go(page: PageId, rest: readonly string[] = [], query: Readonly<Record<string, string>> = {}, replace = false): void {
  const range = poller?.state.range ?? address.range;
  address = { page, rest: [...rest], query: { ...query, range }, range };
  syncPoller();
  navigate({ path: pagePath(page, rest), query: address.query, replace });
  draw();
}

function pageEnv(state: Snapshot): PageEnv {
  return {
    state,
    size,
    words,
    formats: format,
    path: address.rest,
    query: address.query,
    now: now(state),
    href: (page, path = [], query = {}) => pageLink(page, path, { ...query, range: state.range }),
    go,
    refresh: (source) => { poller?.refresh(source); },
    call: (handler, args) => call(handler, args),
  };
}

/** The line above the page: reading the first answer, or why a read failed. */
function noticeOf(state: Snapshot): Drawn<Snapshot> {
  const failed = SOURCES.flatMap((s) => {
    const e = state.errors[s];
    return e ? [e.message === null ? words.t("badShape") : words.t("readFailed", { message: e.message })] : [];
  });
  if (failed.length > 0) return { node: el("ui-stack", { gap: 1 }, [...new Set(failed)].map((t) => el("ui-text", { size: "small", tone: "danger" }, [t]))), update: () => [] };
  if (state.processes === null) return { node: el("ui-row", { gap: 2, align: "center" }, [el("ui-spinner", { label: words.t("loading") }), el("ui-text", { size: "small" }, [words.t("loading")])]), update: () => [] };
  return { node: el("ui-stack", { gap: 0 }), update: () => [] };
}

function noticeKey(state: Snapshot): string {
  const errors = SOURCES.map((s) => state.errors[s]?.message ?? (state.errors[s] ? "shape" : "")).join("|");
  return `${String(state.processes === null)}:${errors}`;
}

function draw(): void {
  if (scheduled || !poller) return;
  scheduled = true;
  queueMicrotask(() => {
    scheduled = false;
    if (poller) send(...records(poller.state));
  });
}

function records(state: Snapshot): MutationRecord[] {
  const out: MutationRecord[] = [];
  const fenv: FrameEnv = { state, page: address.page, words, formats: format, size, now: now(state) };
  if (mounted?.locale !== words.locale) {
    const notice = new Holder<Snapshot>();
    const page = new Holder<PageEnv>({ gap: 0 });
    const body = el("ui-stack", { gap: 3 }, [notice.node, page.node]);
    const frame = new Frame(fenv, {
      selectPage: (p) => { go(p); },
      selectRange: (r) => {
        poller?.setRange(r);
        address = { ...address, query: { ...address.query, range: r }, range: r };
        navigate({ path: pagePath(address.page, address.rest), query: address.query, replace: true });
        draw();
      },
    }, body);
    if (mounted) out.push(remove(ROOT_ID, 0));
    out.push(insert(ROOT_ID, 0, frame.node));
    mounted = { locale: words.locale, frame, notice, page };
  }
  out.push(...mounted.frame.update(fenv));
  out.push(...mounted.notice.show(noticeKey(state), noticeOf, state));
  out.push(...mounted.page.show(`${address.page}:${size}`, (e) => PAGES[address.page].build(e), pageEnv(state)));
  return out;
}

onInit((context, init) => {
  size = init.size;
  locale = init.locale;
  words = sharedWords(init.locale);
  format = formats(init.locale);
  address = addressOf(context);
  poller = new Poller(
    { call: (h, a) => call(h, a), setTimer: (fn, ms) => setTimeout(fn, ms), clearTimer: (t) => { clearTimeout(t as ReturnType<typeof setTimeout>); } },
    address.range,
    () => { draw(); },
  );
  syncPoller();
  draw();
});

onContext((context) => {
  address = addressOf(context);
  poller?.setRange(address.range);
  syncPoller();
  draw();
});

onEnvironmentChange((environment) => {
  size = environment.size;
  if (environment.locale !== locale) {
    locale = environment.locale;
    words = sharedWords(environment.locale);
    format = formats(environment.locale);
  }
  draw();
});

onVisibilityChange((shown) => {
  if (shown) poller?.resume();
  else poller?.pause();
});

onDispose(() => {
  poller?.dispose();
  poller = null;
});
