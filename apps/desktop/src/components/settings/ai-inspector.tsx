import { describeError } from "../../lib/error";
import { describeAiRunInput, describeAiRunOutcome, summarizeAiRuns } from "./helpers/ai-runs";
import { useAiRuns } from "./hooks/use-ai-runs";

export function AiInspector() {
  const runs = useAiRuns();
  return (
    <section className="settings-group" aria-label="On-device model requests">
      <h3>On-device model requests</h3>
      <div className="setting-row">
        <div>
          {runs.isPending && <p role="status">Reading the request log…</p>}
          {runs.isError && <p role="alert">{describeError(runs.error)}</p>}
          {runs.data && <strong>{summarizeAiRuns(runs.data)}</strong>}
          <p>Sizes, timing and the model's chosen label only. Message text is never kept.</p>
        </div>
      </div>
      {runs.data?.map((run) => (
        <div className="ai-inspector-run" key={run.sequence}>
          <div className="ai-inspector-run-head">
            <code>{run.task}</code>
            <time dateTime={new Date(run.startedAtSecs * 1000).toISOString()}>
              {new Date(run.startedAtSecs * 1000).toLocaleTimeString()}
            </time>
          </div>
          <dl>
            <div className="sync-inspector-field">
              <dt>Result</dt>
              <dd>
                <code>{describeAiRunOutcome(run)}</code>
              </dd>
            </div>
            <div className="sync-inspector-field">
              <dt>Time taken</dt>
              <dd>{run.durationMs} ms</dd>
            </div>
            <div className="sync-inspector-field">
              <dt>Input</dt>
              <dd>{describeAiRunInput(run)}</dd>
            </div>
          </dl>
        </div>
      ))}
    </section>
  );
}
