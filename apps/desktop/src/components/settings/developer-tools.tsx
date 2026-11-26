import { Button } from "@hotkey/ui";
import { useMutation } from "@tanstack/react-query";
import { describeDeveloperError, describeTransportError } from "../../lib/error";
import { commands } from "../../lib/tauri/generated/bindings";

export function DeveloperTools() {
  const tools = useMutation({
    mutationFn: async () => {
      const response = await commands.openDeveloperTools();
      return response.status === "ok"
        ? "Developer tools requested."
        : describeDeveloperError(response.error);
    },
  });
  const toolsNotice = tools.isError ? describeTransportError() : tools.data;
  return (
    <div className="settings-group">
      <h3>Developer actions</h3>
      <div className="setting-row">
        <div>
          <strong>Open developer tools</strong>
          <p>
            Inspect the app’s webview, console, and network activity. Available in debug builds.
          </p>
          {toolsNotice && <p role="status">{toolsNotice}</p>}
        </div>
        <Button
          variant="outline"
          size="sm"
          disabled={tools.isPending}
          onClick={() => tools.mutate()}
        >
          Open tools
        </Button>
      </div>
    </div>
  );
}
