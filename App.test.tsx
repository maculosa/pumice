// The Rust root tested from TypeScript: `nsh test` runs this file in a
// headless runner it builds with the crate, and `open(".")` starts the root
// (`nsh.json` "root"). The Rust tests under `tests/` cover the tabs and the
// shortcut keys; this one checks the app the platform hands a window to.
import { open, test } from "nsh/test";

test("opens a terminal", async () => {
  const app = await open(".");
  await app.waitFor("Terminal");
});
