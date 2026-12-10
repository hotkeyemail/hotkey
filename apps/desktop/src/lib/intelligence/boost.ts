import type { ActionBoosts, PaletteSuggestion } from "../shortcuts/palette";
import { actionWeights } from "../shortcuts/palette/weights";
import { hostOf } from "../url";
import type { IntentSummary } from ".";

/** A row backed by a payload the model's choice is checked against: well above everything. */
export const PAYLOAD_BOOST = 300;
/** Raises a judgment intent's command, up to but never past Mark done and Undo. */
export const JUDGMENT_BOOST = 30;
export const JUDGMENT_CEILING = 99;

export type ModelRows = {
  openLink: (PaletteSuggestion & { url: string }) | undefined;
  codeBoost: { value: string; boost: number } | undefined;
  actionBoosts: ActionBoosts;
};

const nothing: ModelRows = { openLink: undefined, codeBoost: undefined, actionBoosts: {} };

function judgmentBoost(weight: number): number {
  return Math.max(0, Math.min(JUDGMENT_CEILING, weight + JUDGMENT_BOOST) - weight);
}

export function modelRows(intent: IntentSummary | null | undefined): ModelRows {
  if (!intent) {
    return nothing;
  }
  switch (intent.kind) {
    case "openLink":
      return intent.value
        ? {
            ...nothing,
            openLink: {
              id: `intent-link:${intent.value}`,
              title: `Open link to ${hostOf(intent.value)}`,
              evidence: intent.evidence,
              icon: "link",
              confidence: 80,
              boost: PAYLOAD_BOOST,
              fromModel: true,
              keywords: ["open", "link", "sign in", "confirm", "verify", "browser"],
              url: intent.value,
            },
          }
        : nothing;
    case "copyCode":
      return intent.value
        ? { ...nothing, codeBoost: { value: intent.value, boost: PAYLOAD_BOOST } }
        : nothing;
    case "remindToReply":
      return { ...nothing, actionBoosts: { remind: judgmentBoost(actionWeights.remind) } };
    case "forward":
      return { ...nothing, actionBoosts: { forward: judgmentBoost(actionWeights.forward) } };
  }
}

export type OpenLinkRow = PaletteSuggestion & { url: string };

export function openLinkRows(
  detected: OpenLinkRow | undefined,
  chosen: OpenLinkRow | undefined,
  offersUnsubscribe: boolean,
): OpenLinkRow[] {
  const boost = offersUnsubscribe ? undefined : chosen?.boost;
  if (detected && detected.url === chosen?.url) {
    return [{ ...detected, boost }];
  }
  return [...(chosen ? [{ ...chosen, boost }] : []), ...(detected ? [detected] : [])];
}
