import { Button, Notice } from "@hotkey/ui";
import { useQuery } from "@tanstack/react-query";
import { type ConfigFileReport, describeConfigFile } from "../../lib/config-files";
import { preferencesQuery } from "../../lib/preferences";
import { shortcutConfigQuery } from "../../lib/shortcuts/storage";
import { useReloadConfigOnFocus } from "./hooks/use-reload-config-on-focus";
import { useResetConfigFile } from "./hooks/use-reset-config-file";

/**
 * Messages about the files a person edits by hand, in the shell so they show on every
 * screen. A file Hotkey cannot use keeps a notice until it is fixed or reset; a file that
 * only has keys Hotkey does not know says so. When the window regains focus and Rust found
 * an outside edit, a short message confirms it was taken in. Rust decides what is wrong;
 * nothing here reads the files.
 */
export function ConfigFileNotices({ inline = false }: { inline?: boolean }) {
  const preferences = useQuery(preferencesQuery);
  const shortcuts = useQuery(shortcutConfigQuery);
  const reloaded = useReloadConfigOnFocus();
  const reports = [
    preferences.data ? describeConfigFile("settings", preferences.data.file) : null,
    shortcuts.data ? describeConfigFile("shortcuts", shortcuts.data.file) : null,
  ].filter((report): report is ConfigFileReport => report !== null);
  return (
    <div className={inline ? "config-notices config-notices-inline" : "config-notices"}>
      {reports.map((report) => (
        <ConfigFileNotice key={report.kind} report={report} />
      ))}
      {/* The live region is always present, so a message appearing later is announced. */}
      <div role="status" className="config-notices-live">
        {reloaded !== null && <Notice>{reloaded}</Notice>}
      </div>
    </div>
  );
}

function ConfigFileNotice({ report }: { report: ConfigFileReport }) {
  const reset = useResetConfigFile();
  const isError = report.severity === "error";
  return (
    <Notice
      role={isError ? "alert" : "status"}
      tone={isError ? "warning" : "info"}
      title={report.headline}
      actions={
        report.canReset ? (
          <Button
            variant="outline"
            size="sm"
            disabled={reset.isPending}
            onClick={() => reset.mutate(report.kind)}
          >
            Reset to defaults
          </Button>
        ) : null
      }
    >
      <p>{report.detail}</p>
      <p data-selectable>{report.path}</p>
      {report.canReset && <p>Resetting keeps a copy of the file as {report.name}.bak.</p>}
      {reset.isError && <p role="alert">{reset.error.message}</p>}
    </Notice>
  );
}
