import { queryOptions } from "@tanstack/react-query";
import { describeCommandError } from "../error";
import { commands } from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";
import { type FittedLogo, renderFittedLogo } from "./render";

/**
 * A sender's logo, from Rust.
 *
 * Rust decides everything about the lookup: the setting and which domain is asked about.
 * The interface only skips a request Rust would answer with nothing, and shows what it
 * gets. No logo is the normal case
 * (the monogram stays), so a failed read is not an error worth reporting.
 */

type SenderLogoSubject = {
  accountId: number;
  messageId: number;
  /** The Sender logos setting. */
  enabled: boolean;
};

const LOGO_FRESH_MS = 60 * 60 * 1000;
/** No logo might only mean the service was unreachable, so ask again sooner. */
const NO_LOGO_FRESH_MS = 5 * 60 * 1000;

/** A message's sender logo, fitted to the avatar tile, or null when there is none. */
export function senderLogoQuery(subject: SenderLogoSubject) {
  const { accountId, messageId } = subject;
  return queryOptions({
    queryKey: ["sender-logo", accountId, messageId],
    queryFn: async (): Promise<FittedLogo | null> => {
      const logo = await readCommand(
        commands.senderLogo({ accountId, messageId }),
        describeCommandError,
      );
      if (logo === null) {
        return null;
      }
      // Fitting is part of the query so a preloaded logo is ready to show. If it cannot
      // be measured, the logo is shown as it came.
      return renderFittedLogo(logo).catch(() => ({ url: logo, background: "#ffffff" }));
    },
    enabled: subject.enabled,
    staleTime: (query) => (query.state.data ? LOGO_FRESH_MS : NO_LOGO_FRESH_MS),
    retry: false,
  });
}
