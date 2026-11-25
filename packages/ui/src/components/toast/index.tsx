import { Toast as ToastPrimitive } from "@base-ui/react/toast";
import type { ComponentPropsWithoutRef, ReactElement } from "react";
import { Button } from "../button";

export const createToastManager = ToastPrimitive.createToastManager;

export const ToastProvider = ToastPrimitive.Provider;

type ToasterProps<Data extends object> = {
  getActionProps?: (
    toast: ToastPrimitive.Root.ToastObject<Data>,
  ) => ComponentPropsWithoutRef<"button">;
};

export function Toaster<Data extends object>({ getActionProps }: ToasterProps<Data>): ReactElement {
  const { toasts } = ToastPrimitive.useToastManager<Data>();

  return (
    <ToastPrimitive.Portal>
      <ToastPrimitive.Viewport
        data-slot="toast-viewport"
        className="fixed right-4 bottom-4 z-60 flex w-max max-w-[calc(100vw-2rem)] flex-col-reverse gap-2 outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        {toasts.map((toast) => (
          <ToastPrimitive.Root
            key={toast.id}
            toast={toast}
            data-slot="toast"
            className="ui-popup-fade max-w-96 touch-none rounded-none border border-border bg-popover text-xs text-popover-foreground shadow-md outline-none focus-visible:ring-1 focus-visible:ring-ring data-limited:hidden data-swiping:translate-x-(--toast-swipe-movement-x) data-swiping:translate-y-(--toast-swipe-movement-y)"
          >
            <ToastPrimitive.Content className="flex items-center gap-2 p-2.5">
              <div className="min-w-0 flex-1 wrap-break-word">
                <ToastPrimitive.Title className="font-medium" />
                {toast.description && (
                  <ToastPrimitive.Description className="text-muted-foreground" />
                )}
              </div>
              <ToastPrimitive.Action
                {...getActionProps?.(toast)}
                render={<Button variant="outline" size="xs" />}
              />
              <ToastPrimitive.Close render={<Button variant="ghost" size="xs" />}>
                Dismiss
              </ToastPrimitive.Close>
            </ToastPrimitive.Content>
          </ToastPrimitive.Root>
        ))}
      </ToastPrimitive.Viewport>
    </ToastPrimitive.Portal>
  );
}
