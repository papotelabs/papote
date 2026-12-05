// Whether panels animate as they collapse and open (Settings › Appearance › Animate panels), kept
// per machine in localStorage like the theme, on by default. Off, `<html data-panel-motion="off">`
// zeroes the panel durations base.css defines (`--panel-dur`, `--panel-fade`), so every panel that
// reads them opens and closes at once; reduced motion keeps only the fade, by CSS alone.

import { createSignal } from "solid-js";
import { readStored, writeStored } from "./browserStorage";

/** localStorage's key: "off" when the person turned it off; absent is on. */
export const PANEL_MOTION_KEY = "papote.panel-motion";

/** A stored value as the setting: only "off" turns it off. */
export function parsePanelMotion(value: unknown): boolean {
  return value !== "off";
}

/** The `data-panel-motion` the setting puts on `<html>`: "off", or none when on. */
export function panelMotionAttribute(on: boolean): "off" | null {
  return on ? null : "off";
}

const [on, setOn] = createSignal(parsePanelMotion(readStored(PANEL_MOTION_KEY)));

/** The setting as the Appearance page shows it. */
export const animatePanels = on;

function apply(next: boolean): void {
  if (typeof document === "undefined") return;
  const attr = panelMotionAttribute(next);
  if (attr) document.documentElement.dataset.panelMotion = attr;
  else delete document.documentElement.dataset.panelMotion;
}

/** Applies at once and saves it on this machine; false when it could not be saved (it still holds until Papote closes). */
export function setAnimatePanels(next: boolean): boolean {
  setOn(next);
  apply(next);
  return writeStored(PANEL_MOTION_KEY, next ? null : "off");
}

/** A CSS time ("180ms", "0.2s", "0s") in milliseconds; 0 for anything else. */
export function cssTimeMs(value: string): number {
  const m = /^\s*(-?[\d.]+)(ms|s)\s*$/.exec(value);
  if (!m) return 0;
  const n = Number.parseFloat(m[1] ?? "");
  if (!Number.isFinite(n) || n <= 0) return 0;
  return m[2] === "s" ? n * 1000 : n;
}

/** How long a panel takes to collapse or open now, in ms: 0 with the setting off. */
export function panelMotionMs(): number {
  if (typeof document === "undefined" || typeof getComputedStyle !== "function") return 0;
  const style = getComputedStyle(document.documentElement);
  return Math.max(cssTimeMs(style.getPropertyValue("--panel-dur")), cssTimeMs(style.getPropertyValue("--panel-fade")));
}

/** Runs `then` once a panel has finished collapsing or opening: at once when panels do not animate. */
export function afterPanelMotion(then: () => void): void {
  const ms = panelMotionMs();
  if (ms === 0) then();
  else setTimeout(then, ms);
}

let started = false;

/** Applies the saved setting and follows another window of this Papote changing it. */
export function startPanelMotion(): void {
  if (started) return;
  started = true;
  apply(on());
  if (typeof window === "undefined") return;
  window.addEventListener("storage", (e) => {
    if (e.key !== PANEL_MOTION_KEY && e.key !== null) return;
    const next = parsePanelMotion(readStored(PANEL_MOTION_KEY));
    setOn(next);
    apply(next);
  });
}
