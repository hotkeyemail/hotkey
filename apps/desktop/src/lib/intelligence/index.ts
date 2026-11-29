import { queryOptions } from "@tanstack/react-query";
import { describeCommandError, describeIntegrationError } from "../error";
import { mailKeys, pageCachePolicy } from "../mail";
import type { Preferences } from "../preferences";
import { commands } from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

export type {
  AiStatus,
  IntentSummary_Serialize as IntentSummary,
} from "../tauri/generated/bindings";

type AiSettings = Pick<
  Preferences,
  "aiEnabled" | "aiBackend" | "aiEndpoint" | "aiModel" | "aiBudgetSeconds"
>;

/** Keyed by the settings it depends on, so a saved change reads the status again. */
export function aiStatusQuery(settings: AiSettings) {
  return queryOptions({
    queryKey: [
      "ai-status",
      settings.aiEnabled,
      settings.aiBackend,
      settings.aiEndpoint,
      settings.aiModel,
      settings.aiBudgetSeconds,
    ],
    queryFn: () => commands.aiStatus(),
    staleTime: 0,
  });
}

/** What a model check ran against; a result is shown only while the settings still match. */
export function modelCheckKey(settings: AiSettings): string {
  return JSON.stringify([settings.aiBackend, settings.aiEndpoint.trim(), settings.aiModel.trim()]);
}

export const aiBudgetPresets = [2, 4, 8, 15, 30, 60] as const;

export const aiStatusText = {
  off: "Off. No message is read by a model.",
  ready: "Ready. Messages are read on this computer only.",
  notSupported: "This computer has no supported on-device model.",
  notEnabled: "The system model is turned off. Enable Apple Intelligence in System Settings.",
  notReady: "The system model is still downloading or preparing.",
  unreachable: "The local server did not answer. Start it and try again.",
  endpointInvalid: "Enter a local address such as http://127.0.0.1:11434 and a model name.",
  notChecked: "Not tested yet. Test this model before Hotkey uses it.",
} as const;

export function threadIntentQuery(accountId: number, threadId: number, messageId: number) {
  return queryOptions({
    queryKey: [...mailKeys.account(accountId), "intent", threadId, messageId],
    queryFn: () =>
      readCommand(commands.threadIntent({ accountId, threadId }), describeCommandError),
    ...pageCachePolicy,
  });
}

/** Asks the engine to read the conversation; it waits for the selection to settle itself. */
export function analyzeThreadQuery(
  accountId: number,
  threadId: number,
  messageId: number,
  bodyComplete: boolean,
) {
  return queryOptions({
    queryKey: ["analyze-thread", accountId, threadId, messageId, bodyComplete],
    queryFn: async () => {
      await readCommand(commands.analyzeThread({ accountId, threadId }), describeCommandError);
      return true;
    },
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
  });
}

export async function openIntentLink(url: string): Promise<string> {
  await readCommand(commands.openLink(url), describeIntegrationError);
  return "Opened the link in your browser";
}

export function describeModelCheck(result: {
  passed: number;
  total: number;
  accepted: boolean;
}): string {
  if (result.total === 0) {
    return "There is no local model to test.";
  }
  const score = `${result.passed} of ${result.total} sample messages read correctly.`;
  return result.accepted
    ? `${score} This model will be used.`
    : `${score} This model is not used: it must read most samples correctly and never follow instructions written inside a message.`;
}
