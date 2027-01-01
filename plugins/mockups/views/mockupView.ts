// A mockup open in the Mockups tab (wiki: Mockups plugin › The tab): its header (name, kind, its file,
// the mode switch, Edit in Files, Rename or move and Delete mockup), and its body in each mode: drawn
// **live** with Papote's own components (the `ui` kind) at its own width, as the **picture** every
// Markdown document shows, or as its **source**, in the block that embeds it. Pure drawing: the tab
// holds the state and acts.

import { el, navigate, segmentsOf, workspaceLink, type ElementNode, type ToolbarItem } from "@papote/plugin/view";
import { fenceOf, markdownLink, parseUi, type Kind } from "../shared/format.ts";
import type { MockupRecord, MockupSummary } from "../shared/types.ts";
import { keepOf } from "./drafts.ts";
import { KIND_ICONS } from "./model.ts";
import type { Words } from "./strings.ts";

export type Mode = "live" | "picture" | "source";

/** Opens a mockup's file in Files as Text: its source is what is edited. */
export function openAsText(m: MockupSummary): void {
  navigate(workspaceLink(["files", ...segmentsOf(m.path)], { view: "text" }));
}

export interface HeaderActions {
  setMode(mode: Mode): void;
  move(): void;
  remove(): void;
}

/**
 * An open mockup's header: its name and kind, its file as the quiet line under it (the same in
 * every mode, so the header keeps its height), the mode switch, and Edit in Files, Rename or move and
 * Delete mockup, each folding into the overflow menu when narrow, Edit in Files last. The header is
 * the wand's slot: the wand of the place `mockups.mockup` around the view is drawn after the actions.
 */
export function mockupHeader(w: Words, m: MockupRecord, mode: Mode, act: HeaderActions): ElementNode {
  const options = [...(m.kind === "ui" ? [{ value: "live", label: w.t("live") }] : []), { value: "picture", label: w.t("picture") }, { value: "source", label: w.t("source") }];
  const items: ToolbarItem[] = [
    { key: "edit", label: w.t("edit"), icon: "file-pen", show: "auto" },
    { key: "move", label: w.t("move"), icon: "pencil", iconOnly: true, show: "auto" },
    { key: "delete", label: w.t("deleteMockup"), icon: "trash-2", tone: "danger", iconOnly: true, show: "auto" },
  ];
  const pressed: Record<string, () => void> = { edit: () => openAsText(m), move: () => act.move(), delete: () => act.remove() };
  const toolbar = el(
    "ui-page-toolbar",
    { label: w.t("mockupActions", { name: m.name }), overflowLabel: w.t("moreActions"), items },
    [el("ui-segmented", { label: w.t("showAs"), value: mode, options }, [], { change: ({ value }) => act.setMode(value as Mode) })],
    { press: ({ key }) => pressed[key]?.() },
  );
  return el("ui-page-header", { title: m.name, icon: KIND_ICONS[m.kind], badge: { label: w.kind(m.kind) }, meta: m.path, wandSlot: true }, [toolbar]);
}

/** The small print above a mode's body: what the mode shows; none for the source, which says it itself. */
export function modeNote(w: Words, mode: Mode): ElementNode[] {
  if (mode === "source") return [];
  return [el("ui-text", { emphasis: "low", size: "small" }, [w.t(mode === "live" ? "liveNote" : "pictureNote")])];
}

/**
 * The live mockup's place: a box (`contentWidth`) whose content is laid out at the mockup's own
 * width, holding `liveBox`, into which the tab puts the mockup by a record of its own. It scrolls
 * sideways; a mockup shorter than the room left keeps its height, a taller one is cut to that room
 * (at least 17rem, the page scrolling below that) and scrolls both ways, so its sideways bar stays
 * in view. Or why it cannot be drawn: what the mockup's source is (not valid for the `ui` kind),
 * with the reader's words to fix it by. A state of the view's subject, not a failed call: it stays
 * on screen, and no read made again changes it.
 */
export function liveFrame(w: Words, m: MockupRecord, liveBox: ElementNode | null): ElementNode {
  const parsed = parseUi(m.source);
  if (!parsed.ok) return el("ui-panel", { tone: "danger" }, [el("ui-text", {}, [w.t("liveFailed", { reason: parsed.message })])]);
  // `keep`: the shell brings back where this mockup was scrolled.
  const wide = el("ui-scroll", { label: w.t("liveWide", { name: m.name }), contentWidth: parsed.value.width, keep: keepOf("live:", m.id) }, liveBox ? [liveBox] : []);
  return el("ui-panel", { label: m.name }, [wide]);
}

/** The source: the block that embeds the mockup, which holds the whole source, wrapped, with Copy; then its link. */
export function sourceView(w: Words, m: MockupRecord): ElementNode[] {
  return [
    el("ui-heading", { level: 3 }, [w.t("embedHeading")]),
    el("ui-text", {}, [w.t("embedText")]),
    el("ui-code-block", { text: fenceOf(m.kind, m.source), language: "markdown", wrap: true, label: w.t("embedLabel", { name: m.name }), copyLabel: w.t("copyEmbed"), copiedLabel: w.t("copied"), keep: keepOf("source:", m.id) }),
    el("ui-text", { emphasis: "low", size: "small" }, [w.t("linkText", { link: markdownLink(m.name, m.id) })]),
  ];
}

/** The mode a mockup opens in: live for the `ui` kind, else its picture. */
export function defaultMode(kind: Kind): Mode {
  return kind === "ui" ? "live" : "picture";
}
