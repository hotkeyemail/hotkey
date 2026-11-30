declare module "bun:sqlite" {
  export class Database {
    constructor(filename: string, options?: { create?: boolean; readwrite?: boolean });
    exec(query: string): void;
    close(): void;
  }
}

declare module "node:process" {
  const process: {
    argv: string[];
    env: Record<string, string | undefined>;
    exitCode?: number;
    stdout: { write(message: string): void };
    stderr: { write(message: string): void };
    umask(mask: number): number;
  };
  export default process;
}
