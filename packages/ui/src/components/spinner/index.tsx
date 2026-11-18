import { cva, type VariantProps } from "class-variance-authority";
import { useEffect, useState } from "react";
import { cn } from "../../lib";

const spinnerVariants = cva(
  "select-none cursor-default inline-flex items-center justify-center font-mono gap-2 whitespace-nowrap text-sm font-medium transition-all disabled:pointer-events-none disabled:opacity-50 [&_svg]:pointer-events-none [&_svg:not([class*='size-'])]:size-4 shrink-0 [&_svg]:shrink-0 outline-none focus-visible:border-ring focus-visible:ring-ring/50 focus-visible:ring-[3px] aria-invalid:ring-destructive/20 dark:aria-invalid:ring-destructive/40 aria-invalid:border-destructive",
  {
    variants: {
      size: {
        default: "text-base",
        xl: "text-2xl",
        lg: "text-lg",
        xs: "text-xs",
        sm: "text-sm",
      },
    },
    defaultVariants: {
      size: "default",
    },
  },
);

const SEQUENCES = {
  dot: ["⠁", "⠂", "⠄", "⡀", "⢀", "⠠", "⠐", "⠈"],
  dots: ["⣾", "⣽", "⣻", "⢿", "⡿", "⣟", "⣯", "⣷"],
  block: ["▖", "▘", "▝", "▗"],
  vertical: ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█", "▇", "▆", "▅", "▄", "▃", "▁"],
  horizontal: ["▉", "▊", "▋", "▌", "▍", "▎", "▏", "▎", "▍", "▌", "▋", "▊", "▉"],
  arrow: ["←", "↖", "↑", "↗", "→", "↘", "↓", "↙"],
  cross: ["┤", "┘", "┴", "└", "├", "┌", "┬", "┐"],
  triangle: ["◢", "◣", "◤", "◥"],
  square: ["◰", "◳", "◲", "◱"],
  clock: ["◴", "◷", "◶", "◵"],
  circle: ["◐", "◓", "◑", "◒"],
};

function Spinner({
  variant = "dots",
  className,
  size,
  ...props
}: React.ComponentProps<"span"> &
  VariantProps<typeof spinnerVariants> & {
    variant?:
      | "dot"
      | "dots"
      | "block"
      | "vertical"
      | "horizontal"
      | "arrow"
      | "cross"
      | "triangle"
      | "square"
      | "clock"
      | "circle";
  }) {
  const indexLength = SEQUENCES[variant].length;
  const [index, setIndex] = useState(0);

  useEffect(() => {
    const media = window.matchMedia("(prefers-reduced-motion: reduce)");
    const timer = window.setInterval(() => {
      if (!media.matches && document.documentElement.dataset.motion !== "off") {
        setIndex((previous) => (previous + 1) % indexLength);
      }
    }, 100);
    return () => window.clearInterval(timer);
  }, [indexLength]);

  return (
    <span data-slot="spinner" className={cn(spinnerVariants({ size, className }))} {...props}>
      {SEQUENCES[variant][index % indexLength]}
    </span>
  );
}

export { Spinner, spinnerVariants };
