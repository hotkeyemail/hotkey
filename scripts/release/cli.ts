import { eligible, promote } from "./policy";

const [command, inputPath] = Bun.argv.slice(2);
if (!inputPath || !["eligible", "promote"].includes(command)) {
  throw new Error("Usage: bun scripts/release/cli.ts <eligible|promote> input.json");
}
const input = await Bun.file(inputPath).json();
const result = command === "promote" ? promote(input.build, input.currentStable) : eligible(input);
process.stdout.write(`${JSON.stringify(result, null, 2)}\n`);
