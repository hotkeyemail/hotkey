import { Button } from "@hotkey/ui";
import { FolderIcon } from "@hotkey/ui/icons";
import { Link } from "@tanstack/react-router";
import { RouteState } from "../shell/route-state";

export function NotFoundBoundary() {
  return (
    <RouteState
      label="Not found · 404"
      icon={<FolderIcon size={26} />}
      title="Nothing at this address."
      description="This view may have moved, or the address may be incomplete. Your inbox is still here."
    >
      <Button render={<Link to="/" search={{}} replace />}>Back to inbox</Button>
    </RouteState>
  );
}
