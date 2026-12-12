// A test plugin that reads its input and never answers anything, `initialize` included.
process.stdin.on("data", () => {});
setInterval(() => {}, 1 << 30);
