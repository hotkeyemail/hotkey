import { useMutation } from "@tanstack/react-query";
import { describeIntegrationError } from "../../../lib/error";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

/**
 * Shows one alert on request. The system's permission cannot be read on desktop, so seeing
 * the alert is how a person confirms that alerts reach them.
 */
export function useSendTestNotification() {
  return useMutation({
    mutationFn: () => readCommand(commands.sendTestNotification(), describeIntegrationError),
  });
}
