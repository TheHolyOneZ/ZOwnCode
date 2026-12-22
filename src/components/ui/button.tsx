import { cva, type VariantProps } from "class-variance-authority";
import { Slot } from "radix-ui";
import { forwardRef } from "react";
import { cn } from "@/lib/cn";

const button = cva(
  "inline-flex items-center justify-center gap-1.5 whitespace-nowrap font-medium select-none transition-[background-color,color,opacity] duration-100 disabled:opacity-40 disabled:pointer-events-none [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        primary: "accent-fill hover:bg-[color-mix(in_oklab,var(--iris)_86%,var(--fg))]",
        secondary: "lit-2 bg-glass text-fg hover:bg-glass-2",
        ghost: "text-fg-2 hover:text-fg hover:bg-glass-2",
        subtle: "text-fg-3 hover:text-fg",
        danger: "bg-rose/12 text-rose hover:bg-rose/20",
      },
      size: {
        xs: "h-6 px-2 text-2xs rounded-[5px] [&_svg]:size-3.5",
        sm: "h-7 px-2.5 text-ui rounded-ctl [&_svg]:size-3.5",
        md: "h-8 px-3 text-ui rounded-ctl [&_svg]:size-4",
        lg: "h-9 px-4 text-ui rounded-ctl [&_svg]:size-4",
        icon: "size-7 rounded-ctl [&_svg]:size-4",
        "icon-sm": "size-6 rounded-[5px] [&_svg]:size-3.5",
      },
    },
    defaultVariants: { variant: "ghost", size: "md" },
  },
);

export interface ButtonProps
  extends React.ButtonHTMLAttributes<HTMLButtonElement>,
    VariantProps<typeof button> {
  asChild?: boolean;
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(
  ({ className, variant, size, asChild, type = "button", ...props }, ref) => {
    const Comp = asChild ? Slot.Root : "button";
    return (
      <Comp ref={ref} type={type} className={cn(button({ variant, size }), className)} {...props} />
    );
  },
);
Button.displayName = "Button";
