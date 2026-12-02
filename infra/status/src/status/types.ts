import type { MonitorIcon, Outcome } from "../checker/types";

export type DayStatus = "up" | "degraded" | "down" | "nodata";

export interface DaySummary {
  day: string;
  up: number;
  degraded: number;
  down: number;
  status: DayStatus;
  uptimePercent: number | null;
}

export type LatencyWindow = "24h" | "7d" | "30d" | "90d";

export interface LatencySummary {
  window: LatencyWindow;
  p50Ms: number | null;
  p95Ms: number | null;
}

export type MonitorHealth = Outcome | "unknown" | "planned";

export interface MonitorSnapshot {
  id: string;
  icon: MonitorIcon;
  name: string;
  group: string;
  health: MonitorHealth;
  uptimePercent: number | null;
  latency: LatencySummary[];
  days: DaySummary[];
}

export interface IncidentSnapshot {
  id: number;
  monitorId: string;
  monitorName: string;
  openedAt: string;
  closedAt: string | null;
}

export type ReportStage = "investigating" | "identified" | "monitoring" | "resolved";

export interface ReportUpdate {
  at: string;
  stage: ReportStage;
  message: string;
}

export interface ReportSnapshot {
  id: string;
  title: string;
  affected: string[];
  incidentId: number | null;
  updates: ReportUpdate[];
  resolved: boolean;
}

export interface MaintenanceSnapshot {
  id: string;
  title: string;
  affected: string[];
  from: string;
  to: string;
  message: string;
}

export type OverallStatus = "operational" | "degraded" | "outage" | "unknown";

export interface StatusSnapshot {
  generatedAt: string;
  lastCheckAt: string | null;
  stale: boolean;
  overall: OverallStatus;
  monitors: MonitorSnapshot[];
  incidents: IncidentSnapshot[];
  reports: ReportSnapshot[];
  maintenance: MaintenanceSnapshot[];
}

export interface IncidentDetail {
  generatedAt: string;
  incident: IncidentSnapshot;
  reports: ReportSnapshot[];
}
