// Vite's `?raw` import: a file's text, as the manifest test reads the backend's Cargo.toml (the
// tests run under vitest; tsconfig has no Node types, the view being a Web Worker's).
declare module "*?raw" {
  const text: string;
  export default text;
}
