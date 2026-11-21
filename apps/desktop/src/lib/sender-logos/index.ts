import { queryOptions } from "@tanstack/react-query";
import { describeCommandError } from "../error";
import { commands } from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * A sender's logo, from Rust.
 *
 * Rust decides everything about the lookup: the setting, whether the provider vouched
 * for the sender, and which domain is asked about. The interface only skips a request
 * Rust would answer with nothing, and shows what it gets. No logo is the normal case
 * (the monogram stays), so a failed read is not an error worth reporting.
 */

type SenderLogoSubject = {
  accountId: number;
  messageId: number;
  /** The Sender logos setting. */
  enabled: boolean;
  /** The provider reported a passing DMARC check for the sender's own domain. */
  authenticated: boolean;
};

const LOGO_FRESH_MS = 60 * 60 * 1000;
/** No logo might only mean the service was unreachable, so ask again sooner. */
const NO_LOGO_FRESH_MS = 5 * 60 * 1000;

/** Whether a request can return a logo at all. */
export function canShowSenderLogo({
  enabled,
  authenticated,
}: Pick<SenderLogoSubject, "enabled" | "authenticated">): boolean {
  return enabled && authenticated;
}

/** The `data:image/png` URL of a message's sender, or null when there is none. */
export function senderLogoQuery(subject: SenderLogoSubject) {
  const { accountId, messageId } = subject;
  return queryOptions({
    queryKey: ["sender-logo", accountId, messageId],
    queryFn: () => readCommand(commands.senderLogo({ accountId, messageId }), describeCommandError),
    enabled: canShowSenderLogo(subject),
    staleTime: (query) => (query.state.data ? LOGO_FRESH_MS : NO_LOGO_FRESH_MS),
    retry: false,
  });
}
