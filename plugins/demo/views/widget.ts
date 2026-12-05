// The demo's widget for `shell.widget` (`demo.lastroll`): the last roll as one line, placed by any
// view with `<ui-slot slot="shell.widget" contribution="demo.lastroll" context={{ label }}>`; the
// Dice tab places it. Its one prop, `label` (a string, declared in plugin.json), arrives as the
// context of `init` and again through `onContext` when the placing view changes it. The shell
// drops any other key and a `label` that is not text before it gets here. Rolls come from the
// backend's `rolled` event, as in the tab. Bundled into dist/views/widget.js by `pnpm build`.

import {
  ROOT_ID, call, el, insert, onContext, onInit, onViewEvent, send, setText, text,
} from "@papote/plugin/view";
import { ROLLED, type History } from "../shared/types.ts";
import { isHistory } from "./checks.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let label = "";
let page: ReturnType<typeof build> | null = null;

/** The `label` prop, or the widget's own default when it is absent. */
const labelOf = (props: unknown): string =>
  typeof props === "object" && props !== null && "label" in props && typeof props.label === "string" ? props.label : s.t("widgetLabel");

function build() {
  const heading = text(label);
  const total = text("…");
  const root = el("ui-row", { gap: 2, align: "center" }, [
    el("ui-text", { emphasis: "low", size: "small" }, [heading]),
    el("ui-text", { emphasis: "high" }, [total]),
  ]);
  return { root, heading, total };
}

function draw(history: History): void {
  const newest = history.recent[0];
  if (page) send(setText(page.total, newest ? s.t("widgetTotal", { total: newest.total }) : s.t("panelNone")));
}

async function refresh(): Promise<void> {
  try {
    const history = await call<unknown>("history");
    if (isHistory(history)) draw(history);
  } catch {
    if (page) send(setText(page.total, s.t("widgetUnavailable")));
  }
}

onViewEvent(ROLLED, async (data) => {
  if (isHistory(data)) draw(data);
  else await refresh();
});

// The placing view changed the props: the label follows.
onContext((props) => {
  label = labelOf(props);
  if (page) send(setText(page.heading, label));
});

onInit(async (props, init) => {
  s = strings(init.locale);
  label = labelOf(props);
  page = build();
  send(insert(ROOT_ID, 0, page.root));
  await refresh();
});
