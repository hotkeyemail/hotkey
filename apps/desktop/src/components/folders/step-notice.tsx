import type { FolderStep } from "./workflow";

type StepNoticeProps = { step: FolderStep; runningLabel: string };

export function StepNotice({ step, runningLabel }: StepNoticeProps) {
  switch (step.kind) {
    case "ready":
      return null;
    case "running":
      return (
        <p className="palette-notice" role="status">
          {runningLabel}
        </p>
      );
    case "failed":
      return (
        <p className="palette-notice" role="alert">
          {step.reason}
        </p>
      );
  }
}
