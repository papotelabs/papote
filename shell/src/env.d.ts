/// <reference types="vite/client" />

declare module "virtual:papote-dev-launch" {
  /** The dev sidecar's port (or `url`) and token, or `null` outside `pnpm dev`; checked by `parseLaunch`. */
  const launch: { port?: number; url?: string; token: string } | null;
  export default launch;
}
