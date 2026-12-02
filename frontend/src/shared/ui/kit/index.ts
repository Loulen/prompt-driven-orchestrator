/**
 * The shared design system's primitives (ADR-0091): the core draws its
 * controls with them, and `@pdo/extension-ui` hands them to the extensions
 * (`../../extensions/uiModule.ts`), types included
 * (`public/shared/pdo-extension-ui.d.ts`).
 */
export { Kbd, TextTooltip, Tooltip } from "./tip";
export type { KbdProps, TextTooltipProps, TooltipProps } from "./tip";
export { Button, Checkbox, Field, IconButton, Segmented, Switch, TextArea, TextInput } from "./controls";
export { SplitButton } from "./splitButton";
export { usePending } from "./pending";
export type { Pending } from "./pending";
export type { SplitButtonProps } from "./splitButton";
export type {
  ButtonProps,
  CheckboxProps,
  FieldProps,
  IconButtonProps,
  SegmentedItem,
  SegmentedProps,
  SwitchProps,
  TextAreaProps,
  TextInputProps,
} from "./controls";
export { Avatar, AvatarStack } from "./avatar";
export type { AvatarProps, AvatarSize, AvatarStackProps, StackPerson } from "./avatar";
export { AVATAR_HUES, avatarHue, avatarIdentity, personColor, personStyle } from "./avatarHue";
export type { Person } from "./avatarHue";
export { Banner, Chip, EmptyState, KeyValue, Section, Tabs } from "./structure";
export type {
  BannerProps,
  ChipProps,
  EmptyStateProps,
  KeyValueRow,
  SectionProps,
  TabItem,
  TabsProps,
} from "./structure";
export { Menu, Popover } from "./menu";
export type { MenuEntry, MenuItem, MenuProps, MenuReasonsAt, PopoverProps } from "./menu";
export { Select } from "./Select";
export type { SelectOption, SelectProps } from "./Select";
export { ConfirmDialog, Modal } from "./Modal";
export type { ConfirmDialogProps, ModalProps } from "./Modal";
export { StatusIcon } from "./tone";
export type { StatusIconProps } from "./tone";
export type { Icon, StatusShape, StatusTone, Tone } from "./tones";
export { toast } from "./toast";
export type { ToastKind, ToastOptions } from "./toast";
