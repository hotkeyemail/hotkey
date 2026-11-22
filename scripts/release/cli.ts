import { allocate, eligible, promote } from "./policy";

// Pure JSON-in/JSON-out planner. It never reserves remotely, writes source, or publishes.
const [command, inputPath] = Bun.argv.slice(2);
if (!inputPath || !["allocate", "eligible", "promote"].includes(command)) {
  throw new Error("Usage: bun scripts/release/cli.ts <allocate|eligible|promote> input.json");
}
const input = await Bun.file(inputPath).json();
const result =
  command === "allocate"
    ? allocate(input)
    : command === "promote"
      ? promote(input.build, input.currentStable)
      : eligible(input);
process.stdout.write(`${JSON.stringify(result, null, 2)}\n`);
