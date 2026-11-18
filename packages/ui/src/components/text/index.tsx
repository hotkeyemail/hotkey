import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "../../lib";

const textVariants = cva("select-none cursor-default inline-flex antialiased", {
  variants: {
    type: {
      default: "font-sans",
      mono: "font-mono",
    },
    weight: {
      light: "font-light",
      default: "font-normal",
      medium: "font-medium",
      semibold: "font-semibold",
      bold: "font-bold",
    },
    size: {
      default: "text-base",
      xl: "text-2xl",
      lg: "text-lg",
      xs: "text-xs",
      sm: "text-sm",
    },
  },
  defaultVariants: {
    weight: "default",
    type: "default",
    size: "default",
  },
});

function Text({
  className,
  weight,
  type,
  size,
  ...props
}: React.ComponentProps<"span"> & VariantProps<typeof textVariants>) {
  return <span className={cn(textVariants({ type, weight, size, className }))} {...props} />;
}

export { Text, textVariants };
