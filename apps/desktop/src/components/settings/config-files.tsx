import { Button, Notice, ToastCard } from "@hotkey/ui";
import { ErrorIcon, InfoIcon } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { type ConfigFileReport, describeConfigFile } from "../../lib/config-files";
import { preferencesQuery } from "../../lib/preferences";
import { shortcutConfigQuery } from "../../lib/shortcuts";
import { useReloadConfigOnFocus } from "./hooks/use-reload-config-on-focus";
import { useResetConfigFile } from "./hooks/use-reset-config-file";

/**
 * Messages about the files a person edits by hand. A file Hotkey cannot use keeps a notice
 * until it is fixed or reset; a file that only has keys Hotkey does not know says so. In the
 * shell they join the toast stack; setup shows them inline, above the choices they affect.
 * When the window regains focus and Rust found an outside edit, a toast confirms it was
 * taken in. Rust decides what is wrong; nothing here reads the files.
 */
export function ConfigFileNotices({ inline = false }: { inline?: boolean }) {
  const preferences = useQuery(preferencesQuery);
  const shortcuts = useQuery(shortcutConfigQuery);
  useReloadConfigOnFocus();
  const reports = [
    preferences.data ? describeConfigFile("settings", preferences.data.file) : null,
    shortcuts.data ? describeConfigFile("shortcuts", shortcuts.data.file) : null,
  ].filter((report): report is ConfigFileReport => report !== null);
  const notices = reports.map((report) => (
    <ConfigFileNotice key={report.kind} report={report} inline={inline} />
  ));
  return inline ? <div className="config-notices">{notices}</div> : notices;
}

function ConfigFileNotice({ report, inline }: { report: ConfigFileReport; inline: boolean }) {
  const reset = useResetConfigFile();
  const isError = report.severity === "error";
  const role = isError ? "alert" : "status";
  const actions = report.canReset ? (
    <Button
      variant={inline ? "outline" : "secondary"}
      size="sm"
      disabled={reset.isPending}
      onClick={() => reset.mutate(report.kind)}
    >
      Reset to defaults
    </Button>
  ) : null;
  const detail = (
    <>
      <p>{report.detail}</p>
      <p className="break-all" data-selectable>
        {report.path}
      </p>
      {report.canReset && <p>Resetting keeps a copy of the file as {report.name}.bak.</p>}
      {reset.isError && <p role="alert">{reset.error.message}</p>}
    </>
  );
  if (inline) {
    return (
      <Notice
        role={role}
        tone={isError ? "warning" : "info"}
        title={report.headline}
        actions={actions}
      >
        {detail}
      </Notice>
    );
  }
  return (
    <ToastCard
      tone={isError ? "warning" : "default"}
      role={role}
      icon={isError ? <ErrorIcon /> : <InfoIcon />}
      title={report.headline}
      actions={actions}
    >
      {detail}
    </ToastCard>
  );
}
