// The header's alert chip (mockup monitor-plugin, `culprit.html`: the amber badge in `.mo-head`):
// "Memory over 25% since 14:57" while an alert holds, the first one with "+N" for the others.
// Its words are the pages' alert rules (`pages/alerts/text.ts`) with the time the alert started.

import { el, type ElementNode } from "@papote/plugin/view";
import type { Alerts } from "./shared/answers.ts";
import type { Formats } from "./shared/format.ts";
import { Holder, LiveText, type Drawn } from "./shared/live.ts";
import type { SharedWords } from "./shared/strings.ts";
import { alertWords, type AlertWords } from "./pages/alerts/strings.ts";
import { rule } from "./pages/alerts/text.ts";

export interface ChipEnv {
  readonly alerts: Alerts | null;
  readonly words: SharedWords;
  readonly formats: Formats;
}

/** The chip's words, or null while no alert holds. */
export function chipText(env: ChipEnv, aw: AlertWords): string | null {
  const alerts = env.alerts;
  const first = alerts?.active[0];
  if (!alerts || !first) return null;
  const text = env.words.t("alertSince", { alert: rule(first.id, alerts.settings, false, env.formats, aw), time: env.formats.time(first.since) });
  const more = alerts.active.length - 1;
  return more > 0 ? `${text} ${env.words.t("alertMore", { count: String(more) })}` : text;
}

/** The part that holds the chip: nothing while no alert holds. */
export class AlertChip {
  readonly node: ElementNode<"ui-stack">;
  private readonly holder = new Holder<ChipEnv>();
  private readonly aw: AlertWords;

  constructor(locale: string) {
    this.aw = alertWords(locale);
    this.node = this.holder.node;
  }

  update(env: ChipEnv) {
    const text = chipText(env, this.aw);
    return this.holder.show(text === null ? "none" : "chip", () => (text === null ? nothing() : chip(this.aw)), env);
  }
}

const nothing = (): Drawn<ChipEnv> => ({ node: el("ui-stack", { gap: 0 }), update: () => [] });

function chip(aw: AlertWords): Drawn<ChipEnv> {
  const label = new LiveText("");
  const node = el("ui-badge", { icon: "triangle-alert", tone: "warning" }, [label.node]);
  return { node, update: (e) => label.set(chipText(e, aw) ?? "") };
}
