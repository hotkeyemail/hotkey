import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "../../lib";

const noticeVariants = cva(
  "flex items-start gap-3 border bg-card px-4 py-3 font-mono text-xs text-card-foreground shadow-xs",
  {
    variants: {
      tone: {
        info: "border-border",
        warning: "border-destructive/60",
      },
    },
    defaultVariants: {
      tone: "info",
    },
  },
);

/**
 * A short message with an optional title and actions. It sets no live-region role: pass
 * `role="status"` for something that appears while the person is working and `role="alert"`
 * for a problem they must see. Placement is the consumer's.
 */
function Notice({
  className,
  tone,
  title,
  actions,
  children,
  ...props
}: Omit<ComponentProps<"div">, "title"> &
  VariantProps<typeof noticeVariants> & { title?: ReactNode; actions?: ReactNode }) {
  return (
    <div data-slot="notice" className={cn(noticeVariants({ tone }), className)} {...props}>
      <div className="min-w-0 flex-1 space-y-1">
        {title ? <p className="font-medium">{title}</p> : null}
        <div className="break-words text-muted-foreground">{children}</div>
      </div>
      {actions ? <div className="flex shrink-0 items-center gap-2">{actions}</div> : null}
    </div>
  );
}

export { Notice };
