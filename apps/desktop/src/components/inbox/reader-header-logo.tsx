import { useQuery } from "@tanstack/react-query";
import { threadQuery } from "../../lib/conversations";
import { useSenderLogo } from "./hooks/use-sender-logo";

type ReaderHeaderLogoProps = {
  accountId: number;
  threadId: number;
};

export function ReaderHeaderLogo({ accountId, threadId }: ReaderHeaderLogoProps) {
  const thread = useQuery(threadQuery(accountId, threadId));
  const newest = thread.data?.at(-1);
  return newest ? <LogoImage accountId={accountId} messageId={newest.id} /> : null;
}

function LogoImage({ accountId, messageId }: { accountId: number; messageId: number }) {
  const { source, markBroken } = useSenderLogo(accountId, messageId, false);
  return source ? (
    <img
      className="reader-header-logo"
      src={source}
      alt=""
      draggable={false}
      onError={() => markBroken(source)}
    />
  ) : null;
}
