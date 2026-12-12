// Vite's `?raw` import: a file's text, as the agent and guide tests read them (the tests run
// under vitest; tsconfig has no Node types, the views being a Web Worker's).
declare module "*?raw" {
  const text: string;
  export default text;
}
