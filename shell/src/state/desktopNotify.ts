// Desktop notifications while Papote is not in front (row 190). In a browser: the Web Notification
// API. In the desktop app: Tauri's notification plugin (tauri-plugin-notification), through its own
// commands, never through the `Notification` its script puts in the page: on Windows that script
// sets `Notification.permission` to "denied" at load (it compares "default" with "granted"), while
// the plugin's `is_permission_granted` answers true, so reading the page's `Notification` would
// show "blocked" and never offer Allow. Without the plugin the app says it needs an update. The
// permission is asked from Settings › Notifications only (a press), never on load.
//
// In the app a click on the system's notification does nothing: the plugin's desktop side sends
// no click back (2.4.0), so the entry is opened from the bell or its toast.

import { createSignal } from "solid-js";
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
  /** One per entry: the system replaces an older notification with the same tag (browser only). */
  tag: string;
  /** Browser only: the app's notifications report no click. */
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
}

const IS_GRANTED = "plugin:notification|is_permission_granted";
const REQUEST = "plugin:notification|request_permission";
const NOTIFY = "plugin:notification|notify";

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

export function createDesktopNotify(deps: DesktopDeps) {
  const [permission, setPermission] = createSignal<DesktopPermission>("checking");

  /** Reads where things stand, asking nothing. */
  const check = async (): Promise<DesktopPermission> => {
    let now: DesktopPermission;
    if (deps.inApp()) {
      try {
        now = fromGranted(await (await deps.bridge()).invoke<unknown>(IS_GRANTED));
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

  /** Shows one, when the permission is granted; answers whether it was handed to the system. */
  const show = (note: DesktopNote): boolean => {
    if (permission() !== "granted") return false;
    if (deps.inApp()) {
      const options = note.body === null ? { title: note.title } : { title: note.title, body: note.body };
      void deps.bridge().then((b) => b.invoke(NOTIFY, { options })).catch(() => undefined);
      return true;
    }
    const N = deps.web();
    if (N === null) return false;
    try {
      const shown = new N(note.title, { tag: note.tag, ...(note.body === null ? {} : { body: note.body }) });
      shown.onclick = () => {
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

const desktop = createDesktopNotify({
  inApp: isTauri,
  bridge: tauriBridge,
  web: webNotification,
  focus: () => { window.focus(); },
});

/** The permission as the settings page shows it. */
export const desktopPermission = desktop.permission;
export const checkDesktopPermission = desktop.check;
export const requestDesktopPermission = desktop.request;
export const showDesktop = desktop.show;
