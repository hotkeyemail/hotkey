import { SidebarMenuButton, SidebarMenuItem } from "@hotkey/ui";
import { ClockIcon } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { remindersQuery } from "../../lib/reminders";
import type { SidebarView } from "./view-state";

export function SidebarRemindersRow({ view }: { view: SidebarView }) {
  const list = useQuery(remindersQuery).data;
  const due = list?.due ?? 0;
  const viewing = view.inInbox && view.unified === "reminders";
  const shown = viewing || (list?.total ?? 0) > 0;
  return (
    <SidebarMenuItem className="conditional-nav-row" data-shown={shown} inert={!shown}>
      <SidebarMenuButton
        render={<Link to="/" search={{ unified: "reminders" }} />}
        isActive={viewing}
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
