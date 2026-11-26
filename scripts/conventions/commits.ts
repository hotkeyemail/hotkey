import { git, resolveCommit } from "../release/snapshot";
import { commitProblems } from "./policy";
import { report } from "./report";

const [base, candidate = "HEAD", ...extra] = Bun.argv.slice(2);
if (!base || extra.length > 0) {
  throw new Error("Usage: bun run conventions:commits <base-ref> [candidate-ref]");
}

const fields = git(
  "log",
  "-z",
  "--format=%h%x00%p%x00%B",
  `${resolveCommit(base)}..${resolveCommit(candidate)}`,
).split("\0");

const problems: string[] = [];
for (let index = 0; index + 2 < fields.length; index += 3) {
  const [hash = "", parents = "", message = ""] = fields.slice(index, index + 3);
  const subject = message.split("\n", 1)[0];
  for (const problem of commitProblems(message, parents.includes(" "))) {
    problems.push(`${hash} "${subject}": ${problem}`);
  }
}

report("Commit", problems);
