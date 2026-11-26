export const subjectMaxLength = 80;

const types = [
  "build",
  "chore",
  "ci",
  "docs",
  "feat",
  "fix",
  "perf",
  "refactor",
  "revert",
  "style",
  "test",
];

const sections = ["Summary", "Evidence", "Merge Danger"];

const assistants = "claude|anthropic|codex|openai|chatgpt|copilot|gemini|cursor ?agent";

const assistantNames = [
  "claude(?: code)?(?: (?:opus|sonnet|haiku|fable)(?: [\\d.]+)?)?(?: \\([^)<>\\n]*\\))?",
  "(?:openai )?codex",
  "chatgpt",
  "(?:github )?copilot",
  "gemini(?: cli)?",
  "cursor ?agent",
].join("|");

const assistantEmails =
  "noreply@(?:anthropic|openai)\\.com|[^<>\\s]*\\+copilot@users\\.noreply\\.github\\.com";

const attributionPatterns = [
  new RegExp(
    `^co-authored-by:[ \\t]*(?:(?:${assistantNames})[ \\t]*(?:<|$)|.*<(?:${assistantEmails})>)`,
    "im",
  ),
  new RegExp(
    `^[ \\t]*(?:🤖\\s*)?(?:co-)?(?:generated|written|authored|created) (?:with|by) \\[?(?:${assistants})\\b`,
    "imu",
  ),
];

export interface PullRequest {
  branch: string;
  title: string;
  body: string;
}

export function subjectProblems(subject: string): string[] {
  const match = /^([a-z]+)\([a-z0-9][a-z0-9./_-]*\)!?: (\S.*)$/.exec(subject);
  const type = match?.[1];
  const description = match?.[2];
  if (!type || !description || !types.includes(type)) {
    return [
      `Use "type(scope): description", such as "feat(web): add search", with one of: ${types.join(", ")}`,
    ];
  }

  const problems: string[] = [];
  if (/^\p{Lu}(?!\p{Lu})/u.test(description)) {
    problems.push("Start the description with a lowercase letter");
  }
  if (subject.trimEnd().endsWith(".")) {
    problems.push("Remove the trailing period");
  }
  if (subject !== subject.trimEnd()) {
    problems.push("Remove the trailing whitespace");
  }
  if (subject.length > subjectMaxLength) {
    problems.push(
      `Shorten the subject from ${subject.length} to at most ${subjectMaxLength} characters; aim for 72`,
    );
  }
  return problems;
}

export function branchProblems(branch: string): string[] {
  const match = /^([a-z]+)\/[a-z0-9]+(?:[._-][a-z0-9]+)*$/.exec(branch);
  return match?.[1] && types.includes(match[1])
    ? []
    : [`Use "type/short-name", such as "feat/add-search", with one of: ${types.join(", ")}`];
}

export function attributionProblems(text: string): string[] {
  return attributionPatterns.some((pattern) => pattern.test(text))
    ? ["Remove the AI attribution or AI co-author trailer"]
    : [];
}

export function commitProblems(message: string, isMerge: boolean): string[] {
  const subject = message.split("\n", 1)[0] ?? "";
  return [...(isMerge ? [] : subjectProblems(subject)), ...attributionProblems(message)];
}

export function pullRequestProblems({ branch, title, body }: PullRequest): string[] {
  const authored = withoutGeneratedContent(body);
  return [
    ...branchProblems(branch).map((problem) => `Branch "${branch}": ${problem}`),
    ...subjectProblems(title).map((problem) => `Title: ${problem}`),
    ...attributionProblems(authored).map((problem) => `Description: ${problem}`),
    ...templateProblems(authored).map((problem) => `Description: ${problem}`),
  ];
}

function withoutGeneratedContent(body: string): string {
  return body
    .replaceAll("\r\n", "\n")
    .replace(
      /<!-- This is an auto-generated comment: release notes by coderabbit\.ai -->[\s\S]*?<!-- end of auto-generated comment: release notes by coderabbit\.ai -->/g,
      "",
    )
    .replace(/<!--[\s\S]*?-->/g, "");
}

function templateProblems(body: string): string[] {
  const found = readSections(body);
  const problems = sections
    .filter((section) => !found.get(section)?.trim())
    .map((section) => `Add a non-empty "## ${section}" section`);
  const order = [...found.keys()].filter((heading) => sections.includes(heading));
  if (problems.length === 0 && order.join() !== sections.join()) {
    problems.push(`Order the sections as ${sections.join(", ")}`);
  }

  const summary = found.get("Summary");
  if (summary?.trim() === "<diagram, diff-sketch, or tree>") {
    problems.push("Replace the Summary placeholder");
  }

  const evidence = found.get("Evidence");
  if (evidence?.trim()) {
    for (const label of ["Before", "After"]) {
      const value = evidenceValue(evidence, label);
      if (!value || value.startsWith("<screenshot/output/")) {
        problems.push(`Fill in "**${label}:**" under Evidence`);
      }
    }
  }

  const danger = found.get("Merge Danger");
  if (danger?.trim()) {
    if (!/^(?:one|two)-way\b/i.test(fieldValue(danger, "Door") ?? "")) {
      problems.push('Set "**Door:**" under Merge Danger to one-way or two-way');
    }
    const radius = fieldValue(danger, "Blast Radius");
    if (!radius || radius.startsWith("<")) {
      problems.push('Fill in "**Blast Radius:**" under Merge Danger');
    }
  }
  return problems;
}

function readSections(body: string): Map<string, string> {
  const found = new Map<string, string>();
  let heading: string | undefined;
  let fence: string | undefined;
  for (const line of body.split("\n")) {
    const marker = /^\s*(`{3,}|~{3,})/.exec(line)?.[1];
    if (fence) {
      if (marker?.startsWith(fence) && line.trim() === marker) {
        fence = undefined;
      }
    } else if (marker) {
      fence = marker;
    } else {
      const next = /^##\s+(.+?)\s*$/.exec(line)?.[1];
      if (next) {
        heading = next;
        found.set(heading, "");
        continue;
      }
    }
    if (heading) {
      found.set(heading, `${found.get(heading)}${line}\n`);
    }
  }
  return found;
}

function evidenceValue(section: string, label: string): string | undefined {
  const marker = `**${label}:**`;
  const start = section.indexOf(marker);
  if (start === -1) {
    return undefined;
  }
  return section
    .slice(start + marker.length)
    .split(/\*\*(?:Before|After):\*\*/, 1)[0]
    ?.replace(/^\s*[-*+]?\s*$/gm, "")
    .trim();
}

function fieldValue(section: string, label: string): string | undefined {
  const marker = `**${label}:**`;
  const start = section.indexOf(marker);
  if (start === -1) {
    return undefined;
  }
  return section
    .slice(start + marker.length)
    .split("\n", 1)[0]
    ?.trim();
}
