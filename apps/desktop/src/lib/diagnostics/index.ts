/** Bounded, session-local IPC measurements. Arguments, results and errors are never retained. */
export type IpcSample = { command: string; milliseconds: number; failed: boolean };
export type IpcSnapshot = {
  samples: readonly IpcSample[];
  inFlight: number;
  completed: number;
  failed: number;
};

export class IpcMeasurements {
  private session: object | null = null;
  private samples: IpcSample[] = [];
  private inFlight = 0;
  private completed = 0;
  private failed = 0;

  start(): () => void {
    const session = {};
    this.session = session;
    this.samples = [];
    this.inFlight = this.completed = this.failed = 0;
    return () => {
      if (this.session === session) {
        this.session = null;
        this.samples = [];
        this.inFlight = this.completed = this.failed = 0;
      }
    };
  }

  begin(command: string, now = performance.now()): (failed: boolean, end?: number) => void {
    const session = this.session;
    if (!session) {
      return () => {};
    }
    this.inFlight++;
    let finished = false;
    return (failed, end = performance.now()) => {
      if (finished || session !== this.session) {
        return;
      }
      finished = true;
      this.inFlight--;
      this.completed++;
      if (failed) {
        this.failed++;
      }
      this.samples.push({ command, milliseconds: Math.max(0, end - now), failed });
      if (this.samples.length > 120) {
        this.samples.shift();
      }
    };
  }

  snapshot(): IpcSnapshot {
    return {
      samples: [...this.samples],
      inFlight: this.inFlight,
      completed: this.completed,
      failed: this.failed,
    };
  }
}

export const ipcMeasurements = new IpcMeasurements();

/** Nearest-rank latency, shared by the graph and command table. */
export function percentile(values: readonly number[], fraction: number): number {
  if (values.length === 0) {
    return 0;
  }
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.max(0, Math.ceil(sorted.length * fraction) - 1)];
}
