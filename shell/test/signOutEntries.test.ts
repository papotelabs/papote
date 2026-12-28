// @vitest-environment jsdom
// Sign out where Settings is out of reach (no workspace yet): the palette command and the top bar's
// button, both only in a browser tab that holds a session.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

const signedIn = vi.hoisted(() => ({ value: true }));
const signOutAndReload = vi.hoisted(() => vi.fn(() => Promise.resolve()));
const signOutEverywhereAndReload = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("../src/state/browserAuth", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/browserAuth")>();
  return { ...real, signedInBrowser: () => signedIn.value, signOutAndReload, signOutEverywhereAndReload };
});

import { sit } from "../src/state/signInStrings";
import { shellCommands } from "../src/state/shellCommands";
import { SignOutButton } from "../src/ui/frame/SignOutButton";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.replaceChildren();
  signOutAndReload.mockClear();
  signOutEverywhereAndReload.mockClear();
  signedIn.value = true;
});

const until = (check: () => boolean) => vi.waitFor(() => { expect(check()).toBe(true); });

describe("the palette's Sign out", () => {
  it("is listed in a signed-in browser tab, with or without a workspace, and signs out when run", async () => {
    for (const workspace of [null, "dev"]) {
      const command = shellCommands(workspace).find((c) => c.def.id === "signOut");
      expect(command?.def.title).toBe(sit("signOut"));
      expect(command?.def.palette).toBe(true);
      expect(command?.def.defaults).toEqual([]);
    }
    await shellCommands(null).find((c) => c.def.id === "signOut")?.run({}, "palette");
    expect(signOutAndReload).toHaveBeenCalledOnce();
  });

  it("lists Sign out everywhere beside it, and runs that one when picked", async () => {
    const command = shellCommands("dev").find((c) => c.def.id === "signOutEverywhere");
    expect(command?.def.title).toBe(sit("signOutEverywhere"));
    expect(command?.def.palette).toBe(true);
    expect(command?.def.defaults).toEqual([]);
    await command?.run({}, "palette");
    expect(signOutEverywhereAndReload).toHaveBeenCalledOnce();
    expect(signOutAndReload).not.toHaveBeenCalled();
  });

  it("is not listed in the desktop app or the dev server", () => {
    signedIn.value = false;
    expect(shellCommands(null).some((c) => c.def.id === "signOut" || c.def.id === "signOutEverywhere")).toBe(false);
  });
});

describe("the top bar's Sign out", () => {
  const mount = () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(SignOutButton, {}), host);
    return host;
  };

  it("is drawn in a signed-in browser tab, and signs out once however often it is pressed", async () => {
    const host = mount();
    const button = host.querySelector<HTMLButtonElement>("[data-action=sign-out-topbar]");
    expect(button?.textContent).toBe(sit("signOut"));
    // Under 44rem an icon: the words stay its name, for assistive software, and its tooltip.
    expect(button?.title).toBe(sit("signOut"));
    expect(button?.querySelector("svg")?.closest("[aria-hidden=true]")).not.toBeNull();
    expect(Array.from(button?.querySelectorAll("span") ?? []).find((s) => s.textContent === sit("signOut"))?.className).toContain("max-[44rem]:sr-only");
    button?.click();
    await until(() => button?.disabled === true);
    button?.click();
    expect(signOutAndReload).toHaveBeenCalledOnce();
  });

  it("is not drawn elsewhere", () => {
    signedIn.value = false;
    expect(mount().querySelector("[data-action=sign-out-topbar]")).toBeNull();
  });
});
