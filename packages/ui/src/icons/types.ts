import type { ComponentProps } from "react";

export type IconProps = ComponentProps<"svg"> & { variant?: "default"; size?: number };
