// @vitest-environment jsdom
// A click on a pushed notification with no Papote window open opens a new one at the entry's place
// (src/push/click.ts). A new window has no session (sessionStorage is per tab), so it shows the
// sign-in screen first: main.tsx draws it in place, changing no address, and the shell starts on
// the address the window opened with. What could still move it is the restore of the last place at
// a fresh start (state/placeMemory.ts): it must leave a notification's address alone.

import { beforeEach, describe, expect, it } from "vitest";
import { placeUrl } from "../src/push/click";
import { noteOf } from "../src/push/note";
import { LAST_PLACE_KEY, restoreLastPlace } from "../src/state/placeMemory";

beforeEach(() => {
  sessionStorage.clear();
  localStorage.clear();
  localStorage.setItem(LAST_PLACE_KEY, "/w/elsewhere?c=c_9");
});

/** The window the worker opens for a push: its address, as the new page starts on it. */
function openAt(payload: Parameters<typeof noteOf>[0]): void {
  const url = new URL(placeUrl(noteOf(payload).click.href, location.origin));
  history.replaceState(null, "", url.pathname + url.search + url.hash);
}

describe("a window opened by a notification's click", () => {
  it("(a fresh start at Home does go back to the place left)", () => {
    history.replaceState(null, "", "/");
    restoreLastPlace();
    expect(location.pathname + location.search).toBe("/w/elsewhere?c=c_9");
  });

  it("keeps the conversation's address through a fresh start, whatever place was left last", () => {
    openAt({ v: 1, id: "n_1", kind: "needs-you", workspace: "dev", conversation: "c_5", title: "Plan" });
    restoreLastPlace();
    expect(location.pathname + location.search).toBe("/w/dev?c=c_5");
  });

  it("keeps a conversation outside any workspace, and a plugin's Activity", () => {
    openAt({ v: 1, id: "n_1", kind: "turn-finished", conversation: "c_7", title: "Fix" });
    restoreLastPlace();
    expect(location.pathname + location.search).toBe("/?c=c_7");
    sessionStorage.clear();
    openAt({ v: 1, id: "n_2", kind: "notice", workspace: "dev", title: "Run exited" });
    restoreLastPlace();
    expect(location.pathname + location.search).toBe("/w/dev?rpane=activity");
  });
});
