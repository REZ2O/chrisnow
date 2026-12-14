import type { UnlistenFn } from "@tauri-apps/api/event";
import { createMemo, createSignal, onCleanup, onMount, Show } from "solid-js";

import { SettingsTab } from "./components/SettingsTab";
import { WeatherTab } from "./components/WeatherTab";
import { Chip, Switch } from "./components/Widgets";
import { CloudIcon, GearIcon, SnowflakeIcon } from "./components/icons";
import { resolveLocale, translate, type DictKey } from "./i18n";
import {
  action,
  DEFAULT_RUNTIME,
  DEFAULT_SETTINGS,
  EMPTY_STATS,
  getState,
  getStats,
  hidePanel,
  onStateChanged,
  quit as quitApp,
  setSetting,
  type ActionName,
  type Locale,
  type Runtime,
  type SettingKey,
  type Settings,
  type Stats,
} from "./lib/ipc";

type Tab = "weather" | "settings";

function withSetting(previous: Settings, key: SettingKey, value: unknown): Settings {
  const next: Record<string, unknown> = { ...previous };
  next[key] = value;
  return next as unknown as Settings;
}

export default function App() {
  const [settings, setSettings] = createSignal<Settings>(DEFAULT_SETTINGS);
  const [runtime, setRuntime] = createSignal<Runtime>(DEFAULT_RUNTIME);
  const [stats, setStats] = createSignal<Stats>(EMPTY_STATS);
  const [systemLocale, setSystemLocale] = createSignal<Locale>("en-US");
  const [version, setVersion] = createSignal("");
  const [now, setNow] = createSignal(Date.now());
  const [tab, setTab] = createSignal<Tab>("weather");
  const [buryUntil, setBuryUntil] = createSignal(0);
  const [error, setError] = createSignal<string | null>(null);

  const locale = createMemo(() => resolveLocale(settings().uiLanguage, systemLocale()));
  const t = (key: DictKey, vars?: Record<string, string | number>) =>
    translate(locale(), key, vars);

  const refresh = async () => {
    try {
      const state = await getState();
      setSettings(state.settings);
      setRuntime(state.runtime);
      setSystemLocale(state.systemLocale);
      setVersion(state.version);
      setError(null);
    } catch {
      // Running in a plain browser (`pnpm dev`): keep the defaults on screen.
    }
  };

  const applySetting = async (key: SettingKey, value: unknown) => {
    setSettings((previous) => withSetting(previous, key, value));
    try {
      await setSetting(key, value);
      setError(null);
    } catch (err) {
      setError(String(err));
      await refresh();
    }
  };

  // Sliders fire on every pointer move; coalesce to one IPC call per frame.
  let slideFrame = 0;
  const pendingSlides = new Map<SettingKey, unknown>();
  const slide = (key: SettingKey, value: unknown) => {
    setSettings((previous) => withSetting(previous, key, value));
    pendingSlides.set(key, value);
    if (slideFrame) return;
    slideFrame = requestAnimationFrame(() => {
      slideFrame = 0;
      const batch = Array.from(pendingSlides);
      pendingSlides.clear();
      for (const [batchKey, batchValue] of batch) {
        setSetting(batchKey, batchValue).catch((err) => setError(String(err)));
      }
    });
  };

  const run = async (name: ActionName, arg?: number | string) => {
    try {
      await action(name, arg);
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  };

  const bury = () => {
    setBuryUntil(Date.now() + 22_000);
    void run("bury");
  };

  const overlayFailed = () => runtime().overlay.startsWith("failed");
  const snoozed = () => {
    const until = runtime().snoozedUntil;
    return until !== null && until * 1000 > now();
  };
  const burying = () => buryUntil() > now();

  const statusText = () => {
    if (overlayFailed()) return t("app.status.failed");
    if (snoozed()) return t("app.status.snoozed");
    if (burying()) return t("app.status.blizzard");
    if (!settings().enabled) return t("app.status.paused");
    if (runtime().overlay.startsWith("starting")) return t("app.status.starting");
    return t("app.status.on");
  };

  const statusDot = () => {
    if (overlayFailed()) return "bg-[#d05a4e]";
    if (snoozed() || !settings().enabled) return "bg-[#cf9a37]";
    return "bg-[#4d8a63]";
  };

  const driftText = () => `${Math.max(0, Math.round(stats().maxDepth))} px`;

  const flakesText = () =>
    new Intl.NumberFormat(locale(), {
      notation: stats().flakes > 9999 ? "compact" : "standard",
    }).format(stats().flakes);

  const nextPlowText = () => {
    if (snoozed()) return t("chip.off");
    const at = runtime().nextPlowAt;
    if (at === null) return "—";
    const minutes = Math.max(0, Math.ceil((at * 1000 - now()) / 60_000));
    return t("weather.slider.minutes", { n: minutes });
  };

  onMount(() => {
    let unlisten: UnlistenFn | undefined;
    let disposed = false;

    const timer = window.setInterval(() => {
      setNow(Date.now());
      if (document.hidden) return;
      getStats()
        .then((value) => setStats(value))
        .catch(() => {});
      // The panel can come up before the overlay has finished booting; keep
      // asking until it stops reporting "starting", so the status line turns
      // into "snowing" on its own.
      if (runtime().overlay.startsWith("starting")) void refresh();
    }, 1000);

    void refresh();
    onStateChanged((state) => {
      if (disposed) return;
      setSettings(state.settings);
      setRuntime(state.runtime);
    })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {});

    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") void hidePanel().catch(() => {});
    };
    window.addEventListener("keydown", onKey);

    onCleanup(() => {
      disposed = true;
      unlisten?.();
      window.clearInterval(timer);
      window.removeEventListener("keydown", onKey);
      if (slideFrame) cancelAnimationFrame(slideFrame);
    });
  });

  return (
    <div class="shell" data-material={runtime().material ? "on" : "off"}>
      <header class="shrink-0 px-5 pt-4">
        <div class="flex items-center gap-3">
          <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-[10px] border border-[#8e2620]/25 bg-gradient-to-b from-[#c04439] to-[#8e2620] text-[#fff2dc] shadow-[0_1px_3px_rgba(142,38,32,0.25)]">
            <SnowflakeIcon size={19} />
          </span>
          <div class="flex min-w-0 flex-1 flex-col">
            <span class="text-[15px] font-600 leading-tight tracking-[0.01em] text-[#44322a]">
              chrisnow
            </span>
            <span
              class="mt-0.5 flex items-center gap-1.5 text-[11.5px] text-[#8a7458]"
              title={runtime().overlay}
            >
              <span class={`h-1.5 w-1.5 shrink-0 rounded-full ${statusDot()}`} />
              <span class="truncate">{statusText()}</span>
            </span>
          </div>
          <div onMouseDown={(event) => event.stopPropagation()}>
            <Switch
              checked={settings().enabled}
              onChange={(value) => void applySetting("enabled", value)}
              label={t("app.master")}
            />
          </div>
        </div>

        <div class="mt-3 flex gap-2">
          <Chip label={t("chip.drift")} value={driftText()} />
          <Chip label={t("chip.flakes")} value={flakesText()} />
          <Chip label={t("chip.next")} value={nextPlowText()} />
        </div>
      </header>

      <Show when={error()}>
        <div class="mx-5 mt-2 rounded-[10px] border border-[#b8372f]/20 bg-[#b8372f]/08 px-3 py-1.5 text-[10.5px] text-[#8e2620]">
          {error()}
        </div>
      </Show>

      <nav class="mx-5 mt-3 flex shrink-0 gap-1 rounded-full border border-[#e4d2b3] bg-[#efe1c7]/85 p-1">
        <button
          type="button"
          class="tab-pill"
          classList={{ "tab-pill-on": tab() === "weather" }}
          onClick={() => setTab("weather")}
        >
          <CloudIcon size={15} />
          <span>{t("tab.weather")}</span>
        </button>
        <button
          type="button"
          class="tab-pill"
          classList={{ "tab-pill-on": tab() === "settings" }}
          onClick={() => setTab("settings")}
        >
          <GearIcon size={15} />
          <span>{t("tab.settings")}</span>
        </button>
      </nav>

      <main class="scroll min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-5 pb-4 pt-3">
        <Show
          when={tab() === "weather"}
          fallback={
            <SettingsTab
              settings={settings()}
              t={t}
              onChange={(key, value) => void applySetting(key, value)}
            />
          }
        >
          <WeatherTab
            settings={settings()}
            snoozedUntil={runtime().snoozedUntil}
            now={now()}
            burying={burying()}
            t={t}
            onBury={bury}
            onPlow={() => void run("plow")}
            onClear={() => void run("clear")}
            onSnooze={(arg) => void run("snooze", arg)}
            onWake={() => void run("wake")}
            onSlide={slide}
          />
        </Show>
      </main>

      <footer class="flex shrink-0 items-center justify-between border-t border-[#e4d2b3] px-5 py-3 text-[11.5px] text-[#a08d77]">
        <div class="flex flex-col gap-0.5 leading-tight">
          <span
            title={`${stats().fps.toFixed(0)} fps · ${stats().cpuMs.toFixed(2)} ms cpu · ${stats().windows} windows`}
          >
            {t("footer.version", { v: version() || "0.1.0" })}
          </span>
          <span>
            create by{" "}
            <a
              href="https://github.com/REZ2O/chrisnow"
              target="_blank"
              rel="noreferrer"
              class="text-[#8e2620] underline decoration-[#cf9a37] underline-offset-2 hover:text-[#b8372f]"
            >
              @REZ2O
            </a>
          </span>
        </div>
        <button
          type="button"
          class="transition-colors hover:text-[#8e2620]"
          onClick={() => void quitApp().catch(() => {})}
        >
          {t("footer.quit")}
        </button>
      </footer>
    </div>
  );
}
