import { Button } from "@hotkey/ui";
import type { CSSProperties } from "react";
import { describeError } from "../../lib/error";
import type { AiRun, AiRunDetail } from "../../lib/tauri/generated/bindings";
import { DeveloperPanel } from "../developer-panels/panel";
import {
  type AiRunStats,
  aiRunTone,
  describeAiRunInput,
  describeAiRunOutcome,
  latencyTone,
  measureAiRuns,
  type Tone,
} from "./helpers/ai-runs";
import { useAiRuns } from "./hooks/use-ai-runs";
import { useExportAiRuns } from "./hooks/use-export-ai-runs";

const TONE_COLORS: Record<Tone, string> = {
  muted: "var(--muted-text)",
  success: "var(--success)",
  danger: "var(--destructive)",
};

function toned(tone: Tone): CSSProperties {
  return { "--tone": TONE_COLORS[tone] } as CSSProperties;
}

function OutcomeRatio({
  failed,
  noAction,
  actions,
}: Pick<AiRunStats, "failed" | "noAction" | "actions">) {
  const segments: readonly [Tone, string, number][] = [
    ["danger", "Failed", failed],
    ["muted", "No action", noAction],
    ["success", "Action", actions],
  ];
  const summary = segments.map(([, label, count]) => `${count} ${label.toLowerCase()}`).join(", ");
  return (
    <div className="ai-inspector-ratio">
      <div className="ai-inspector-ratio-bar" role="img" aria-label={summary}>
        {segments.map(([tone, label, count]) => (
          <span key={label} style={{ ...toned(tone), flexGrow: count }} />
        ))}
      </div>
      <ul>
        {segments.map(([tone, label, count]) => (
          <li key={label} style={toned(tone)}>
            {label} <strong>{count}</strong>
          </li>
        ))}
      </ul>
    </div>
  );
}

function Stat({ label, value, tone }: { label: string; value: string; tone: Tone }) {
  return (
    <div className="ai-inspector-stat" style={toned(tone)}>
      <dt>{label}</dt>
      <dd key={value}>{value}</dd>
    </div>
  );
}

const DETAIL_SECTIONS: readonly [keyof AiRunDetail, string][] = [
  ["instructions", "Prompt"],
  ["input", "Message sent"],
  ["response", "Model response"],
  ["schema", "Answer schema"],
];

function RunDetail({ detail }: { detail: AiRunDetail | null | undefined }) {
  if (!detail) {
    return <p className="ai-inspector-note">No prompt was kept for this request.</p>;
  }
  return (
    <div className="ai-inspector-detail">
      {DETAIL_SECTIONS.map(([key, title]) => (
        <section key={key}>
          <h4>{title}</h4>
          <pre>{detail[key] ?? "No response was received."}</pre>
        </section>
      ))}
    </div>
  );
}

function RunRow({ run, slowestMs }: { run: AiRun; slowestMs: number }) {
  const tone = aiRunTone(run);
  const speed = latencyTone(run.durationMs);
  const share = slowestMs > 0 ? Math.max(4, (run.durationMs / slowestMs) * 100) : 0;
  return (
    <details className="ai-inspector-run" data-tone={tone} style={toned(tone)}>
      <summary>
        <time dateTime={new Date(run.startedAtSecs * 1000).toISOString()}>
          {new Date(run.startedAtSecs * 1000).toLocaleTimeString()}
        </time>
        <span className="ai-inspector-chip">{describeAiRunOutcome(run)}</span>
        <span className="ai-inspector-latency" style={toned(speed)}>
          <span className="ai-inspector-bar" style={{ width: `${share}%` }} />
          <span>{run.durationMs} ms</span>
        </span>
        <span className="ai-inspector-size">{describeAiRunInput(run)}</span>
      </summary>
      <RunDetail detail={run.detail} />
    </details>
  );
}

export function AiInspector() {
  const runs = useAiRuns();
  const exported = useExportAiRuns();
  const list = runs.data ?? [];
  const stats = measureAiRuns(list);
  const latest = list[0];
  return (
    <DeveloperPanel
      id="ai"
      label="AI inspector"
      className="ai-inspector"
      title={
        <>
          <span className="ai-inspector-dot" style={toned(latest ? aiRunTone(latest) : "muted")} />
          {runs.isError
            ? "AI · unavailable"
            : latest
              ? `AI · ${describeAiRunOutcome(latest)} · ${latest.durationMs} ms`
              : "AI · no requests yet"}
        </>
      }
    >
      <div>
        <div className="ai-inspector-head">
          <h3>On-device model</h3>
          <Button
            variant="outline"
            size="sm"
            disabled={exported.isPending || list.length === 0}
            onClick={() => exported.mutate()}
          >
            {exported.isPending ? "Exporting…" : "Export JSON"}
          </Button>
        </div>
        {runs.isError && <p role="alert">{describeError(runs.error)}</p>}
        {exported.isError && <p role="alert">{describeError(exported.error)}</p>}
        {exported.data && (
          <p role="status" className="ai-inspector-note">
            Saved {exported.data.runs} requests to Downloads as {exported.data.fileName}.
          </p>
        )}
        <dl className="ai-inspector-stats">
          <Stat label="Requests" value={String(stats.total)} tone="muted" />
          <Stat
            label="Failed"
            value={String(stats.failed)}
            tone={stats.failed > 0 ? "danger" : "muted"}
          />
          <Stat label="Median" value={`${stats.medianMs} ms`} tone={latencyTone(stats.medianMs)} />
          <Stat
            label="Slowest"
            value={`${stats.slowestMs} ms`}
            tone={latencyTone(stats.slowestMs)}
          />
        </dl>
        {list.length > 0 && <OutcomeRatio {...stats} />}
        {list.length === 0 && !runs.isError && (
          <p className="ai-inspector-note">Open a message to see the model read it.</p>
        )}
        <div className="ai-inspector-runs">
          {list.map((run) => (
            <RunRow key={run.sequence} run={run} slowestMs={stats.slowestMs} />
          ))}
        </div>
        <p className="ai-inspector-note">
          Local session only, kept in memory in debug builds. Prompts and responses include message
          text and appear in the export.
        </p>
      </div>
    </DeveloperPanel>
  );
}
