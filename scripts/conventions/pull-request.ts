import { type PullRequest, pullRequestProblems } from "./policy";
import { report } from "./report";

const [path, ...extra] = Bun.argv.slice(2);
if (!path || extra.length > 0) {
  throw new Error("Usage: bun run conventions:pr <event-or-pull-request.json>");
}

const input = (await Bun.file(path).json()) as {
  pull_request?: { title?: unknown; body?: unknown };
  title?: unknown;
  body?: unknown;
};
const { title, body } = input.pull_request ?? input;
if (typeof title !== "string" || (typeof body !== "string" && body !== null)) {
  throw new Error("Expected a pull request title and body");
}

const pullRequest: PullRequest = { title, body: body ?? "" };
report("Pull request", pullRequestProblems(pullRequest));
