// Whether this browser can be alerted by Web Push, and why not when it cannot, as the person can
// act on it: no HTTPS, an iPhone or iPad where Papote is not on the Home Screen (iOS 16.4 and later
// give push to Home Screen web apps only) or whose iOS is older, notifications blocked for the
// site, or a browser without push. Pure but for `deviceFacts`, which reads the browser.

/** Why this device cannot be alerted, on its own side. */
export type DeviceBlock = "no-https" | "ios-install" | "ios-old" | "no-push" | "blocked";

/** What decides it, read from the browser (tests give them). */
export interface DeviceFacts {
  /** `isSecureContext`: HTTPS, or this machine. */
  secure: boolean;
  userAgent: string;
  /** `navigator.maxTouchPoints`: an iPad asks for desktop sites with a Mac's user agent. */
  maxTouchPoints: number;
  /** Opened from the Home Screen (`display-mode: standalone`, or Safari's `navigator.standalone`). */
  standalone: boolean;
  hasServiceWorker: boolean;
  hasPushManager: boolean;
  /** The page's notification permission; null where there is no `Notification`. */
  permission: NotificationPermission | null;
}

/** An iOS or iPadOS version read from the user agent, or `"ipad"` for an iPad that does not say it. */
export type IosVersion = { major: number; minor: number } | "ipad";

/** The iOS this browser runs on, or null when it is not an iPhone, iPad or iPod. */
export function iosVersion(userAgent: string, maxTouchPoints: number): IosVersion | null {
  const ios = /\b(iPhone|iPad|iPod)\b/.test(userAgent);
  // iPadOS asks for desktop sites as a Mac; only a touch screen tells it apart.
  const desktopIpad = !ios && /\bMacintosh\b/.test(userAgent) && maxTouchPoints > 1;
  if (!ios && !desktopIpad) return null;
  const m = /\bOS (\d+)[_.](\d+)/.exec(userAgent);
  if (m === null) return "ipad";
  return { major: Number(m[1]), minor: Number(m[2]) };
}

/** iOS 16.4 brought Web Push to Home Screen web apps. */
function before164(v: IosVersion): boolean {
  return v !== "ipad" && (v.major < 16 || (v.major === 16 && v.minor < 4));
}

/** Why this device cannot be alerted; null when nothing on its side stops it. */
export function deviceBlock(f: DeviceFacts): DeviceBlock | null {
  if (!f.secure) return "no-https";
  const ios = iosVersion(f.userAgent, f.maxTouchPoints);
  if (ios !== null && before164(ios)) return "ios-old";
  if (ios !== null && !f.standalone) return "ios-install";
  if (!f.hasServiceWorker || !f.hasPushManager || f.permission === null) return "no-push";
  if (f.permission === "denied") return "blocked";
  return null;
}

/** The facts as this page's browser gives them. */
export function deviceFacts(): DeviceFacts {
  const nav = typeof navigator === "undefined" ? null : navigator;
  const n = (globalThis as { Notification?: { permission?: unknown } }).Notification;
  const permission = n !== undefined && typeof n.permission === "string" ? (n.permission as NotificationPermission) : null;
  let standalone = (nav as { standalone?: unknown } | null)?.standalone === true;
  try {
    standalone ||= typeof matchMedia === "function" && matchMedia("(display-mode: standalone)").matches;
  } catch {
    // No media queries: as the browser said.
  }
  return {
    secure: typeof isSecureContext === "boolean" && isSecureContext,
    userAgent: nav?.userAgent ?? "",
    maxTouchPoints: nav?.maxTouchPoints ?? 0,
    standalone,
    hasServiceWorker: nav !== null && "serviceWorker" in nav,
    hasPushManager: "PushManager" in globalThis,
    permission,
  };
}
