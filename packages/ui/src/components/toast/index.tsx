import { Toast as ToastPrimitive } from "@base-ui/react/toast";
import type { ComponentProps, ComponentPropsWithoutRef, ReactElement, ReactNode } from "react";
import { cn } from "../../lib";
import { Button } from "../button";
import { Kbd } from "../kbd";

export const createToastManager = ToastPrimitive.createToastManager;

export const ToastProvider = ToastPrimitive.Provider;

export const ToastTitle = ToastPrimitive.Title;

/** The key that does what the surrounding button does. Hidden from the button's name. */
export function ToastKey({ children }: { children?: string }) {
  if (!children) {
    return null;
  }
  return (
    <Kbd aria-hidden className="border-0 shrink-0 bg-current/15 whitespace-nowrap text-inherit">
      {children}
    </Kbd>
  );
}

const surface =
  "pointer-events-auto shrink-0 rounded-none border border-background/20 bg-foreground text-sm text-background shadow-xl";
const layout = "ui-toast-layout grid grid-cols-[1fr_auto] items-center gap-3 p-4";

/** The icon and text of a toast; actions follow it as siblings. */
export function ToastBody({ icon, children }: { icon?: ReactNode; children: ReactNode }) {
  return (
    <div className="col-span-2 flex min-w-0 items-start gap-3">
      {icon && (
        <span
          data-slot="toast-icon"
          className="ui-toast-icon flex size-8 shrink-0 items-center justify-center bg-background/15"
        >
          {icon}
        </span>
      )}
      <div className="min-w-0 flex-1 [overflow-wrap:anywhere]">{children}</div>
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
  tone = "default",
  children,
  ...props
}: Omit<ComponentProps<"div">, "title"> & {
  icon?: ReactNode;
  title: ReactNode;
  actions?: ReactNode;
  tone?: "default" | "warning";
}): ReactElement {
  return (
    <div
      data-slot="toast-card"
      data-tone={tone}
      className={cn("ui-toast-card w-full", surface, className)}
      {...props}
    >
      <div className={layout}>
        <ToastBody icon={icon}>
          <p className="font-semibold">{title}</p>
          <div className="space-y-1 opacity-80">{children}</div>
        </ToastBody>
        {actions && <div className="col-span-2 flex flex-wrap justify-end gap-2">{actions}</div>}
      </div>
    </div>
  );
}

/**
 * Draws an action button. Base UI mounts it only if it has renderable children, so a toast
 * without an action label must not receive the key hint either.
 */
export function toastActionButton(hint: string | undefined) {
  return ({ children: label, ...props }: ComponentProps<"button">): ReactElement => (
    <Button variant="secondary" {...props}>
      {label}
      {label && <ToastKey>{hint}</ToastKey>}
    </Button>
  );
}

type ToastObject<Data extends object> = ToastPrimitive.Root.ToastObject<Data>;

type ToasterProps<Data extends object> = {
  getActionProps?: (toast: ToastObject<Data>) => ComponentPropsWithoutRef<"button">;
  isHidden?: (toast: ToastObject<Data>) => boolean;
  renderIcon?: (toast: ToastObject<Data>) => ReactNode;
  /** Replaces the title, description and action of a toast that keeps itself up to date. */
  renderContent?: (toast: ToastObject<Data>) => ReactNode;
  getActionKey?: (toast: ToastObject<Data>) => string | undefined;
  /** The keyboard command that dismisses the newest toast, shown on that toast. */
  dismissKey?: string;
  canKeyDismiss?: (toast: ToastObject<Data>) => boolean;
  children?: ReactNode;
};

export function Toaster<Data extends object>({
  getActionProps,
  isHidden,
  renderIcon,
  renderContent,
  getActionKey,
  dismissKey,
  canKeyDismiss,
  children,
}: ToasterProps<Data>): ReactElement {
  const { toasts } = ToastPrimitive.useToastManager<Data>();
  const shown = isHidden ? toasts.filter((toast) => !isHidden(toast)) : toasts;
  const keyTarget = shown.find(
    (toast) => toast.transitionStatus !== "ending" && (canKeyDismiss?.(toast) ?? true),
  );

  return (
    <ToastPrimitive.Portal>
      <ToastPrimitive.Viewport
        data-slot="toast-viewport"
        className="pointer-events-none fixed right-0 bottom-0 z-60 flex max-h-screen w-160 max-w-screen flex-col-reverse items-end gap-2 overflow-x-hidden overflow-y-auto p-6 [scrollbar-width:none] outline-none focus-visible:ring-1 focus-visible:ring-ring focus-visible:ring-inset"
      >
        {shown.map((toast) => (
          <ToastPrimitive.Root
            key={toast.id}
            toast={toast}
            data-slot="toast"
            className={cn(
              "ui-toast w-108 max-w-full touch-none outline-none focus-visible:ring-1 focus-visible:ring-ring data-limited:hidden",
              surface,
              toast.description && "w-full",
            )}
          >
            <ToastPrimitive.Content className={layout}>
              {renderContent?.(toast) || (
                <>
                  <ToastBody icon={renderIcon?.(toast)}>
                    <ToastPrimitive.Title className="font-semibold" />
                    {toast.description && <ToastPrimitive.Description className="opacity-80" />}
                  </ToastBody>
                  <ToastPrimitive.Action
                    {...getActionProps?.(toast)}
                    render={toastActionButton(getActionKey?.(toast))}
                  />
                </>
              )}
              <ToastPrimitive.Close
                render={
                  <Button
                    variant="ghost"
                    className="col-start-2 text-inherit hover:bg-background/15 hover:text-background dark:hover:bg-background/15"
                  />
                }
              >
                Dismiss
                <ToastKey>{toast.id === keyTarget?.id ? dismissKey : undefined}</ToastKey>
              </ToastPrimitive.Close>
            </ToastPrimitive.Content>
          </ToastPrimitive.Root>
        ))}
        {children}
      </ToastPrimitive.Viewport>
    </ToastPrimitive.Portal>
  );
}
