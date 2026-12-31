"use client";

import * as React from "react";
import { Select as SelectPrimitive } from "radix-ui";
import { cn } from "@/lib/utils";
import { ChevronDownIcon, CheckIcon, ChevronUpIcon } from "lucide-react";

/**
 * 内部用于映射空字符串的特殊值（Radix Select 不允许 Item value 为空字符串）
 */
const EMPTY_SELECT_VALUE = "__CXC_EMPTY_VALUE__";

function Select({
  ...props
}: React.ComponentProps<typeof SelectPrimitive.Root>) {
  return <SelectPrimitive.Root data-slot="select" {...props} />;
}

function SelectGroup({
  className,
  ...props
}: React.ComponentProps<typeof SelectPrimitive.Group>) {
  return (
    <SelectPrimitive.Group
      data-slot="select-group"
      className={cn("scroll-my-1 p-1", className)}
      {...props}
    />
  );
}

function SelectValue({
  ...props
}: React.ComponentProps<typeof SelectPrimitive.Value>) {
  return <SelectPrimitive.Value data-slot="select-value" {...props} />;
}

function SelectTrigger({
  className,
  size = "default",
  children,
  ...props
}: React.ComponentProps<typeof SelectPrimitive.Trigger> & {
  size?: "default" | "sm" | "xs";
}) {
  return (
    <SelectPrimitive.Trigger
      data-slot="select-trigger"
      data-size={size}
      className={cn(
        "group/select-trigger flex w-full items-center justify-between gap-1.5 rounded-md border border-border bg-input text-foreground transition-[border-color,background-color,box-shadow] duration-150 outline-none select-none cursor-pointer",
        "hover:border-border-strong",
        "focus-visible:border-primary focus-visible:bg-card focus-visible:ring-2 focus-visible:ring-primary/20",
        "data-[state=open]:border-primary data-[state=open]:bg-card data-[state=open]:ring-2 data-[state=open]:ring-primary/20",
        "disabled:cursor-not-allowed disabled:opacity-50",
        "data-[placeholder]:text-subtle-foreground",
        "data-[size=default]:h-8 data-[size=default]:px-2.5 data-[size=default]:text-[13px]",
        "data-[size=sm]:h-7 data-[size=sm]:px-2.5 data-[size=sm]:text-xs",
        "data-[size=xs]:h-6 data-[size=xs]:px-2 data-[size=xs]:text-xs",
        "*:data-[slot=select-value]:line-clamp-1 *:data-[slot=select-value]:flex *:data-[slot=select-value]:items-center *:data-[slot=select-value]:gap-1.5",
        "[&_svg]:pointer-events-none [&_svg]:shrink-0",
        className,
      )}
      {...props}
    >
      {children}
      <SelectPrimitive.Icon asChild>
        <ChevronDownIcon className="size-3.5 shrink-0 text-subtle-foreground transition-transform duration-150 group-data-[state=open]/select-trigger:rotate-180 group-data-[state=open]/select-trigger:text-primary" />
      </SelectPrimitive.Icon>
    </SelectPrimitive.Trigger>
  );
}

function SelectContent({
  className,
  children,
  position = "popper",
  align = "start",
  sideOffset = 4,
  ...props
}: React.ComponentProps<typeof SelectPrimitive.Content>) {
  return (
    <SelectPrimitive.Portal>
      <SelectPrimitive.Content
        data-slot="select-content"
        data-align-trigger={position === "item-aligned"}
        className={cn(
          "relative z-[100] max-h-72 min-w-[var(--radix-select-trigger-width)] overflow-hidden rounded-lg border border-border-strong bg-popover text-popover-foreground shadow-lg duration-150 outline-none",
          "data-[state=open]:animate-in data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 data-[state=closed]:zoom-out-95 data-[state=open]:zoom-in-95",
          "data-[side=bottom]:slide-in-from-top-1 data-[side=top]:slide-in-from-bottom-1 data-[side=left]:slide-in-from-right-1 data-[side=right]:slide-in-from-left-1",
          position === "popper" &&
            "data-[side=bottom]:translate-y-1 data-[side=top]:-translate-y-1",
          className,
        )}
        position={position}
        align={align}
        sideOffset={sideOffset}
        {...props}
      >
        <SelectScrollUpButton />
        <SelectPrimitive.Viewport
          data-position={position}
          className={cn(
            "max-h-60 overflow-y-auto p-1",
            position === "popper" &&
              "w-full min-w-[var(--radix-select-trigger-width)]",
          )}
        >
          {children}
        </SelectPrimitive.Viewport>
        <SelectScrollDownButton />
      </SelectPrimitive.Content>
    </SelectPrimitive.Portal>
  );
}

function SelectLabel({
  className,
  ...props
}: React.ComponentProps<typeof SelectPrimitive.Label>) {
  return (
    <SelectPrimitive.Label
      data-slot="select-label"
      className={cn(
        "px-2 py-1 text-xs font-medium text-subtle-foreground",
        className,
      )}
      {...props}
    />
  );
}

function SelectItem({
  className,
  children,
  ...props
}: React.ComponentProps<typeof SelectPrimitive.Item>) {
  return (
    <SelectPrimitive.Item
      data-slot="select-item"
      className={cn(
        "relative flex w-full cursor-pointer select-none items-center rounded-md py-1.5 pl-2.5 pr-7 text-xs font-normal outline-none transition-colors duration-100",
        "text-foreground hover:bg-accent",
        "focus:bg-primary/10 focus:text-primary data-[highlighted]:bg-accent data-[highlighted]:text-foreground",
        "data-[state=checked]:font-medium data-[state=checked]:text-primary",
        "data-disabled:pointer-events-none data-disabled:opacity-45",
        className,
      )}
      {...props}
    >
      <SelectPrimitive.ItemText>{children}</SelectPrimitive.ItemText>
      <span className="pointer-events-none absolute right-2 flex size-3.5 items-center justify-center">
        <SelectPrimitive.ItemIndicator>
          <CheckIcon className="size-3.5 text-primary" />
        </SelectPrimitive.ItemIndicator>
      </span>
    </SelectPrimitive.Item>
  );
}

function SelectSeparator({
  className,
  ...props
}: React.ComponentProps<typeof SelectPrimitive.Separator>) {
  return (
    <SelectPrimitive.Separator
      data-slot="select-separator"
      className={cn("pointer-events-none -mx-1 my-1 h-px bg-border", className)}
      {...props}
    />
  );
}

function SelectScrollUpButton({
  className,
  ...props
}: React.ComponentProps<typeof SelectPrimitive.ScrollUpButton>) {
  return (
    <SelectPrimitive.ScrollUpButton
      data-slot="select-scroll-up-button"
      className={cn(
        "z-10 flex cursor-default items-center justify-center bg-popover py-1 text-subtle-foreground transition-colors hover:text-foreground",
        className,
      )}
      {...props}
    >
      <ChevronUpIcon className="size-3.5" />
    </SelectPrimitive.ScrollUpButton>
  );
}

function SelectScrollDownButton({
  className,
  ...props
}: React.ComponentProps<typeof SelectPrimitive.ScrollDownButton>) {
  return (
    <SelectPrimitive.ScrollDownButton
      data-slot="select-scroll-down-button"
      className={cn(
        "z-10 flex cursor-default items-center justify-center bg-popover py-1 text-subtle-foreground transition-colors hover:text-foreground",
        className,
      )}
      {...props}
    >
      <ChevronDownIcon className="size-3.5" />
    </SelectPrimitive.ScrollDownButton>
  );
}

export interface SelectOptionItem {
  value: string;
  label: React.ReactNode;
  disabled?: boolean;
}

export interface CxcSelectProps {
  id?: string;
  value?: string;
  defaultValue?: string;
  onValueChange?: (value: string) => void;
  options: (string | SelectOptionItem)[];
  placeholder?: string;
  disabled?: boolean;
  size?: "default" | "sm" | "xs";
  className?: string;
  triggerClassName?: string;
  contentClassName?: string;
}

function CxcSelect({
  id,
  value,
  defaultValue,
  onValueChange,
  options,
  placeholder,
  disabled,
  size = "default",
  triggerClassName,
  contentClassName,
}: CxcSelectProps) {
  const normalizedOptions: SelectOptionItem[] = React.useMemo(() => {
    const list = options.map((opt) =>
      typeof opt === "string" ? { value: opt, label: opt } : opt,
    );
    if (value && !list.some((opt) => opt.value === value)) {
      list.push({ value, label: value });
    }
    return list;
  }, [options, value]);

  const internalValue = value === "" ? EMPTY_SELECT_VALUE : value;
  const internalDefault = defaultValue === "" ? EMPTY_SELECT_VALUE : defaultValue;

  const handleValueChange = (val: string) => {
    const next = val === EMPTY_SELECT_VALUE ? "" : val;
    onValueChange?.(next);
  };

  return (
    <Select
      value={internalValue}
      defaultValue={internalDefault}
      onValueChange={handleValueChange}
      disabled={disabled}
    >
      <SelectTrigger id={id} size={size} className={triggerClassName}>
        <SelectValue placeholder={placeholder} />
      </SelectTrigger>
      <SelectContent className={contentClassName}>
        {normalizedOptions.map((opt) => (
          <SelectItem
            key={opt.value}
            value={opt.value === "" ? EMPTY_SELECT_VALUE : opt.value}
            disabled={opt.disabled}
          >
            {opt.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}

export {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectScrollDownButton,
  SelectScrollUpButton,
  SelectSeparator,
  SelectTrigger,
  SelectValue,
  CxcSelect,
  EMPTY_SELECT_VALUE,
};
