import { createFileRoute, Outlet } from "@tanstack/react-router";
import { SiteFrame } from "../components/site-frame";

export const Route = createFileRoute("/_frame")({ component: FramedLayout });

function FramedLayout() {
  return (
    <SiteFrame framed>
      <Outlet />
    </SiteFrame>
  );
}
