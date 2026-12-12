// The colour theme (Settings › Appearance): System, Light or Dark, kept per machine in
// localStorage, not in the backend. `<html data-theme>` carries an explicit choice; System leaves
// it off, and theme.css follows `prefers-color-scheme` by itself, live. public/theme-boot.js sets
// the attribute before the first paint, from the same key: keep the two in step.

import { createSignal } from "solid-js";
import { readStored, writeStored } from "./browserStorage";

/** localStorage's key; public/theme-boot.js reads it too. */
export const THEME_KEY = "papote.theme";

export const THEME_CHOICES = ["system", "light", "dark"] as const;
export type ThemeChoice = (typeof THEME_CHOICES)[number];
export type ThemeMode = "light" | "dark";

/** A stored value as a choice: anything unknown or absent is System. */
export function parseThemeChoice(value: unknown): ThemeChoice {
  return value === "light" || value === "dark" ? value : "system";
}

/** The `data-theme` an explicit choice sets; none for System. */
export function themeAttribute(choice: ThemeChoice): ThemeMode | null {
  return choice === "system" ? null : choice;
}

/** What the page shows: the choice, or the OS's for System. */
export function resolveMode(choice: ThemeChoice, systemDark: boolean): ThemeMode {
  if (choice !== "system") return choice;
  return systemDark ? "dark" : "light";
}

function readChoice(): ThemeChoice {
  return parseThemeChoice(readStored(THEME_KEY));
}

const DARK_QUERY = "(prefers-color-scheme: dark)";
const darkMedia = typeof matchMedia === "function" ? matchMedia(DARK_QUERY) : null;

const [choice, setChoice] = createSignal<ThemeChoice>(readChoice());
const [systemDark, setSystemDark] = createSignal(darkMedia?.matches ?? false);

/** The choice the Appearance page shows. */
export const themeChoice = choice;
/** Light or dark as drawn now, System resolved; follows the OS live. */
export const themeMode = (): ThemeMode => resolveMode(choice(), systemDark());

function apply(next: ThemeChoice): void {
  if (typeof document === "undefined") return;
  const attr = themeAttribute(next);
  if (attr) document.documentElement.dataset.theme = attr;
  else delete document.documentElement.dataset.theme;
}

/**
 * Draws the choice at once and saves it on this machine. Answers false when it could not be
 * saved (storage refused): it still holds until Papote closes.
 */
export function setThemeChoice(next: ThemeChoice): boolean {
  // The attribute first: effects on themeMode() run during the signal write and read the tokens.
  apply(next);
  setChoice(next);
  return writeStored(THEME_KEY, next === "system" ? null : next);
}

let started = false;

/** Applies the saved choice (again, after theme-boot.js) and follows the OS and other windows. */
export function startTheme(): void {
  if (started) return;
  started = true;
  apply(choice());
  darkMedia?.addEventListener("change", (e) => setSystemDark(e.matches));
  // Another window of this Papote changed it: the same machine, so the same choice.
  if (typeof window !== "undefined") {
    window.addEventListener("storage", (e) => {
      if (e.key !== THEME_KEY && e.key !== null) return;
      const next = readChoice();
      apply(next);
      setChoice(next);
    });
  }
}
