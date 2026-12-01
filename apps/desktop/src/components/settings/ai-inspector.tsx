import { describeError } from "../../lib/error";
import { describeAiRunInput, describeAiRunOutcome, summarizeAiRuns } from "./helpers/ai-runs";
import { useAiRuns } from "./hooks/use-ai-runs";

export function AiInspector() {
  const runs = useAiRuns();
  const latest = runs.data?.[0];
  return (
    <details className="performance-monitor ai-inspector">
      <summary>
        AI ·{" "}
        {runs.isError
          ? "unavailable"
          : latest
            ? `${describeAiRunOutcome(latest)} · ${latest.durationMs} ms`
            : "no requests yet"}
      </summary>
      <div className="performance-monitor-body">
        <h3>On-device model requests</h3>
        {runs.isError && <p role="alert">{describeError(runs.error)}</p>}
        {runs.data && <p>{summarizeAiRuns(runs.data)}</p>}
        <table>
          <caption>Newest first · sizes, timing and the chosen label, never message text</caption>
          <thead>
            <tr>
              <th>Time</th>
              <th>Result</th>
              <th>ms</th>
              <th>Input</th>
            </tr>
          </thead>
          <tbody>
            {runs.data?.map((run) => (
              <tr key={run.sequence}>
                <td>{new Date(run.startedAtSecs * 1000).toLocaleTimeString()}</td>
                <td>{describeAiRunOutcome(run)}</td>
                <td>{run.durationMs}</td>
                <td>{describeAiRunInput(run)}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <p>Local session only. Disable in Developer settings to stop collection.</p>
      </div>
    </details>
  );
}
