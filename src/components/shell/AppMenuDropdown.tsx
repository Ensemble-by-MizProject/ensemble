import type { RefObject } from "react";
import { PopoverMenu, type PopoverMenuItem } from "../ui/PopoverMenu";

export interface AppMenuDropdownProps {
  open: boolean;
  onClose: () => void;
  anchorRef: RefObject<HTMLElement | null>;
  hasProject: boolean;
  onNewProject: () => void;
  onOpenProject: () => void;
  onSaveProject: () => void;
  onSaveAs?: () => void;
  onOpenProperties?: () => void;
  onOpenAo3Import?: () => void;
  onOpenLore?: () => void;
  onOpenTaskManager?: () => void;
  onOpenPlugins?: () => void;
  onOpenSkills?: () => void;
  onOpenMarketplace?: () => void;
  onOpenSettings: () => void;
  onOpenHelp?: () => void;
  onReturnToWelcome?: () => void;
}

export function AppMenuDropdown({
  open,
  onClose,
  anchorRef,
  hasProject,
  onNewProject,
  onOpenProject,
  onSaveProject,
  onSaveAs,
  onOpenProperties,
  onOpenAo3Import,
  onOpenLore,
  onOpenTaskManager,
  onOpenPlugins,
  onOpenSkills,
  onOpenMarketplace,
  onOpenSettings,
  onOpenHelp,
  onReturnToWelcome,
}: AppMenuDropdownProps) {
  const items: PopoverMenuItem[] = [
    {
      id: "new-project",
      label: "New Project",
      icon: "note_add",
      shortcut: "Ctrl+N",
      onSelect: onNewProject,
    },
    {
      id: "open-project",
      label: "Open Project...",
      icon: "folder_open",
      shortcut: "Ctrl+O",
      onSelect: onOpenProject,
    },
    {
      id: "save-project",
      label: "Save Project",
      icon: "save",
      shortcut: "Ctrl+S",
      disabled: !hasProject,
      onSelect: onSaveProject,
    },
    ...(onSaveAs
      ? [
          {
            id: "save-as",
            label: "Save Project As...",
            icon: "save_as",
            shortcut: "Ctrl+Shift+S",
            disabled: !hasProject,
            onSelect: onSaveAs,
          } satisfies PopoverMenuItem,
        ]
      : []),
    { type: "divider", id: "div-project" },
    ...(onOpenProperties
      ? [
          {
            id: "project-properties",
            label: "Project Properties",
            icon: "description",
            disabled: !hasProject,
            onSelect: onOpenProperties,
          } satisfies PopoverMenuItem,
        ]
      : []),
    ...(onOpenAo3Import
      ? [
          {
            id: "ao3-import",
            label: "Import from AO3...",
            icon: "cloud_download",
            onSelect: onOpenAo3Import,
          } satisfies PopoverMenuItem,
        ]
      : []),
    ...(onOpenLore
      ? [
          {
            id: "lore-graph",
            label: "Lore & Graph",
            icon: "account_tree",
            disabled: !hasProject,
            onSelect: onOpenLore,
          } satisfies PopoverMenuItem,
        ]
      : []),
    ...(onOpenTaskManager
      ? [
          {
            id: "task-manager",
            label: "Task Manager",
            icon: "monitoring",
            onSelect: onOpenTaskManager,
          } satisfies PopoverMenuItem,
        ]
      : []),
    ...(onOpenPlugins
      ? [
          {
            id: "plugins",
            label: "Plugins",
            icon: "extension",
            onSelect: onOpenPlugins,
          } satisfies PopoverMenuItem,
        ]
      : []),
    ...(onOpenSkills
      ? [
          {
            id: "skills",
            label: "Skills",
            icon: "menu_book",
            onSelect: onOpenSkills,
          } satisfies PopoverMenuItem,
        ]
      : []),
    ...(onOpenMarketplace
      ? [
          {
            id: "marketplace",
            label: "Marketplace",
            icon: "storefront",
            onSelect: onOpenMarketplace,
          } satisfies PopoverMenuItem,
        ]
      : []),
    { type: "divider", id: "div-system" },
    {
      id: "preferences",
      label: "Preferences",
      icon: "tune",
      shortcut: "Ctrl+,",
      onSelect: onOpenSettings,
    },
    ...(onOpenHelp
      ? [
          {
            id: "help-guide",
            label: "Help Guide",
            icon: "help",
            shortcut: "F1",
            onSelect: onOpenHelp,
          } satisfies PopoverMenuItem,
        ]
      : []),
    ...(onReturnToWelcome && hasProject
      ? [
          {
            id: "return-welcome",
            label: "Welcome Screen",
            icon: "home",
            onSelect: onReturnToWelcome,
          } satisfies PopoverMenuItem,
        ]
      : []),
  ];

  return (
    <PopoverMenu
      open={open}
      onClose={onClose}
      anchorRef={anchorRef}
      items={items}
      width={244}
      align="left"
      ariaLabel="Application menu"
      className="app-menu-dropdown"
    />
  );
}
