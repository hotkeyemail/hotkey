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
        className="fixed right-6 bottom-6 z-60 flex w-96 max-w-[calc(100vw-3rem)] flex-col-reverse gap-2 outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        {toasts.map((toast) => (
          <ToastPrimitive.Root
            key={toast.id}
            toast={toast}
            data-slot="toast"
            className="ui-popup-fade touch-none rounded-none border border-background/20 bg-foreground text-sm text-background shadow-xl outline-none focus-visible:ring-1 focus-visible:ring-ring data-limited:hidden data-swiping:translate-x-(--toast-swipe-movement-x) data-swiping:translate-y-(--toast-swipe-movement-y)"
          >
            <ToastPrimitive.Content className="flex flex-wrap items-center gap-3 p-4">
              <div className="min-w-0 flex-1 basis-32 wrap-break-word">
                <ToastPrimitive.Title className="font-semibold" />
                {toast.description && <ToastPrimitive.Description className="text-background/75" />}
              </div>
              <ToastPrimitive.Action
                {...getActionProps?.(toast)}
                render={<Button variant="secondary" />}
              />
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
      </ToastPrimitive.Viewport>
    </ToastPrimitive.Portal>
  );
}
