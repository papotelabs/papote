// A desktop notification clicked while another conversation is open (state/notifications.ts): the
// conversation open then is not seen until the click is resolved, and the entry clicked leaves the bell.

import { describe, expect, it, vi } from "vitest";
import { eachFromScratch, entry, fakes as h, needs, notificationClicked, notifications, personPresses, push, signals, stay, take } from "./notificationsHarness";

const { SEEN_AFTER_FRONT_MS } = notifications;

eachFromScratch();

// The app says which notification was clicked, then brings the window in front (notify_click.rs);
// in a browser the click is told before the focus too (desktopNotify.ts). Conversation `c_a` is
// open; the notification is about `c_5`.
describe("a desktop notification's click while another conversation is open", () => {
  /** Papote behind, `c_a` open with an unread entry, a needs-you about `c_5` shown on the desktop. */
  const awayWithA = () => {
    const s = signals();
    s.setFront(false);
    s.setOnScreen("c_a");
    s.setEntries([entry("n_a", "c_a")]);
    push(needs("n_b"));
    expect(take()).toEqual(["receive n_b"]);
    return s;
  };

  it("the click before the focus, its tag known: reads its conversation, never the one open", () => {
    vi.stubGlobal("window", { location: { pathname: "/w/dev/files", search: "?c=c_a" } });
    const s = awayWithA();
    notificationClicked();
    h.desktop[0]?.onClick();
    expect(h.navigated).toEqual(["/w/dev/files?c=c_5"]);
    // The router's part, played here.
    s.setOnScreen("c_5");
    expect(take()).toEqual(["dismiss n_b"]);
    s.setFront(true);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS * 3);
    expect(take()).toEqual(["dismissConversation c_5"]);
    expect(h.dismissed).not.toContain("n_a");
    vi.unstubAllGlobals();
  });

  it("the focus heard before the click, within the wait: the same", () => {
    vi.stubGlobal("window", { location: { pathname: "/w/dev/files", search: "?c=c_a" } });
    const s = awayWithA();
    s.setFront(true);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS - 1);
    expect(take()).toEqual([]);
    notificationClicked();
    h.desktop[0]?.onClick();
    s.setOnScreen("c_5");
    expect(take()).toEqual(["dismiss n_b"]);
    stay();
    expect(take()).toEqual(["dismissConversation c_5"]);
    expect(h.dismissed).not.toContain("n_a");
    vi.unstubAllGlobals();
  });

  it("a tag no longer known opens nothing and reads nothing, until the person presses in the window", () => {
    const s = awayWithA();
    notificationClicked();
    s.setFront(true);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS * 10);
    expect(take()).toEqual([]);
    expect(h.dismissed).toEqual([]);
    personPresses();
    expect(take()).toEqual(["dismissConversation c_a"]);
    expect(h.dismissed).toEqual(["n_a"]);
  });

  it("the click is resolved when Papote leaves the front: a later return reads what is open", () => {
    const s = awayWithA();
    notificationClicked();
    s.setFront(true);
    stay();
    s.setFront(false);
    s.setFront(true);
    expect(take()).toEqual([]);
    stay();
    expect(take()).toEqual(["dismissConversation c_a"]);
  });

  it("a click just after leaving from a plugin's frame, unheard yet, keeps its hold", () => {
    const s = signals();
    s.setFront(false);
    s.setOnScreen("c_a");
    s.setEntries([entry("n_a", "c_a")]);
    push(needs("n_b"));
    // The person comes back into a plugin's frame (heard by asking) and stays...
    h.frontNow = true;
    s.hear(true);
    stay();
    take();
    h.dismissed.length = 0;
    // ...then leaves for another program: the window hears no blur from inside the frame.
    h.frontNow = false;
    notificationClicked();
    // The next ask hears it, then the app brings the window to the front.
    s.hear(false);
    s.setFront(true);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS * 10);
    expect(take()).toEqual([]);
    expect(h.dismissed).not.toContain("n_a");
  });

  it("a click about the conversation open reads it", () => {
    vi.stubGlobal("window", { location: { pathname: "/w/dev/files", search: "?c=c_5" } });
    const s = signals();
    s.setFront(false);
    s.setOnScreen("c_5");
    push(needs("n_5"));
    take();
    notificationClicked();
    h.desktop[0]?.onClick();
    expect(take()).toEqual(["dismiss n_5"]);
    s.setFront(true);
    stay();
    expect(take()).toEqual(["dismissConversation c_5"]);
    vi.unstubAllGlobals();
  });

  it("with no click, a window that leaves again within the wait reads nothing; one that stays reads what is open", () => {
    const s = signals();
    s.setFront(false);
    s.setOnScreen("c_a");
    s.setEntries([entry("n_a", "c_a")]);
    s.setFront(true);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS - 1);
    s.setFront(false);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS * 3);
    expect(take()).toEqual([]);

    s.setFront(true);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS - 1);
    expect(take()).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(take()).toEqual(["dismissConversation c_a"]);
    expect(h.dismissed).toEqual(["n_a"]);
  });
});
