export function report(subject: string, problems: string[]): void {
  if (problems.length === 0) {
    process.stdout.write(`${subject} conventions passed\n`);
    return;
  }
  for (const problem of problems) {
    process.stderr.write(`- ${printable(problem)}\n`);
  }
  process.stderr.write('See "Convention checks" in docs/development.md\n');
  process.exit(1);
}

export function printable(text: string): string {
  return text
    .replace(/\p{Cc}/gu, " ")
    .replaceAll("::", ": :")
    .replaceAll("##[", "## [");
}
