// A test plugin that exits before it answers `initialize`, saying why on stderr.
console.error("quitter: missing configuration, giving up");
process.exit(7);
