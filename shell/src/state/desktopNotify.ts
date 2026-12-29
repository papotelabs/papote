// Desktop notifications while Papote is not in front (row 190). In a browser: the Web Notification
// API. In the desktop app: Tauri's notification plugin (tauri-plugin-notification) for the
// permission, through its own commands, never through the `Notification` its script puts in the
// page: on Windows that script sets `Notification.permission` to "denied" at load (it compares
// "default" with "granted"), while the plugin's `is_permission_granted` answers true, so reading
// the page's `Notification` would show "blocked" and never offer Allow. Without the plugin the app
// says it needs an update. The permission is asked from Settings › Notifications only (a press),
// never on load.
//
// A click on the notification opens its entry (`DesktopNote.onClick`). In a browser the
// notification's own `onclick` says it. In the app the plugin's desktop side sends no click back
// (2.4.0), so the notification is shown by the app's own command, `notify_clickable`
// (crates/papote-app/src/notify_click.rs), which on a click sends `papote://notification-click`
// with the notification's tag and the click's number, and waits for the page's
// `notification_click_ack` of that number before it brings the window to the front (1.5 s at
// most; the late ack of an older click does not focus for a newer one): the last `CLICKS_KEPT`
// tags are kept here with what their click does, and the event is heard from the first check, so
// a click on one shown before a reload is heard too. Any click, its tag known or not, is first
// told to `DesktopDeps.clicked`, then acknowledged, then its entry opens: the conversation open
// until then is held before the window comes to the front, so it is not seen on the way
// (notifications.ts). An app built before the ack refuses it and has focused already. An app
// built before `notify_clickable` refuses that too, and a page that could not hear the clicks does
// not ask for it: the notification is then the plugin's, and its click does nothing (the entry is
// in the bell).
//
// An entry read leaves the system's notification centre: `withdraw(tags)` asks the app's
// `notification_remove` (an app built before it refuses: ignored) or, in a browser, closes the
// `Notification`s kept by tag (the last `CLICKS_KEPT`, dropped on close or click).
//
// An entry that reacts while Papote is behind keeps the taskbar button lit: `requestAttention()`
// asks the app's `request_attention`, which flashes it until the window is focused (and does
// nothing when it is focused already). An app built before it refuses: ignored. In a browser
// there is nothing to ask.

import type { NotificationClick } from "@bindings/NotificationClick";
import { createSignal } from "solid-js";
import { isRecord } from "../api/patch";
import { isTauri } from "./external";
import { tauriBridge, type TauriBridge } from "./tauriBridge";

/** What desktop notifications can do here. `app-missing`: the desktop app lacks the plugin. */
export type DesktopPermission = "granted" | "default" | "denied" | "unsupported" | "app-missing" | "checking";

export interface NotificationCtor {
  readonly permission: NotificationPermission;
  requestPermission(): Promise<NotificationPermission>;
  new (title: string, options?: NotificationOptions): Notification;
}

export interface DesktopNote {
  title: string;
  body: string | null;
  /**
   * One per entry. In a browser the system replaces an older notification with the same tag; in
   * the app it names the notification in the click sent back.
   */
  tag: string;
  /**
   * The person clicked the notification, in a browser or in the app (on Windows; elsewhere, and
   * in an app built before `notify_clickable`, no click is reported). `DesktopDeps.clicked` was
   * told first.
   */
  onClick: () => void;
}

export interface DesktopDeps {
  /** Inside the desktop app. */
  inApp: () => boolean;
  bridge: () => Promise<TauriBridge>;
  /** The page's Web Notification API; null when there is none. */
  web: () => NotificationCtor | null;
  /** Brings Papote's window to the front (a browser notification's click). */
  focus: () => void;
  /**
   * A notification was clicked, its tag known or not: told before the window is brought to the
   * front (in a browser, and in the app, which waits for `notification_click_ack`), and before the
   * entry opens.
   */
  clicked: () => void;
}

const IS_GRANTED = "plugin:notification|is_permission_granted";
const REQUEST = "plugin:notification|request_permission";
const NOTIFY = "plugin:notification|notify";
/** The app's own command: `{ title, body, tag }`; the notification, and its click sent back. */
const NOTIFY_CLICKABLE = "notify_clickable";
/** The event a click on such a notification sends the window, with a `NotificationClick`. */
export const NOTIFICATION_CLICK_EVENT = "papote://notification-click";
/** The page's answer to such a click, once it is told: the app brings the window to the front then. */
export const NOTIFICATION_CLICK_ACK = "notification_click_ack";
/** The app's own command: `{ tags }`; removes the Windows toasts shown with those tags. */
const NOTIFICATION_REMOVE = "notification_remove";
/** The app's own command, no arguments: flashes the taskbar button until the window is focused. */
const REQUEST_ATTENTION = "request_attention";
/** How many of the app's notifications keep what their click does: the newest ones. */
export const CLICKS_KEPT = 50;

/** The plugin's `is_permission_granted` answer: true, false, or null while never asked. */
function fromGranted(answer: unknown): DesktopPermission {
  if (answer === true) return "granted";
  if (answer === false) return "denied";
  return "default";
}

/** The plugin's `request_permission` answer: "granted", "denied", "prompt" or "prompt-with-rationale". */
function fromRequest(answer: unknown): DesktopPermission {
  if (answer === "granted") return "granted";
  if (answer === "denied") return "denied";
  return "default";
}

function isClick(payload: unknown): payload is NotificationClick {
  return isRecord(payload) && typeof payload.tag === "string" && typeof payload.click === "number";
}

export function createDesktopNotify(deps: DesktopDeps) {
  const [permission, setPermission] = createSignal<DesktopPermission>("checking");

  /** What a click on each of the app's last notifications does, by tag, oldest first. */
  const clicks = new Map<string, () => void>();
  /** Hearing the app's clicks: whether the listen took; null before it, or after one that failed. */
  let listening: Promise<boolean> | null = null;

  /** The browser notifications shown, by tag, oldest first: the last `CLICKS_KEPT`. */
  const webShown = new Map<string, Notification>();

  const keepShown = (tag: string, shown: Notification): void => {
    webShown.delete(tag);
    webShown.set(tag, shown);
    shown.onclose = () => {
      if (webShown.get(tag) === shown) webShown.delete(tag);
    };
    for (const oldest of webShown.keys()) {
      if (webShown.size <= CLICKS_KEPT) break;
      webShown.delete(oldest);
    }
  };

  const keepClick = (tag: string, onClick: () => void): void => {
    clicks.delete(tag);
    clicks.set(tag, onClick);
    for (const oldest of clicks.keys()) {
      if (clicks.size <= CLICKS_KEPT) break;
      clicks.delete(oldest);
    }
  };

  /**
   * The app says a notification was clicked: told to `deps.clicked` (the hold is recorded), then
   * acknowledged with its number, so the app brings the window to the front only now, then its
   * entry's click, once. An unknown tag (one of the oldest, or shown before a reload) opens nothing.
   * An ack refused is an app built before it, which has focused the window by itself.
   */
  const clicked = (bridge: TauriBridge, payload: unknown): void => {
    if (!isClick(payload)) return;
    deps.clicked();
    bridge.invoke(NOTIFICATION_CLICK_ACK, { click: payload.click }).catch(() => undefined);
    const onClick = clicks.get(payload.tag);
    if (onClick === undefined) return;
    clicks.delete(payload.tag);
    onClick();
  };

  /**
   * Hears the app's clicks, once; answers whether it does. A listen that failed is tried again at
   * the next check or notification.
   */
  const hearClicks = (bridge: TauriBridge): Promise<boolean> => {
    listening ??= bridge.listen(NOTIFICATION_CLICK_EVENT, (payload) => { clicked(bridge, payload); }).then(
      () => true,
      () => {
        listening = null;
        return false;
      },
    );
    return listening;
  };

  /** Reads where things stand, asking nothing; in the app, starts hearing the clicks. */
  const check = async (): Promise<DesktopPermission> => {
    let now: DesktopPermission;
    if (deps.inApp()) {
      try {
        const bridge = await deps.bridge();
        void hearClicks(bridge);
        now = fromGranted(await bridge.invoke<unknown>(IS_GRANTED));
      } catch {
        now = "app-missing";
      }
    } else {
      const N = deps.web();
      now = N === null ? "unsupported" : N.permission;
    }
    setPermission(now);
    return now;
  };

  /** Asks for the permission; only from a press (the settings page). */
  const request = async (): Promise<DesktopPermission> => {
    if (permission() === "app-missing") return check();
    try {
      let answer: DesktopPermission;
      if (deps.inApp()) {
        answer = fromRequest(await (await deps.bridge()).invoke<unknown>(REQUEST));
      } else {
        const N = deps.web();
        if (N === null) return await check();
        answer = await N.requestPermission();
      }
      setPermission(answer);
      return answer;
    } catch {
      return check();
    }
  };

  const showInApp = async (note: DesktopNote): Promise<void> => {
    const bridge = await deps.bridge();
    const plain = () => {
      const options = note.body === null ? { title: note.title } : { title: note.title, body: note.body };
      return bridge.invoke(NOTIFY, { options });
    };
    // Its click would reach nobody: never shown as clickable.
    if (!(await hearClicks(bridge))) {
      await plain();
      return;
    }
    keepClick(note.tag, note.onClick);
    try {
      await bridge.invoke(NOTIFY_CLICKABLE, { title: note.title, body: note.body, tag: note.tag });
    } catch {
      // An app built before the command (or a window it refuses): the plugin's, which reports no click.
      clicks.delete(note.tag);
      await plain();
    }
  };

  /** Shows one, when the permission is granted; answers whether it was handed to the system. */
  const show = (note: DesktopNote): boolean => {
    if (permission() !== "granted") return false;
    if (deps.inApp()) {
      void showInApp(note).catch(() => undefined);
      return true;
    }
    const N = deps.web();
    if (N === null) return false;
    try {
      const shown = new N(note.title, { tag: note.tag, ...(note.body === null ? {} : { body: note.body }) });
      shown.onclick = () => {
        deps.clicked();
        deps.focus();
        note.onClick();
        if (webShown.get(note.tag) === shown) webShown.delete(note.tag);
        shown.close();
      };
      keepShown(note.tag, shown);
      return true;
    } catch {
      // A browser that allows notifications only from a service worker (Chrome on Android) throws.
      return false;
    }
  };

  /**
   * Takes back the notifications of these tags from the system's notification centre (their entries
   * were read). In the app: the `notification_remove` command, an app built before it refusing it
   * unheard; in a browser: closes the ones kept. Unknown tags and an empty list do nothing.
   */
  const withdraw = (tags: string[]): void => {
    if (tags.length === 0) return;
    if (deps.inApp()) {
      void deps
        .bridge()
        .then((bridge) => bridge.invoke(NOTIFICATION_REMOVE, { tags }))
        .catch(() => undefined);
      return;
    }
    for (const tag of tags) {
      const shown = webShown.get(tag);
      if (shown === undefined) continue;
      webShown.delete(tag);
      try {
        shown.close();
      } catch {
        // Already gone.
      }
    }
  };

  /** In the app, flashes the taskbar button until the window is focused; a refusal is ignored. */
  const requestAttention = (): void => {
    if (!deps.inApp()) return;
    void deps
      .bridge()
      .then((bridge) => bridge.invoke(REQUEST_ATTENTION))
      .catch(() => undefined);
  };

  return { permission, check, request, show, withdraw, requestAttention };
}

function webNotification(): NotificationCtor | null {
  const n = (globalThis as { Notification?: unknown }).Notification;
  return typeof n === "function" ? (n as NotificationCtor) : null;
}

/** What a click on any desktop notification tells first; set by the notifications (notifications.ts). */
let heardClick: () => void = () => undefined;

const desktop = createDesktopNotify({
  inApp: isTauri,
  bridge: tauriBridge,
  web: webNotification,
  focus: () => { window.focus(); },
  clicked: () => { heardClick(); },
});

/** The permission as the settings page shows it. */
export const desktopPermission = desktop.permission;
export const checkDesktopPermission = desktop.check;
export const requestDesktopPermission = desktop.request;
export const showDesktop = desktop.show;
export const withdrawDesktop = desktop.withdraw;
export const requestAttention = desktop.requestAttention;

/** Tells `fn` of every click on a desktop notification, before the window comes to the front. */
export function onDesktopClick(fn: () => void): void {
  heardClick = fn;
}
