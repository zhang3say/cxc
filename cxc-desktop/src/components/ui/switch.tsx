import * as React from "react";
import { cn } from "@/lib/utils";

interface SwitchProps
  extends Omit<React.ComponentProps<"button">, "onChange" | "role"> {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  size?: "sm" | "default";
}

function Switch({
  checked,
  onCheckedChange,
  size = "default",
  disabled,
  className,
  onClick,
  ...props
}: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={(event) => {
        onClick?.(event);
        if (!event.defaultPrevented && !disabled) {
          onCheckedChange(!checked);
        }
      }}
      className={cn(
        "relative inline-flex shrink-0 cursor-pointer items-center rounded-full p-[2px] transition-colors duration-150 outline-none focus-visible:ring-2 focus-visible:ring-ring/40 focus-visible:ring-offset-1 focus-visible:ring-offset-card disabled:pointer-events-none disabled:opacity-45",
        size === "sm" ? "h-4 w-7" : "h-[18px] w-8",
        checked ? "bg-primary" : "bg-border-strong",
        className,
      )}
      {...props}
    >
      <span
        aria-hidden="true"
        className={cn(
          "pointer-events-none block rounded-full bg-white shadow-xs transition-transform duration-150 ease-[var(--ease-out)]",
          size === "sm" ? "size-3" : "size-3.5",
          checked
            ? size === "sm"
              ? "translate-x-3"
              : "translate-x-3.5"
            : "translate-x-0",
        )}
      />
    </button>
  );
}

export { Switch };
