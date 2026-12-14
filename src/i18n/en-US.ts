/**
 * English is the source of truth: every other dictionary is typed against it,
 * so a missing key fails the build instead of silently rendering a raw id.
 */
export const enUS = {
  "app.status.on": "Snow is falling",
  "app.status.paused": "Snow is paused",
  "app.status.snoozed": "Snoozing",
  "app.status.starting": "Waking up the snow…",
  "app.status.failed": "Overlay unavailable",
  "app.status.blizzard": "Blizzard!",
  "app.master": "Snow",

  "tab.weather": "Weather",
  "tab.settings": "Settings",

  "weather.hero.title": "Bury my desktop",
  "weather.hero.hint": "A 22-second blizzard",
  "weather.hero.busy": "Whiteout…",

  "weather.plow.title": "Send the plow",
  "weather.plow.hint": "Clear every ledge",
  "weather.clear.title": "Clear snow",
  "weather.clear.hint": "Melt it all away",
  "weather.snooze.title": "Snooze",
  "weather.snooze.hint": "Take a break",

  "weather.snooze.15": "15 min",
  "weather.snooze.60": "1 hour",
  "weather.snooze.tomorrow": "Until tomorrow",
  "weather.snooze.wake": "Wake up now",
  "weather.snooze.until": "Back at {time}",

  "weather.slider.snowfall": "Snowfall",
  "weather.slider.accumulation": "Pile-up speed",
  "weather.slider.wind": "Wind",
  "weather.slider.plow": "The plow comes every",
  "weather.slider.minutes": "{n} min",
  "weather.slider.percent": "{n}%",

  "weather.value.off": "Off",
  "weather.value.snowfall.light": "Light",
  "weather.value.snowfall.steady": "Steady",
  "weather.value.snowfall.heavy": "Heavy",
  "weather.value.pile.slow": "Slow",
  "weather.value.pile.natural": "Natural",
  "weather.value.pile.fast": "Fast",
  "weather.value.wind.calm": "Calm",
  "weather.value.wind.breezy": "Breezy",
  "weather.value.wind.gusty": "Gusty",

  "chip.drift": "Deepest drift",
  "chip.flakes": "Flakes in the air",
  "chip.next": "Next plow",
  "chip.off": "off",

  "settings.toggle.idleBoost.title": "Boost when idle",
  "settings.toggle.idleBoost.hint": "More snow while you are away",
  "settings.toggle.idleOnly.title": "Idle only",
  "settings.toggle.idleOnly.hint": "Pause while you work",
  "settings.toggle.backgroundSnow.title": "Snow behind windows",
  "settings.toggle.backgroundSnow.hint": "Drifts fall behind other apps",
  "settings.toggle.frost.title": "Frost the edges",
  "settings.toggle.frost.hint": "Ice creeps in around the screen",
  "settings.toggle.cursorInteraction.title": "Cursor stirs the snow",
  "settings.toggle.cursorInteraction.hint": "Brush a drift to knock snow loose",
  "settings.toggle.shakeToShed.title": "Shake to shed",
  "settings.toggle.shakeToShed.hint": "Fling a window and its snow falls",

  "settings.seg.idle": "Idle after",
  "settings.seg.idle.1": "1 min",
  "settings.seg.idle.2": "2 min",
  "settings.seg.idle.5": "5 min",
  "settings.seg.idle.10": "10 min",

  "settings.seg.quality": "Quality",
  "settings.quality.high": "Ultra",
  "settings.quality.balanced": "Balanced",
  "settings.quality.battery": "Battery",

  "settings.seg.language": "Language",
  "settings.language.auto": "Follow system",

  "settings.toggle.launch.title": "Launch at login",
  "settings.toggle.launch.hint": "Start with Windows",
  "settings.launch.note": "Managed by Windows; ignored if disabled by system policy.",

  "footer.quit": "Quit chrisnow",
  "footer.version": "v{v}",
} as const;

export type DictKey = keyof typeof enUS;
