export type Outcome = "up" | "degraded" | "down";

export interface ProbeResult {
  outcome: Outcome;
  latencyMs: number | null;
}

interface MonitorBase {
  id: string;
  name: string;
  group: string;
  deployed?: boolean;
  timeoutMs?: number;
  degradedAboveMs?: number;
}

export interface HttpMonitor extends MonitorBase {
  kind: "http";
  url: string;
  expectedStatus?: number;
  bodyIncludes?: string;
}

export interface TcpMonitor extends MonitorBase {
  kind: "tcp";
  host: string;
  port: number;
}

export type Monitor = HttpMonitor | TcpMonitor;

export type Probe = (monitor: Monitor) => Promise<ProbeResult>;

export type Clock = () => number;
