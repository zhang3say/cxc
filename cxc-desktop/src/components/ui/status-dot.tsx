import { cn } from "@/lib/utils";

export type StatusTone = "ok" | "warn" | "danger" | "idle";

const TONE_CLASSES: Record<StatusTone, string> = {
  ok: "bg-status-ok-dot",
  warn: "bg-status-warn-dot",
  danger: "bg-status-danger",
  idle: "bg-border-strong",
};

interface StatusDotProps {
  tone: StatusTone;
  size?: "sm" | "default";
  title?: string;
  className?: string;
}

export function StatusDot({
  tone,
  size = "default",
  title,
  className,
}: StatusDotProps) {
  return (
    <span
      title={title}
      aria-hidden={title ? undefined : "true"}
      className={cn(
        "inline-block shrink-0 rounded-full",
        size === "sm" ? "size-1.5" : "size-2",
        TONE_CLASSES[tone],
        className,
      )}
    />
  );
}
