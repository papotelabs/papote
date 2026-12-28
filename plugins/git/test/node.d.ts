// The few Node pieces the smoke helper's test (runnerSmoke.test.ts) uses. The plugin's tsconfig has
// no Node types: its views run in a Web Worker, and its tests stand in for the shell.

declare module "node:fs" {
  export function existsSync(path: string): boolean;
  export function mkdtempSync(prefix: string): string;
  export function rmSync(path: string, options?: { recursive?: boolean; force?: boolean }): void;
  export function writeFileSync(path: string, data: string, options?: { mode?: number }): void;
}
declare module "node:os" {
  export function tmpdir(): string;
}
declare module "node:path" {
  export function basename(path: string): string;
  export function dirname(path: string): string;
  export function join(...parts: string[]): string;
}
declare module "node:url" {
  export function fileURLToPath(url: URL | string): string;
}
declare const process: { execPath: string; platform: string };
interface ImportMeta {
  url: string;
}
