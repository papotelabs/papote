// The card `git.show_changes` leaves in the conversation (`conversation.card`, kind `changes`;
// backend `show_tool.rs`): what is compared, in which folder, how many files and lines, the file
// it opens on, and **See diff**, which opens the Git tab's Review screen on it. Nothing opens until
// the person presses the button: an agent never moves the person's screen.
//
// - `context.data` is fixed once shown: the counts are those of the moment the agent asked, the
//   screen reads the change again when it opens.
// - Counts that are not whole (git's list of files cut, an untracked file too large to count) are
//   said to be a minimum, in a line under them.
// - The data is checked first (changesCardModel.ts); a card this version cannot read says so.
// Bundled into dist/views/changesCard.js by `pnpm build`.

import { ROOT_ID, el, insert, navigate, onEnvironmentChange, onInit, remove, send, type ElementNode } from "@papote/plugin/view";
import { asChangesCard, minimumTexts, whatText, whereText, type ChangesCard } from "./changesCardModel.ts";
import { words, type Words } from "./strings.ts";

let w: Words = words("en");
let card: ChangesCard | null = null;
let drawn = false;

function counts(c: ChangesCard): ElementNode {
  const facts: ElementNode[] = [el("ui-text", { size: "small" }, [w.plural("rv.files", c.files)])];
  if (c.added > 0) facts.push(el("ui-text", { size: "small", tone: "success" }, [w.t("rv.plus", { count: c.added })]));
  if (c.removed > 0) facts.push(el("ui-text", { size: "small", tone: "danger" }, [w.t("rv.minus", { count: c.removed })]));
  return el("ui-row", { gap: 2, align: "center", wrap: true }, facts);
}

function view(): ElementNode {
  const c = card;
  if (c === null) return el("ui-text", { emphasis: "low" }, [w.t("card.unreadable")]);
  const lines: ElementNode[] = [
    el("ui-stack", { gap: 0 }, [el("ui-text", { emphasis: "high" }, [whatText(w, c)]), el("ui-text", { size: "small", emphasis: "low" }, [whereText(w, c)])]),
    counts(c),
    ...minimumTexts(w, c).map((note) => el("ui-text", { size: "small", tone: "warning" }, [note])),
  ];
  if (c.path !== null) lines.push(el("ui-text", { size: "small", emphasis: "low", truncate: true }, [w.t("card.path", { path: c.path })]));
  lines.push(el("ui-row", {}, [el("ui-button", { tone: "primary", size: "small", icon: "file-diff" }, [w.t("card.open")], { press: () => navigate(c.href) })]));
  return el("ui-stack", { gap: 2 }, lines);
}

function draw(): void {
  const records = drawn ? [remove(ROOT_ID, 0)] : [];
  drawn = true;
  records.push(insert(ROOT_ID, 0, view()));
  send(...records);
}

onInit(({ data }, init) => {
  w = words(init.locale);
  card = asChangesCard(data);
  draw();
});

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  w = words(locale);
  draw();
});
