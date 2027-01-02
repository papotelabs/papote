// The Add model dialog (mockups 3 and 4 in .papote/mockups/ollama), in two steps so that it fits
// a regular dialog, about 34rem wide, with no scrolling past the results:
// - Step A, the search: the field, an exact name with its size and Download right under it, then
//   ollama.com's results, none chosen in advance. A catalogue that could not be read says so
//   (Retry, and the search in the browser), apart from a search that found nothing.
// - Step B, a result chosen: Back to results, the model's name, description and link, its sizes
//   (the tags on this computer marked), the exact size of the tag from registry.ollama.ai, then
//   Cancel and Download. Back draws step A again with its query, results and choice.
// A name the registry does not know holds Download. The backend checks every name again before
// any URL.

import { sentence } from "@papote/plugin/provider";
import { LiveProp, LiveText, Region, ask, el, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { searchOf, tagSizeOf, type CatalogueEntry, type LocalModel, type Search, type TagSize } from "../shared/types.ts";
import type { Actions } from "./actions.ts";
import { entryDetail, localTags, parseName } from "./model.ts";
import type { Strings } from "./strings.ts";

/** How long typing rests before it is searched or its size read, ms. */
export const TYPING_MS = 400;
const OTHER = "the plugin's backend answered something else";
const SITE = "https://ollama.com";

type Found = { state: "idle" } | { state: "searching" } | { state: "done"; query: string; search: Search };
type Size = { state: "none" } | { state: "bad" } | { state: "reading"; name: string } | { state: "read"; name: string; size: TagSize } | { state: "failed"; name: string; reason: string };

const small = (text: string) => el("ui-text", { size: "small", emphasis: "low" }, [text]);

export interface AddModelOptions {
  s: Strings;
  local: readonly LocalModel[];
  acts: Actions;
  /** A download runs: Download is held. */
  downloading: () => boolean;
  close: () => void;
}

/** The places of the step on screen that change in place. */
interface Drawn {
  summary: Region;
  words: LiveText;
  held: LiveProp<"ui-button", "disabled">;
  /** Step A's. */
  results?: Region;
  exactLabel?: LiveProp<"ui-text-field", "label">;
  exactError?: LiveProp<"ui-text-field", "error">;
  /** Step B's. */
  sizes?: Region;
}

export class AddModel {
  readonly node: ElementNode<"ui-dialog">;
  private readonly o: AddModelOptions;
  private readonly body = new Region({ gap: 3 });
  private step: "search" | "model" = "search";
  private drawn: Drawn | null = null;
  private query = "";
  private found: Found = { state: "idle" };
  private chosen: CatalogueEntry | null = null;
  private tag: string | null = null;
  private exact = "";
  private size: Size = { state: "none" };
  private searchSeq = 0;
  private sizeSeq = 0;
  private typing: ReturnType<typeof setTimeout> | null = null;
  private naming: ReturnType<typeof setTimeout> | null = null;
  /** Whether the dialog was closed: a late answer draws nothing. */
  private closed = false;

  constructor(o: AddModelOptions) {
    this.o = o;
    this.node = el("ui-dialog", { open: true, title: o.s.t("addTitle"), size: "regular" }, [this.body.node], { close: () => { this.close(); } });
  }

  /** The records that fill the dialog once it is in the page. */
  first(): MutationRecord[] {
    return this.showSearch();
  }

  close(): void {
    this.closed = true;
    if (this.typing) clearTimeout(this.typing);
    if (this.naming) clearTimeout(this.naming);
    this.o.close();
  }

  /** Cancel and Download, the latter held until a name's size is read. */
  private buttons(): { row: ElementNode; words: LiveText; held: LiveProp<"ui-button", "disabled"> } {
    const words = new LiveText(this.o.s.t("downloadButton"));
    const button = el("ui-button", { tone: "primary", icon: "download", disabled: true }, [words.node], { press: () => void this.download() });
    const row = el("ui-row", { gap: 2, justify: "end" }, [el("ui-button", {}, [this.o.s.t("cancel")], { press: () => { this.close(); } }), button]);
    return { row, words, held: new LiveProp(button, "disabled") };
  }

  /** Step A: the search, the exact name and its Download, then the results. */
  private showSearch(): MutationRecord[] {
    const s = this.o.s;
    this.step = "search";
    const search = el("ui-text-field", { label: s.t("search"), labelHidden: true, placeholder: s.t("search"), search: true, autoFocus: true, maxLength: 100, value: this.query }, [], {
      input: (p) => { this.typed(p.value); },
      submit: (p) => { this.typed(p.value, true); },
    });
    const exact = el("ui-text-field", { label: s.t(this.unreadable() ? "exactNameAlone" : "exactName"), placeholder: s.t("exactPlaceholder"), maxLength: 200, value: this.exact }, [], {
      input: (p) => { this.named(p.value); },
      submit: (p) => { this.named(p.value, true); },
    });
    const summary = new Region({ gap: 2 });
    const results = new Region({ gap: 2 });
    const { row, words, held } = this.buttons();
    this.drawn = { summary, words, held, results, exactLabel: new LiveProp(exact, "label"), exactError: new LiveProp(exact, "error") };
    const node = el("ui-stack", { gap: 3 }, [search, exact, summary.node, row, el("ui-divider"), results.node]);
    return [...this.body.fill(node), ...this.drawResults(), ...this.nameChanged(true)];
  }

  /** Step B: the result chosen, its sizes and the size of the tag chosen. */
  private showModel(e: CatalogueEntry): MutationRecord[] {
    const s = this.o.s;
    this.step = "model";
    if (this.typing) clearTimeout(this.typing);
    if (this.chosen?.name !== e.name) {
      this.chosen = e;
      const here = localTags(e.name, this.o.local);
      this.tag = e.sizes.find((t) => !here.has(t)) ?? e.sizes[0] ?? null;
    }
    const page = e.community ? `${SITE}/${e.name}` : `${SITE}/library/${e.name}`;
    const back = el("ui-icon-button", { icon: "arrow-left", label: s.t("backToResults"), autoFocus: true }, [], { press: () => { send(...this.showSearch()); } });
    const summary = new Region({ gap: 2 });
    const sizes = new Region({ gap: 2 });
    const { row, words, held } = this.buttons();
    this.drawn = { summary, words, held, sizes };
    const node = el("ui-stack", { gap: 3 }, [
      el("ui-row", { gap: 2 }, [back, el("ui-text", { emphasis: "high" }, [e.name]), ...(e.community ? [el("ui-badge", {}, [s.t("community")])] : [])]),
      el("ui-text", { size: "small" }, [e.description ? sentence(e.description) : s.t("noDescription"), " ", el("ui-link", { href: page }, [page.replace("https://", "")])]),
      sizes.node,
      summary.node,
      row,
    ]);
    return [...this.body.fill(node), ...this.drawSizes(), ...this.nameChanged(true)];
  }

  private unreadable(): boolean {
    return this.found.state === "done" && this.found.search.state === "unreadable";
  }

  /** The search field changed: searched once typing rests, or at once on Enter. */
  private typed(value: string, now = false): void {
    if (this.typing) clearTimeout(this.typing);
    const query = value.trim();
    this.query = value;
    if (query === "") return;
    if (now) void this.search(query);
    else this.typing = setTimeout(() => void this.search(query), TYPING_MS);
  }

  async search(query: string): Promise<void> {
    const seq = ++this.searchSeq;
    this.found = { state: "searching" };
    send(...this.drawResults());
    const got = await ask("catalogue.search", { query }, searchOf, OTHER);
    if (seq !== this.searchSeq || this.closed) return;
    const search: Search = got.ok ? got.value : { state: "unreadable", results: [], reason: got.reason };
    this.found = { state: "done", query, search };
    // A new search, a new choice: none until the person makes one.
    this.chosen = null;
    this.tag = null;
    send(...this.drawResults());
  }

  private drawResults(): MutationRecord[] {
    const d = this.drawn;
    if (this.step !== "search" || !d?.results) return [];
    const s = this.o.s;
    const f = this.found;
    if (f.state === "idle") return d.results.fill(null);
    if (f.state === "searching") return d.results.fill(el("ui-spinner", { label: s.t("searching") }));
    const { search, query } = f;
    // With no catalogue, the exact name is the way: its field says so plainly.
    const label = d.exactLabel?.set(s.t(search.state === "unreadable" ? "exactNameAlone" : "exactName")) ?? [];
    if (search.state === "unreadable") {
      return [...label, ...d.results.fill(el("ui-empty", { title: s.t("unreadableTitle"), text: s.t("unreadableText", { reason: search.reason ?? s.t("unknown") }), icon: "triangle-alert" }, [
        el("ui-button", { icon: "refresh-cw" }, [s.t("retry")], { press: () => void this.search(query) }),
        el("ui-link", { href: `${SITE}/search?q=${encodeURIComponent(query)}` }, [s.t("searchInBrowser")]),
      ]))];
    }
    if (search.state === "none") {
      return [...label, ...d.results.fill(el("ui-empty", { title: s.t("noResults"), text: s.t("noResultsText", { query }), icon: "search", compact: true }))];
    }
    const now = Date.now();
    const options = search.results.map((e) => ({ value: e.name, label: e.name, detail: entryDetail(e, s, now), ...(e.community ? { badge: s.t("community") } : {}) }));
    const list = el("ui-listbox", { label: s.t("found"), options, ...(this.chosen ? { value: this.chosen.name } : {}) }, [], {
      change: (p) => {
        const e = search.results.find((r) => r.name === p.value);
        if (e) send(...this.showModel(e));
      },
    });
    return [...label, ...d.results.fill(el("ui-stack", { gap: 2 }, [small(s.t("resultsCount", { count: s.plural("resultCount", search.results.length) })), list]))];
  }

  /** Step B's size chips, the tag chosen selected. */
  private drawSizes(): MutationRecord[] {
    const e = this.chosen;
    const d = this.drawn;
    if (!e || !d?.sizes) return [];
    const s = this.o.s;
    const here = localTags(e.name, this.o.local);
    if (e.sizes.length === 0) return d.sizes.fill(null);
    const chips = e.sizes.map((t) => el("ui-chip", {
      label: here.has(t) ? s.t("onDiskChip", { size: t }) : t,
      selected: this.tag === t,
      ...(here.has(t) ? { icon: "check" } : {}),
    }, [], { press: () => { this.pickTag(t); } }));
    return d.sizes.fill(el("ui-stack", { gap: 1 }, [small(s.t("sizeHeading")), el("ui-row", { gap: 1, wrap: true }, chips)]));
  }

  private pickTag(tag: string): void {
    this.tag = tag;
    send(...this.drawSizes(), ...this.nameChanged(true));
  }

  /** The exact name field changed: its size read once typing rests, or at once on Enter. */
  private named(value: string, now = false): void {
    this.exact = value.trim();
    const bad = this.exact !== "" && parseName(this.exact) === null;
    send(...(this.drawn?.exactError?.set(bad ? this.o.s.t("badName") : null) ?? []), ...this.nameChanged(now));
  }

  /** The name Download takes: in step A the exact one typed, in step B the result and its size. */
  name(): string | null {
    if (this.step === "search") return this.exact === "" ? null : (parseName(this.exact)?.full ?? null);
    if (!this.chosen) return null;
    // With no size listed, the name as Ollama writes it (`user/model:latest`), so a tag already
    // on this computer is seen as such.
    return this.tag ? `${this.chosen.name}:${this.tag}` : (parseName(this.chosen.name)?.full ?? null);
  }

  private nameChanged(now: boolean): MutationRecord[] {
    if (this.naming) clearTimeout(this.naming);
    const name = this.name();
    this.sizeSeq += 1;
    const seq = this.sizeSeq;
    if (name === null) this.size = { state: this.step === "search" && this.exact !== "" ? "bad" : "none" };
    else {
      this.size = { state: "reading", name };
      if (now) void this.readSize(name, seq);
      else this.naming = setTimeout(() => void this.readSize(name, seq), TYPING_MS);
    }
    return this.drawSummary();
  }

  private async readSize(name: string, seq: number): Promise<void> {
    const got = await ask("model.size", { name }, tagSizeOf, OTHER);
    if (seq !== this.sizeSeq || this.closed) return;
    this.size = got.ok ? { state: "read", name, size: got.value } : { state: "failed", name, reason: got.reason };
    send(...this.drawSummary());
  }

  private isLocal(name: string): boolean {
    return this.o.local.some((m) => m.name === name);
  }

  /** The chosen name, its size and where it was read; Download's label and whether it is held. */
  drawSummary(): MutationRecord[] {
    const d = this.drawn;
    if (!d) return [];
    const s = this.o.s;
    const z = this.size;
    const name = z.state === "reading" || z.state === "read" || z.state === "failed" ? z.name : null;
    const missing = z.state === "read" && !z.size.found;
    const held = name === null || z.state === "reading" || missing || this.isLocal(name) || this.o.downloading() || this.o.acts.isBusy("download");
    const records = [...d.words.set(name === null ? s.t("downloadButton") : s.t("downloadName", { name })), ...d.held.set(held ? true : null)];
    if (name === null) return [...records, ...d.summary.fill(null)];
    let amount = "";
    let note: string;
    if (z.state === "reading") note = s.t("readingSize");
    else if (z.state === "failed") { amount = s.t("tagSizeUnknown"); note = s.t("sizeFailed", { reason: z.reason }); }
    else if (missing) note = s.t("notOnRegistry", { name });
    else { amount = z.state === "read" && z.size.size !== null ? s.t("tagSize", { size: s.bytes(z.size.size) }) : s.t("tagSizeUnknown"); note = s.t(this.step === "model" ? "sizeFrom" : "foundOnRegistry"); }
    if (this.isLocal(name)) note = s.t("alreadyHere", { name });
    const panel = el("ui-panel", {}, [el("ui-stack", { gap: 1, pad: 3 }, [
      el("ui-row", { gap: 2, justify: "between" }, [el("ui-code", {}, [name]), ...(amount ? [el("ui-text", { emphasis: "high" }, [amount])] : [])]),
      small(note),
    ])]);
    return [...records, ...d.summary.fill(panel)];
  }

  private async download(): Promise<void> {
    const name = this.name();
    if (name === null) return;
    if (await this.o.acts.download(name)) this.close();
  }
}
