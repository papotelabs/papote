/// <reference types="vite/client" />

declare module "virtual:papote-dev-launch" {
  /** The dev sidecar's port and token, or `null` outside `pnpm dev`. */
  const launch: { port: number; token: string } | null;
  export default launch;
}
