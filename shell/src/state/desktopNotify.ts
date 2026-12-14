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
// with the notification's tag and then brings the window to the front: the last `CLICKS_KEPT` tags
// are kept here with what their click does, and the event is heard from the first check, so a click
// on one shown before a reload is heard too. Any click, its tag known or not, is first told to
// `DesktopDeps.clicked`, before the window comes to the front and before its entry opens: the
// conversation open until then is not seen on the way (notifications.ts). An app built before the
// command refuses it: the notification is then the plugin's, and its click does nothing (the entry
// is in the bell).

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
   * front (in a browser) or heard in front (in the app, which sends the click first), and before
   * the entry opens.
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
  return isRecord(payload) && typeof payload.tag === "string";
}

export function createDesktopNotify(deps: DesktopDeps) {
  const [permission, setPermission] = createSignal<DesktopPermission>("checking");

  /** What a click on each of the app's last notifications does, by tag, oldest first. */
  const clicks = new Map<string, () => void>();
  let listening: Promise<void> | null = null;

  const keepClick = (tag: string, onClick: () => void): void => {
    clicks.delete(tag);
    clicks.set(tag, onClick);
    for (const oldest of clicks.keys()) {
      if (clicks.size <= CLICKS_KEPT) break;
      clicks.delete(oldest);
    }
  };

  /**
   * The app says a notification was clicked: told to `deps.clicked`, then its entry's click, once.
   * An unknown tag (one of the oldest, or shown before a reload) opens nothing.
   */
  const clicked = (payload: unknown): void => {
    if (!isClick(payload)) return;
    deps.clicked();
    const onClick = clicks.get(payload.tag);
    if (onClick === undefined) return;
    clicks.delete(payload.tag);
    onClick();
  };

  /** Hears the app's clicks, once; a listen that failed is tried again at the next check or notification. */
  const hearClicks = (bridge: TauriBridge): Promise<void> => {
    listening ??= bridge.listen(NOTIFICATION_CLICK_EVENT, clicked).then(() => undefined, () => { listening = null; });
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
    keepClick(note.tag, note.onClick);
    await hearClicks(bridge);
    try {
      await bridge.invoke(NOTIFY_CLICKABLE, { title: note.title, body: note.body, tag: note.tag });
    } catch {
      // An app built before the command (or a window it refuses): the plugin's, which reports no click.
      clicks.delete(note.tag);
      const options = note.body === null ? { title: note.title } : { title: note.title, body: note.body };
      await bridge.invoke(NOTIFY, { options });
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
        shown.close();
      };
      return true;
    } catch {
      // A browser that allows notifications only from a service worker (Chrome on Android) throws.
      return false;
    }
  };

  return { permission, check, request, show };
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

/** Tells `fn` of every click on a desktop notification, before the window comes to the front. */
export function onDesktopClick(fn: () => void): void {
  heardClick = fn;
}
