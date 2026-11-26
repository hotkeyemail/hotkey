export function workspacePackagePaths(root: string, read: (path: string) => string): string[] {
  const rootPackage = JSON.parse(read("package.json"));
  const paths = ["package.json"];
  for (const pattern of rootPackage.workspaces) {
    for (const path of new Bun.Glob(`${pattern}/package.json`).scanSync({ cwd: root })) {
      paths.push(path);
    }
  }
  return paths;
}
