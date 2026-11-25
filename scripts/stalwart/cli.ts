import { resolve } from "node:path";
import { layout, start, stop } from "./server";

const root = resolve(import.meta.dir, "..", "..");
const command = process.argv[2];

if (command === "start") {
  process.stdout.write(`${JSON.stringify(await start(root), null, 2)}\n`);
} else if (command === "stop") {
  await stop(layout(root));
} else {
  process.stderr.write("usage: bun scripts/stalwart/cli.ts start|stop\n");
  process.exit(2);
}
