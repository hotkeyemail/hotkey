import { useQuery } from "@tanstack/react-query";
import { relayStatusQuery } from "../../../lib/relay";

export function useRelayStatus() {
  return useQuery(relayStatusQuery);
}
