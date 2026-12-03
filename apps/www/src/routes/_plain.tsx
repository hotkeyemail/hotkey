import { createFileRoute, Outlet } from "@tanstack/react-router";
import { SiteFrame } from "../components/site-frame";

export const Route = createFileRoute("/_plain")({ component: PlainLayout });

function PlainLayout() {
  return (
    <SiteFrame framed={false}>
      <Outlet />
    </SiteFrame>
  );
}
