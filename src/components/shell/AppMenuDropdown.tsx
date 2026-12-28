import type { RefObject } from "react";
import { useI18n } from "../../i18n";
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
  const { t } = useI18n();
  const items: PopoverMenuItem[] = [
    {
      id: "new-project",
      label: t("menu.newProject"),
      icon: "note_add",
      shortcut: "Ctrl+N",
      onSelect: onNewProject,
    },
    {
      id: "open-project",
      label: t("menu.openProject"),
      icon: "folder_open",
      shortcut: "Ctrl+O",
      onSelect: onOpenProject,
    },
    {
      id: "save-project",
      label: t("menu.saveProject"),
      icon: "save",
      shortcut: "Ctrl+S",
      disabled: !hasProject,
      onSelect: onSaveProject,
    },
    ...(onSaveAs
      ? [
          {
            id: "save-as",
            label: t("menu.saveProjectAs"),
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
            label: t("menu.projectProperties"),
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
            label: t("menu.importAo3"),
            icon: "cloud_download",
            onSelect: onOpenAo3Import,
          } satisfies PopoverMenuItem,
        ]
      : []),
    ...(onOpenLore
      ? [
          {
            id: "lore-graph",
            label: t("menu.loreGraph"),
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
            label: t("menu.taskManager"),
            icon: "monitoring",
            onSelect: onOpenTaskManager,
          } satisfies PopoverMenuItem,
        ]
      : []),
    ...(onOpenPlugins
      ? [
          {
            id: "plugins",
            label: t("menu.plugins"),
            icon: "extension",
            onSelect: onOpenPlugins,
          } satisfies PopoverMenuItem,
        ]
      : []),
    ...(onOpenSkills
      ? [
          {
            id: "skills",
            label: t("menu.skills"),
            icon: "menu_book",
            onSelect: onOpenSkills,
          } satisfies PopoverMenuItem,
        ]
      : []),
    ...(onOpenMarketplace
      ? [
          {
            id: "marketplace",
            label: t("menu.marketplace"),
            icon: "storefront",
            onSelect: onOpenMarketplace,
          } satisfies PopoverMenuItem,
        ]
      : []),
    { type: "divider", id: "div-system" },
    {
      id: "preferences",
      label: t("menu.preferences"),
      icon: "tune",
      shortcut: "Ctrl+,",
      onSelect: onOpenSettings,
    },
    ...(onOpenHelp
      ? [
          {
            id: "help-guide",
            label: t("menu.helpGuide"),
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
            label: t("menu.welcomeScreen"),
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
      ariaLabel={t("menu.ariaLabel")}
      className="app-menu-dropdown"
    />
  );
}
