import { createSignal, For, Show } from "solid-js";

import type { DictKey } from "../i18n";
import { PLOW_INTERVALS, type SettingKey, type Settings } from "../lib/ipc";
import { ClearIcon, MoonIcon, PlowIcon, SnowflakeIcon, SunIcon } from "./icons";
import { Slider, Tile } from "./Widgets";

const SNOOZE_OPTIONS: ReadonlyArray<{ arg: number | "tomorrow"; key: DictKey }> = [
  { arg: 15, key: "weather.snooze.15" },
  { arg: 60, key: "weather.snooze.60" },
  { arg: "tomorrow", key: "weather.snooze.tomorrow" },
];

function clock(at: number): string {
  const date = new Date(at * 1000);
  return `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
}

/** Three-word scale for a 0..1 slider, matching the original panel's copy. */
function scaleWord(
  t: (key: DictKey) => string,
  kind: "snowfall" | "pile" | "wind",
  value: number,
): string {
  if (value <= 0.001) return t("weather.value.off");
  const step = value < 0.25 ? 0 : value < 0.6 ? 1 : 2;
  const words = {
    snowfall: ["light", "steady", "heavy"],
    pile: ["slow", "natural", "fast"],
    wind: ["calm", "breezy", "gusty"],
  } as const;
  return t(`weather.value.${kind}.${words[kind][step]}` as DictKey);
}

export function WeatherTab(props: {
  settings: Settings;
  snoozedUntil: number | null;
  now: number;
  burying: boolean;
  t: (key: DictKey, vars?: Record<string, string | number>) => string;
  onBury: () => void;
  onPlow: () => void;
  onClear: () => void;
  onSnooze: (arg: number | "tomorrow") => void;
  onWake: () => void;
  onSlide: (key: SettingKey, value: number) => void;
}) {
  const [snoozeOpen, setSnoozeOpen] = createSignal(false);
  const snoozed = () => props.snoozedUntil !== null && props.snoozedUntil * 1000 > props.now;
  const intervalIndex = () => {
    const index = (PLOW_INTERVALS as readonly number[]).indexOf(props.settings.plowIntervalMin);
    return index < 0 ? 3 : index;
  };

  return (
    <div class="tab-enter flex flex-col gap-3">
      <button
        type="button"
        class="hero flex w-full items-center gap-3 rounded-[16px] border p-3.5 text-left"
        classList={{ "hero-busy": props.burying }}
        onClick={props.onBury}
      >
        <span class="flex h-11 w-11 shrink-0 items-center justify-center rounded-[12px] bg-[#fff3dc]/22 text-[#fff0d6]">
          <SnowflakeIcon size={23} />
        </span>
        <span class="flex min-w-0 flex-col gap-0.5">
          <span class="text-[15px] font-600 leading-tight text-[#fff6e6]">
            {props.t(props.burying ? "weather.hero.busy" : "weather.hero.title")}
          </span>
          <span class="text-[11.5px] leading-snug text-[#ffe6cf]/85">
            {props.t("weather.hero.hint")}
          </span>
        </span>
      </button>

      <div class="grid grid-cols-3 gap-2">
        <Tile
          icon={<PlowIcon size={17} />}
          title={props.t("weather.plow.title")}
          hint={props.t("weather.plow.hint")}
          accent="bg-[#b8372f]/12 text-[#b8372f]"
          onClick={props.onPlow}
        />
        <Tile
          icon={<ClearIcon size={17} />}
          title={props.t("weather.clear.title")}
          hint={props.t("weather.clear.hint")}
          accent="bg-[#cf9a37]/18 text-[#a9781f]"
          onClick={props.onClear}
        />
        <Tile
          icon={snoozed() ? <SunIcon size={17} /> : <MoonIcon size={17} />}
          title={props.t(snoozed() ? "weather.snooze.wake" : "weather.snooze.title")}
          hint={
            snoozed() && props.snoozedUntil
              ? props.t("weather.snooze.until", { time: clock(props.snoozedUntil) })
              : props.t("weather.snooze.hint")
          }
          accent="bg-[#2f6b46]/12 text-[#2f6b46]"
          onClick={() => {
            if (snoozed()) {
              props.onWake();
              setSnoozeOpen(false);
            } else {
              setSnoozeOpen((open) => !open);
            }
          }}
        />
      </div>

      <Show when={snoozeOpen() && !snoozed()}>
        <div class="card tab-enter !p-1.5">
          <div class="flex flex-col">
            <For each={SNOOZE_OPTIONS}>
              {(option) => (
                <button
                  type="button"
                  class="rounded-[10px] px-3 py-2 text-left text-[12.5px] text-[#5d4a38] transition-colors hover:bg-[#f6e9d2] hover:text-[#8e2620]"
                  onClick={() => {
                    props.onSnooze(option.arg);
                    setSnoozeOpen(false);
                  }}
                >
                  {props.t(option.key)}
                </button>
              )}
            </For>
          </div>
        </div>
      </Show>

      <section class="card flex flex-col gap-4">
        <Slider
          label={props.t("weather.slider.snowfall")}
          value={props.settings.snowfall}
          min={0}
          max={1}
          format={(value) => scaleWord(props.t, "snowfall", value)}
          onInput={(value) => props.onSlide("snowfall", value)}
        />
        <Slider
          label={props.t("weather.slider.accumulation")}
          value={props.settings.accumulation}
          min={0}
          max={1}
          format={(value) => scaleWord(props.t, "pile", value)}
          onInput={(value) => props.onSlide("accumulation", value)}
        />
        <Slider
          label={props.t("weather.slider.wind")}
          value={props.settings.wind}
          min={0}
          max={1}
          format={(value) => scaleWord(props.t, "wind", value)}
          onInput={(value) => props.onSlide("wind", value)}
        />
        <Slider
          label={props.t("weather.slider.plow")}
          value={intervalIndex()}
          min={0}
          max={PLOW_INTERVALS.length - 1}
          step={1}
          format={(index) =>
            props.t("weather.slider.minutes", { n: PLOW_INTERVALS[Math.round(index)] })
          }
          onInput={(index) => props.onSlide("plowIntervalMin", PLOW_INTERVALS[Math.round(index)])}
        />
      </section>
    </div>
  );
}
