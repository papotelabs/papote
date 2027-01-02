// What the tab and the Dashboard panel draw for a {@link PhoneState}. The access key is only in the
// QR code's picture: no text, label or prop written here carries it (the address is shown without
// its `#key=…` fragment).

import { el, workspaceLink, type WireElement } from "@papote/plugin/view";
import type { PhoneState } from "./controller.ts";
import { hasCode, isFlagReason, originOf, type Pairing } from "./model.ts";
import { qrSvg } from "./qr.ts";
import type { Strings } from "./strings.ts";

/** The Settings page that holds the Remote backend flag. */
export const FLAG_PAGE = workspaceLink(["settings", "experimental", "features"]);

/** What the tab's controls call back. */
export interface Actions {
  retry: () => void;
  /** The switch was set to `checked`. */
  toggle: (checked: boolean) => void;
  /** Opens the tab (from the panel). */
  open: () => void;
}

/** The panel's code is drawn up to this wide: it fills the panel's column, whatever its width. */
const PANEL_CODE_PX = 640;
/** Pairs of the fingerprint on one line: 8 pairs are 23 characters, which fit a phone's width. */
const PAIRS_PER_LINE = 8;

/** The fingerprint on lines of whole pairs, so it wraps between pairs and is never cut. */
function fingerprintLines(fingerprint: string): WireElement {
  const pairs = fingerprint.split(":");
  const lines: WireElement[] = [];
  for (let i = 0; i < pairs.length; i += PAIRS_PER_LINE) {
    lines.push(el("ui-code", {}, [pairs.slice(i, i + PAIRS_PER_LINE).join(":")]));
  }
  return el("ui-stack", { gap: 1 }, lines);
}

/** The QR picture for the pairing's address, or the words that say it cannot be drawn. */
function code(s: Strings, url: string, target?: number): WireElement {
  try {
    return el("ui-svg", { svg: qrSvg(url, target), label: s.t("qrLabel"), zoom: false, fit: "width" });
  } catch {
    return el("ui-text", { size: "small", emphasis: "low" }, [s.t("noCode")]);
  }
}

function unavailable(s: Strings, p: Pairing, compact: boolean): WireElement {
  const why = p.reason ?? s.t("unavailableNoReason");
  const more = isFlagReason(p.reason) ? [el("ui-link", { href: FLAG_PAGE }, [s.t("openSettings")])] : [];
  return el("ui-empty", { icon: "smartphone", title: s.t("unavailable"), text: why, ...(compact ? { compact: true } : {}) }, more);
}

function addressLines(s: Strings, p: Pairing, url: string): WireElement[] {
  const shown = p.mode === "lan" && p.addresses.length > 1 ? p.addresses : [originOf(url)];
  return [
    el("ui-text", { size: "small", emphasis: "low" }, [s.t(shown.length > 1 ? "addresses" : "address")]),
    ...shown.map((a) => el("ui-code", {}, [a])),
  ];
}

/** The tab's page body. */
export function tabBody(s: Strings, state: PhoneState, act: Actions): WireElement {
  if (state.kind === "loading") return el("ui-empty", { title: s.t("reading") }, [el("ui-spinner", { label: s.t("reading") })]);
  if (state.kind === "failed") {
    return el("ui-empty", { title: s.t("notLoaded"), text: state.message }, [el("ui-button", { tone: "primary", icon: "refresh-cw" }, [s.t("retry")], { press: act.retry })]);
  }
  const p = state.pairing;
  if (!p.available) return unavailable(s, p, false);
  const parts: WireElement[] = [el("ui-text", {}, [s.t(p.mode === "lan" ? "introLan" : "introRemote")])];
  if (p.mode === "lan") {
    parts.push(el("ui-switch", { label: s.t("switchLabel"), checked: p.enabled, disabled: state.busy }, [], { change: ({ checked }) => act.toggle(checked) }));
  }
  if (hasCode(p) && p.url !== null) {
    parts.push(
      el("ui-callout", { tone: "warning", title: s.t("keyWarningTitle") }, [s.t("keyWarning")]),
      code(s, p.url),
      ...addressLines(s, p, p.url),
    );
    if (p.mode === "lan") {
      if (p.fingerprint !== null) {
        parts.push(el("ui-text", { size: "small", emphasis: "low" }, [s.t("fingerprint")]), fingerprintLines(p.fingerprint));
      }
      parts.push(el("ui-callout", { tone: "neutral", title: s.t("certTitle") }, [s.t("certNote")]));
    }
  } else if (p.mode === "remote") {
    parts.push(el("ui-text", { size: "small", emphasis: "low" }, [s.t("noCode")]));
  }
  return el("ui-stack", { gap: 3 }, parts);
}

/** The Dashboard panel's content: a small code and its address, or why there is none. */
export function panelBody(s: Strings, state: PhoneState, act: Actions): WireElement {
  if (state.kind === "loading") return el("ui-empty", { title: s.t("reading"), compact: true }, [el("ui-spinner", { label: s.t("reading") })]);
  if (state.kind === "failed") {
    return el("ui-empty", { title: s.t("notLoaded"), text: state.message, compact: true }, [el("ui-button", { icon: "refresh-cw" }, [s.t("retry")], { press: act.retry })]);
  }
  const p = state.pairing;
  if (!p.available) return unavailable(s, p, true);
  if (!hasCode(p) || p.url === null) {
    return el("ui-stack", { gap: 2 }, [
      el("ui-text", { size: "small", emphasis: "low" }, [s.t("panelOff")]),
      el("ui-button", { icon: "smartphone" }, [s.t("panelOpen")], { press: act.open }),
    ]);
  }
  return el("ui-stack", { gap: 2 }, [
    code(s, p.url, PANEL_CODE_PX),
    el("ui-text", { size: "small" }, [el("ui-code", {}, [originOf(p.url)])]),
    el("ui-button", { icon: "smartphone" }, [s.t("panelOpen")], { press: act.open }),
  ]);
}
