import { Spinner } from "@hotkey/ui";
import { RouteState } from "../shell/route-state";

export function LoadingBoundary() {
  return (
    <RouteState
      role="status"
      label="Loading"
      icon={<Spinner size="xl" />}
      title="Opening your view."
      description="Loading the next view in Hotkey."
    />
  );
}
