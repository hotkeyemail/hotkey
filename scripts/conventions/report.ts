export function report(subject: string, problems: string[]): void {
  if (problems.length === 0) {
    process.stdout.write(`${subject} conventions passed\n`);
    return;
  }
  for (const problem of problems) {
    process.stderr.write(`- ${problem}\n`);
  }
  process.stderr.write('See "Convention checks" in docs/development.md\n');
  process.exit(1);
}
