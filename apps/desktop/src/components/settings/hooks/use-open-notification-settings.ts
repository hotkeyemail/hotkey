import { useMutation } from "@tanstack/react-query";
import { describeIntegrationError } from "../../../lib/error";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

export function useOpenNotificationSettings() {
  return useMutation({
    mutationFn: () => readCommand(commands.openNotificationSettings(), describeIntegrationError),
  });
}
