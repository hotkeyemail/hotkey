import { type PullRequest, pullRequestProblems } from "./policy";
import { report } from "./report";

const [path, ...extra] = Bun.argv.slice(2);
if (!path || extra.length > 0) {
  throw new Error("Usage: bun run conventions:pr <event-or-pull-request.json>");
}

interface PullRequestInput {
  title?: unknown;
  body?: unknown;
  head?: { ref?: unknown };
  headRefName?: unknown;
}

const input = (await Bun.file(path).json()) as PullRequestInput & {
  pull_request?: PullRequestInput;
};
const { title, body, head, headRefName } = input.pull_request ?? input;
const branch = head?.ref ?? headRefName;
if (
  typeof branch !== "string" ||
  typeof title !== "string" ||
  (typeof body !== "string" && body !== null)
) {
  throw new Error("Expected a pull request branch, title and body");
}

const pullRequest: PullRequest = { branch, title, body: body ?? "" };
report("Pull request", pullRequestProblems(pullRequest));
