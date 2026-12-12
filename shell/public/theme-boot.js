// Runs before the first paint (a blocking script in index.html's head; the CSP forbids inline
// ones): sets <html data-theme> from the saved Appearance choice so a Light or Dark choice does
// not flash the other palette. System needs nothing: theme.css follows prefers-color-scheme.
// Keep the key and values in step with src/state/theme.ts.
try {
  var papoteTheme = localStorage.getItem("papote.theme");
  if (papoteTheme === "light" || papoteTheme === "dark") document.documentElement.dataset.theme = papoteTheme;
} catch {
  // Storage disabled: System.
}
