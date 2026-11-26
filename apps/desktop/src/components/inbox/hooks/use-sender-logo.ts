import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { senderLogoQuery } from "../../../lib/sender-logos";
import { useUiPreferences } from "../../preferences/hooks/use-ui-preferences";

export function useSenderLogo(accountId: number, messageId: number, cachedOnly: boolean) {
  const { stored } = useUiPreferences();
  const enabled = stored.values.senderLogos;
  const logo = useQuery(senderLogoQuery({ accountId, messageId, enabled: enabled && !cachedOnly }));
  const [brokenLogo, setBrokenLogo] = useState<string | null>(null);
  const source = enabled && logo.data && logo.data !== brokenLogo ? logo.data : null;
  return { source, markBroken: setBrokenLogo };
}
