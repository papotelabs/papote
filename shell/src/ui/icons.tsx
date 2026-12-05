// The shell's own line icons, inline SVG as the mockup draws them (Lucide paths, lib/look.ts's SICO).

import type { JSX } from "solid-js";
import { SICO } from "./lib/look";

function Svg(props: { class?: string; children: JSX.Element }) {
  return (
    <svg class={props.class ?? SICO} viewBox="0 0 24 24" aria-hidden="true">
      {props.children}
    </svg>
  );
}

export function BubbleIcon(props: { class?: string }) {
  return (
    <Svg class={props.class}>
      <path d="M5 4h14a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H9l-5 4V5a1 1 0 0 1 1-1z" />
      <path d="M8 9h8M8 12h5" />
    </Svg>
  );
}

export function HomeIcon(props: { class?: string }) {
  return (
    <Svg class={props.class}>
      <path d="M3 11 12 4l9 7M5 10v10h14V10" />
    </Svg>
  );
}

export function PageIcon(props: { class?: string }) {
  return (
    <Svg class={props.class}>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="M3 10h18M9 4v16" />
    </Svg>
  );
}

/** Settings: Lucide's settings cog, as the mockup's top bar draws it (.ico-gear). */
export function GearIcon(props: { class?: string }) {
  return (
    <Svg class={props.class}>
      <path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" />
      <circle cx="12" cy="12" r="3" />
    </Svg>
  );
}

/** Search: Lucide's search, as the mockup's search fields draw it. */
export function SearchIcon(props: { class?: string }) {
  return (
    <Svg class={props.class}>
      <circle cx="11" cy="11" r="6" />
      <path d="m20 20-4.5-4.5" />
    </Svg>
  );
}

/** Activity: Lucide's activity pulse, as the mockup's right toolbar draws it. */
export function ActivityIcon(props: { class?: string }) {
  return (
    <Svg class={props.class}>
      <path d="M22 12h-4l-3 9L9 3l-3 9H2" />
    </Svg>
  );
}
