// A conversation panel's body (wiki: Dashboard plugin › Conversation panels): Needs you, Working
// now, Spend and By tag, built in like the Note and the Todos, drawn from the backend's
// `conversations.list` through the page's feed (views/convFeed.ts), never kept in the file. Its
// settings are the panel's `config`, saved as any layout change: a Spend panel's `by`
// (`conversation` or `agent`, a toggle above its totals) and a By tag panel's `tag` (a field until
// one is set, then the tag with Change tag). A Spend panel one row tall shows its two totals as
// text alone, no toggle: drawn again when its height goes to or from 1 row.
//
// The body is its head (those settings; none for the other two) and its content, which alone is
// drawn again when an answer comes, and only when what it shows changed: a field being typed in
// keeps its focus. A setting that was not saved is told by the page in a toast (views/failures.ts):
// the toggle goes back, the field stays open.

import { el, insert, remove, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { BY_TAG, SPEND, type ConversationPanel, type PanelData } from "../shared/types.ts";
import { feed, type Answer } from "./convFeed.ts";
import { MAX_TAG, dayStart, normalTag, panelTag, paramsOf, queryKey, spendBy, type SpendBy } from "./convModel.ts";
import { contentOf, type ContentSettings } from "./convViews.ts";
import { drafts, keepText } from "./drafts.ts";
import type { PanelHost } from "./frame.ts";

export class ConvBody {
  readonly node: ElementNode<"ui-stack">;
  private readonly host: PanelHost;
  private readonly kind: ConversationPanel;
  private panel: PanelData;
  /** How many nodes the head holds, before the content. */
  private headCount = 0;
  /** The query followed; `null`: none (a By tag panel without a tag). */
  private key: string | null = null;
  private stop: (() => void) | null = null;
  /** What the content shows, to draw it again only when that changes. */
  private drawn = "";
  /** A By tag panel's field is open on a tag already set. */
  private editing = false;
  private typed = "";
  private segmented: ElementNode<"ui-segmented"> | null = null;
  private gone = false;

  constructor(host: PanelHost, panel: PanelData, kind: ConversationPanel) {
    this.host = host;
    this.panel = panel;
    this.kind = kind;
    // A By tag panel's field left with something typed opens again with it (views/drafts.ts).
    const left = kind === BY_TAG ? drafts().tags.get(panel.id) : undefined;
    if (left !== undefined) {
      this.typed = left;
      this.editing = panelTag(panel.config) !== "";
    }
    this.follow();
    const head = this.buildHead();
    this.headCount = head.length;
    this.node = el("ui-stack", { gap: 2 }, [...head, this.buildContent()]);
  }

  update(panel: PanelData): MutationRecord[] {
    const before = this.panel;
    this.panel = panel;
    const out: MutationRecord[] = [];
    if (this.compact(before) !== this.compact(panel)) out.push(...this.headRecords());
    else if (this.segmented && spendBy(before.config) !== spendBy(panel.config)) out.push(setProp(this.segmented, "value", spendBy(panel.config)));
    if (this.kind === BY_TAG && !this.editing && panelTag(before.config) !== panelTag(panel.config)) out.push(...this.headRecords());
    this.follow();
    out.push(...this.contentRecords());
    return out;
  }

  dispose(): void {
    this.gone = true;
    this.stop?.();
    this.stop = null;
  }

  /** Whether `p` is a Spend panel one row tall: its totals alone, as text. */
  private compact(p: PanelData = this.panel): boolean {
    return this.kind === SPEND && p.height === 1;
  }

  /** Follows the query the panel's settings make, and no other. */
  private follow(): void {
    const kind = this.kind;
    const config = this.panel.config;
    const key = paramsOf(kind, config, Date.now()) === null ? null : queryKey(kind, config);
    if (key === this.key) return;
    this.stop?.();
    this.stop = null;
    this.key = key;
    if (key !== null) this.stop = feed.watch(key, () => paramsOf(kind, config, Date.now()) ?? {}, () => this.answered());
  }

  private answered(): void {
    if (this.gone) return;
    const records = this.contentRecords();
    if (records.length > 0) send(...records);
  }

  private settings(): ContentSettings {
    return { by: spendBy(this.panel.config), tag: panelTag(this.panel.config), now: Date.now(), compact: this.compact() };
  }

  /** What the content would show now, as text. */
  private signature(answer: Answer | null, s: ContentSettings): string {
    const shown = answer === null ? null : answer.ok ? answer.list : answer;
    return JSON.stringify([this.key, shown, s.by, s.tag, this.kind === SPEND ? dayStart(s.now) : 0, s.compact]);
  }

  private buildContent(): ElementNode {
    const w = this.host.w;
    const s = this.settings();
    if (this.key === null) {
      this.drawn = "no-tag";
      // Not set up: one empty state, holding the field and the one button that sets it up.
      return el("ui-empty", { title: w.t("tagEmptyTitle"), text: w.t("tagEmptyText"), icon: "tag" }, this.tagForm(false));
    }
    const key = this.key;
    const answer = feed.answer(key);
    this.drawn = this.signature(answer, s);
    return contentOf(w, this.kind, answer, s, () => feed.retry(key));
  }

  /** The records that draw the content again, when what it shows changed. */
  private contentRecords(): MutationRecord[] {
    const s = this.settings();
    const now = this.key === null ? "no-tag" : this.signature(feed.answer(this.key), s);
    if (now === this.drawn) return [];
    return [remove(this.node, this.headCount), insert(this.node, this.headCount, this.buildContent())];
  }

  /** The records that draw the head again, for the settings and the field as they are. */
  private headRecords(): MutationRecord[] {
    const out: MutationRecord[] = [];
    for (let i = this.headCount - 1; i >= 0; i -= 1) out.push(remove(this.node, i));
    const head = this.buildHead();
    head.forEach((n, i) => out.push(insert(this.node, i, n)));
    this.headCount = head.length;
    return out;
  }

  private buildHead(): ElementNode[] {
    const w = this.host.w;
    this.segmented = null;
    // One row tall, the totals alone: no toggle (it only orders the top 5, not shown).
    if (this.compact()) return [];
    if (this.kind === SPEND) {
      const options = [
        { value: "conversation", label: w.t("spendByConversation") },
        { value: "agent", label: w.t("spendByAgent") },
      ];
      this.segmented = el("ui-segmented", { label: w.t("spendByField"), value: spendBy(this.panel.config), options }, [], { change: (p) => void this.saveBy(p.value === "agent" ? "agent" : "conversation") });
      return [el("ui-row", { gap: 2, align: "center", wrap: true }, [this.segmented])];
    }
    if (this.kind !== BY_TAG) return [];
    const tag = panelTag(this.panel.config);
    // Without a tag the panel is not set up: its empty state holds the field (`buildContent`).
    if (tag === "") return [];
    if (this.editing) return [el("ui-row", { gap: 2, align: "end", wrap: true }, this.tagForm(true))];
    const change = el("ui-button", { size: "small", emphasis: "low", icon: "pencil", label: w.t("tagChangeOf", { title: this.panel.title }) }, [w.t("tagChange")], { press: () => this.edit(true) });
    return [el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true }, [el("ui-badge", { icon: "tag" }, [tag]), change])];
  }

  /** The tag's field and Show, its one main action; `cancel`: with Cancel, on a tag already set. */
  private tagForm(cancel: boolean): ElementNode[] {
    const w = this.host.w;
    const field = el("ui-text-field", { label: w.t("tagField"), placeholder: w.t("tagPlaceholder"), value: this.typed, maxLength: MAX_TAG }, [], {
      input: (p) => {
        this.typed = p.value;
        keepText(drafts().tags, this.panel.id, p.value);
      },
      submit: (p) => void this.saveTag(p.value),
    });
    const show = el("ui-button", { tone: "primary" }, [w.t("tagShow")], { press: () => void this.saveTag(this.typed) });
    return cancel ? [field, show, el("ui-button", { emphasis: "low" }, [w.t("cancel")], { press: () => this.edit(false) })] : [field, show];
  }

  /** Opens (or closes) the field on the tag set. */
  private edit(open: boolean): void {
    this.editing = open;
    this.typed = open ? panelTag(this.panel.config) : "";
    if (!open) drafts().tags.delete(this.panel.id);
    send(...this.headRecords());
  }

  private async saveTag(raw: string): Promise<void> {
    const tag = normalTag(raw);
    if (tag === "") return;
    if (tag !== panelTag(this.panel.config)) {
      const saved = await this.host.savePanel(this.panel.id, { config: { ...this.panel.config, tag } }, "tagSaveFailed");
      // Not saved: the field stays open on what was typed.
      if (!saved.ok) return;
    }
    drafts().tags.delete(this.panel.id);
    if (this.gone) return;
    this.editing = false;
    this.typed = "";
    send(...this.headRecords(), ...this.contentRecords());
  }

  private async saveBy(by: SpendBy): Promise<void> {
    if (by === spendBy(this.panel.config)) return;
    const saved = await this.host.savePanel(this.panel.id, { config: { ...this.panel.config, by } }, "spendSaveFailed");
    // Not saved: the toggle goes back to the saved choice.
    if (!this.gone && !saved.ok && this.segmented) send(setProp(this.segmented, "value", spendBy(this.panel.config)));
  }
}
