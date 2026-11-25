import { Toast as ToastPrimitive } from "@base-ui/react/toast";
import type { ComponentProps, ComponentPropsWithoutRef, ReactElement, ReactNode } from "react";
import { cn } from "../../lib";
import { Button } from "../button";

export const createToastManager = ToastPrimitive.createToastManager;

export const ToastProvider = ToastPrimitive.Provider;

export const ToastTitle = ToastPrimitive.Title;

const surface =
  "pointer-events-auto shrink-0 rounded-none border border-background/20 bg-foreground text-sm text-background shadow-xl";
const layout = "flex flex-wrap items-center gap-3 p-4";

/** The icon and text of a toast; actions follow it as siblings. */
export function ToastBody({ icon, children }: { icon?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-1 basis-40 items-center gap-3">
      {icon && (
        <span
          data-slot="toast-icon"
          className="ui-toast-icon flex size-8 shrink-0 items-center justify-center bg-background/15"
        >
          {icon}
        </span>
      )}
      <div className="min-w-0 flex-1 wrap-break-word">{children}</div>
    </div>
  );
}

/**
 * A toast whose lifetime belongs to the state that renders it, such as a problem that stays
 * until it is fixed. Render it inside a `Toaster` to share its stack.
 */
export function ToastCard({
  className,
  icon,
  title,
  actions,
  children,
  ...props
}: Omit<ComponentProps<"div">, "title"> & {
  icon?: ReactNode;
  title: ReactNode;
  actions?: ReactNode;
}): ReactElement {
  return (
    <div data-slot="toast-card" className={cn("ui-toast-card", surface, className)} {...props}>
      <div className={layout}>
        <ToastBody icon={icon}>
          <p className="font-semibold">{title}</p>
          <div className="space-y-1 text-background/75">{children}</div>
        </ToastBody>
        {actions}
      </div>
    </div>
  );
}

type ToastObject<Data extends object> = ToastPrimitive.Root.ToastObject<Data>;

type ToasterProps<Data extends object> = {
  getActionProps?: (toast: ToastObject<Data>) => ComponentPropsWithoutRef<"button">;
  isHidden?: (toast: ToastObject<Data>) => boolean;
  renderIcon?: (toast: ToastObject<Data>) => ReactNode;
  /** Replaces the title, description and action of a toast that keeps itself up to date. */
  renderContent?: (toast: ToastObject<Data>) => ReactNode;
  children?: ReactNode;
};

export function Toaster<Data extends object>({
  getActionProps,
  isHidden,
  renderIcon,
  renderContent,
  children,
}: ToasterProps<Data>): ReactElement {
  const { toasts } = ToastPrimitive.useToastManager<Data>();
  const shown = isHidden ? toasts.filter((toast) => !isHidden(toast)) : toasts;

  return (
    <ToastPrimitive.Portal>
      <ToastPrimitive.Viewport
        data-slot="toast-viewport"
        className="pointer-events-none fixed right-6 bottom-6 z-60 flex max-h-[calc(100vh-3rem)] w-96 max-w-[calc(100vw-3rem)] flex-col-reverse gap-2 outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        {shown.map((toast) => (
          <ToastPrimitive.Root
            key={toast.id}
            toast={toast}
            data-slot="toast"
            className={cn(
              "ui-toast touch-none outline-none focus-visible:ring-1 focus-visible:ring-ring data-limited:hidden",
              surface,
            )}
          >
            <ToastPrimitive.Content className={layout}>
              {renderContent?.(toast) || (
                <>
                  <ToastBody icon={renderIcon?.(toast)}>
                    <ToastPrimitive.Title className="font-semibold" />
                    {toast.description && (
                      <ToastPrimitive.Description className="text-background/75" />
                    )}
                  </ToastBody>
                  <ToastPrimitive.Action
                    {...getActionProps?.(toast)}
                    render={<Button variant="secondary" />}
                  />
                </>
              )}
              <ToastPrimitive.Close
                render={
                  <Button
                    variant="ghost"
                    className="text-background hover:bg-background/15 hover:text-background dark:hover:bg-background/15"
                  />
                }
              >
                Dismiss
              </ToastPrimitive.Close>
            </ToastPrimitive.Content>
          </ToastPrimitive.Root>
        ))}
        {children}
      </ToastPrimitive.Viewport>
    </ToastPrimitive.Portal>
  );
}
