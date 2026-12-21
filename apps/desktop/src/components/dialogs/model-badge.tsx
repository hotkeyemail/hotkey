import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from "@hotkey/ui";
import { BardIcon } from "@hotkey/ui/icons";

const label = "Recommended by your local model";

export function ModelBadge({ host }: { host: HTMLElement | null }) {
  return (
    <TooltipProvider delay={250}>
      <Tooltip>
        <TooltipTrigger render={<span className="model-badge" role="img" aria-label={label} />}>
          <BardIcon size={12} />
        </TooltipTrigger>
        <TooltipContent container={host} side="left" sideOffset={8}>
          {label}
        </TooltipContent>
      </Tooltip>
    </TooltipProvider>
  );
}
