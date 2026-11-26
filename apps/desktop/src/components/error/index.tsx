import { Button } from "@hotkey/ui";
import { ErrorIcon } from "@hotkey/ui/icons";
import { type ErrorComponentProps, Link, useRouter } from "@tanstack/react-router";
import { useState } from "react";
import { describeError, describeTransportError } from "../../lib/error";
import { RouteState } from "../shell/route-state";

export function ErrorBoundary({ error, reset }: ErrorComponentProps) {
  const router = useRouter();
  const [retrying, setRetrying] = useState(false);
  const [retryError, setRetryError] = useState<string | null>(null);

  async function retry() {
    if (retrying) {
      return;
    }
    setRetrying(true);
    setRetryError(null);
    try {
      // Reload failed data as well as resetting a render error caught by React.
      await router.invalidate();
      reset();
    } catch {
      setRetryError(describeTransportError());
    } finally {
      setRetrying(false);
    }
  }

  return (
    <RouteState
      role="alert"
      label="Unable to load"
      icon={<ErrorIcon size={26} />}
      title="This view couldn’t open."
      description={retryError ?? describeError(error)}
    >
      <Button onClick={() => void retry()} disabled={retrying}>
        {retrying ? "Trying again…" : "Try again"}
      </Button>
      <Button variant="outline" render={<Link to="/" search={{}} />}>
        Back to inbox
      </Button>
    </RouteState>
  );
}
