import { useMutation } from "@tanstack/react-query";
import { describeIntegrationError } from "../../../lib/error";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

/** Opens a web link from a message in the default browser. */
export function useOpenLink() {
  return useMutation({
    mutationFn: (url: string) => readCommand(commands.openLink(url), describeIntegrationError),
  });
}
