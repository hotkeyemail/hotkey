import { useMutation } from "@tanstack/react-query";
import { requestMessageBodyMutation } from "../../../lib/mail";

export function useRequestMessageBody() {
  return useMutation(requestMessageBodyMutation);
}
