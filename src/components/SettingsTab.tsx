import { For } from "solid-js";

import type { DictKey } from "../i18n";
import { localeLabel } from "../i18n";
import {
  IDLE_THRESHOLDS,
  type Quality,
  type SettingKey,
  type Settings,
  type UiLanguage,
} from "../lib/ipc";
import { Segmented, ToggleRow } from "./Widgets";

type ToggleKey =
  | "idleBoost"
  | "idleOnly"
  | "backgroundSnow"
  | "frost"
  | "cursorInteraction"
  | "shakeToShed";

const TOGGLES: ReadonlyArray<{ key: ToggleKey; title: DictKey; hint: DictKey }> = [
  { key: "idleBoost", title: "settings.toggle.idleBoost.title", hint: "settings.toggle.idleBoost.hint" },
  { key: "idleOnly", title: "settings.toggle.idleOnly.title", hint: "settings.toggle.idleOnly.hint" },
  {
    key: "backgroundSnow",
    title: "settings.toggle.backgroundSnow.title",
    hint: "settings.toggle.backgroundSnow.hint",
  },
  { key: "frost", title: "settings.toggle.frost.title", hint: "settings.toggle.frost.hint" },
  {
    key: "cursorInteraction",
    title: "settings.toggle.cursorInteraction.title",
    hint: "settings.toggle.cursorInteraction.hint",
  },
  {
    key: "shakeToShed",
    title: "settings.toggle.shakeToShed.title",
    hint: "settings.toggle.shakeToShed.hint",
  },
];

export function SettingsTab(props: {
  settings: Settings;
  t: (key: DictKey, vars?: Record<string, string | number>) => string;
  onChange: (key: SettingKey, value: unknown) => void;
}) {
  const quality = (value: Quality): DictKey => `settings.quality.${value}` as DictKey;

  return (
    <div class="tab-enter flex flex-col gap-3">
      <section class="card !py-1.5">
        <For each={TOGGLES}>
          {(row, index) => (
            <>
              {index() > 0 ? <div class="h-px bg-[#e4d2b3]" /> : null}
              <ToggleRow
                title={props.t(row.title)}
                hint={props.t(row.hint)}
                checked={props.settings[row.key]}
                onChange={(value) => props.onChange(row.key, value)}
              />
            </>
          )}
        </For>
      </section>

      <section class="card flex flex-col gap-4">
        <Segmented
          label={props.t("settings.seg.idle")}
          value={props.settings.idleThresholdMin}
          options={IDLE_THRESHOLDS.map((value) => ({
            value: value as number,
            label: props.t(`settings.seg.idle.${value}` as DictKey),
          }))}
          onChange={(value) => props.onChange("idleThresholdMin", value)}
        />
        <Segmented
          label={props.t("settings.seg.quality")}
          value={props.settings.quality}
          options={(["high", "balanced", "battery"] as const).map((value) => ({
            value,
            label: props.t(quality(value)),
          }))}
          onChange={(value) => props.onChange("quality", value)}
        />
        <Segmented
          label={props.t("settings.seg.language")}
          value={props.settings.uiLanguage}
          options={(
            [
              { value: "auto", label: props.t("settings.language.auto") },
              { value: "zh-CN", label: localeLabel("zh-CN") },
              { value: "zh-TW", label: localeLabel("zh-TW") },
              { value: "en-US", label: localeLabel("en-US") },
            ] as ReadonlyArray<{ value: UiLanguage; label: string }>
          )}
          onChange={(value) => props.onChange("uiLanguage", value)}
        />
      </section>

      <section class="card !py-1.5">
        <ToggleRow
          title={props.t("settings.toggle.launch.title")}
          hint={props.t("settings.toggle.launch.hint")}
          checked={props.settings.launchAtLogin}
          onChange={(value) => props.onChange("launchAtLogin", value)}
        />
        <p class="pb-2 text-[10.5px] leading-relaxed text-[#a08d77]">{props.t("settings.launch.note")}</p>
      </section>
    </div>
  );
}
