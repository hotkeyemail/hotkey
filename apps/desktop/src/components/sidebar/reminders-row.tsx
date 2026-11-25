import { SidebarMenuButton, SidebarMenuItem } from "@hotkey/ui";
import { ClockIcon } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { remindersQuery } from "../../lib/reminders";
import type { SidebarView } from "./view-state";

export function SidebarRemindersRow({ view }: { view: SidebarView }) {
  const due = useQuery(remindersQuery).data?.due ?? 0;
  return (
    <SidebarMenuItem>
      <SidebarMenuButton
        render={<Link to="/" search={{ unified: "reminders" }} />}
        isActive={view.inInbox && view.unified === "reminders"}
      >
        <ClockIcon />
        <span>Remind Me</span>
        {due > 0 && (
          <span className="nav-count">
            <span aria-hidden="true">{due}</span>
            <span className="sr-only">{`, ${due} due`}</span>
          </span>
        )}
      </SidebarMenuButton>
    </SidebarMenuItem>
  );
}
