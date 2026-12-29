import type { IconName } from "../components/Icon.svelte";

export type TabName =
  | "portfolio"
  | "watch"
  | "market"
  | "daily"
  | "relics"
  | "inventory"
  | "settings";

export type ModuleGroupId = "trade" | "analytics" | "scanners";

export interface ModuleGroup {
  id: ModuleGroupId;
  label: string;
}

export interface NavModule {
  id: Exclude<TabName, "settings">;
  label: string;
  icon: IconName;
  group: ModuleGroupId;
}

export const MODULE_GROUPS: ModuleGroup[] = [
  { id: "trade", label: "Торговля" },
  { id: "analytics", label: "Аналитика" },
  { id: "scanners", label: "Сканеры" },
];

/**
 * Modular navigation registry grouped for the left sidebar.
 */
export const PRIMARY_MODULES: NavModule[] = [
  { id: "portfolio", label: "Ордера WFM", icon: "portfolio", group: "trade" },
  { id: "watch", label: "Желаемое", icon: "eye", group: "trade" },
  { id: "market", label: "Рынок", icon: "market", group: "analytics" },
  { id: "daily", label: "Доход дня", icon: "spark", group: "analytics" },
  { id: "relics", label: "Реликвии", icon: "relics", group: "scanners" },
  { id: "inventory", label: "Инвентарь", icon: "inventory", group: "scanners" },
];
