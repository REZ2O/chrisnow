import type { Locale, UiLanguage } from "../lib/ipc";
import { enUS } from "./en-US";
import type { DictKey } from "./en-US";
import { zhCN } from "./zh-CN";
import { zhTW } from "./zh-TW";

export type { DictKey };

export const dict: Record<Locale, Record<DictKey, string>> = {
  "en-US": enUS,
  "zh-CN": zhCN,
  "zh-TW": zhTW,
};

export const LOCALES: Locale[] = ["en-US", "zh-CN", "zh-TW"];

export function isLocale(value: string): value is Locale {
  return (LOCALES as string[]).includes(value);
}

/** `auto` follows the Windows UI language the backend resolved at startup. */
export function resolveLocale(setting: UiLanguage, system: Locale): Locale {
  return setting === "auto" ? system : setting;
}

/** Replace `{name}` placeholders; unknown keys pass through untouched. */
export function format(template: string, vars?: Record<string, string | number>): string {
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (whole, key: string) =>
    key in vars ? String(vars[key]) : whole,
  );
}

export function translate(
  locale: Locale,
  key: DictKey,
  vars?: Record<string, string | number>,
): string {
  const table = dict[locale] ?? dict["en-US"];
  return format(table[key] ?? dict["en-US"][key] ?? key, vars);
}

export function localeLabel(locale: Locale): string {
  switch (locale) {
    case "zh-CN":
      return "简体中文";
    case "zh-TW":
      return "繁體中文";
    default:
      return "English";
  }
}
