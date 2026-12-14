//! UI language resolution and the handful of strings used outside the webview
//! (tray menu, status text). The panel carries its own, larger dictionary.

use super::settings::UiLanguage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    EnUs,
    ZhCn,
    ZhTw,
}

impl Lang {
    pub fn tag(self) -> &'static str {
        match self {
            Lang::EnUs => "en-US",
            Lang::ZhCn => "zh-CN",
            Lang::ZhTw => "zh-TW",
        }
    }

    /// Resolve the effective language from the setting, falling back to the OS UI language.
    pub fn resolve(ui: UiLanguage) -> Lang {
        match ui {
            UiLanguage::EnUs => Lang::EnUs,
            UiLanguage::ZhCn => Lang::ZhCn,
            UiLanguage::ZhTw => Lang::ZhTw,
            UiLanguage::Auto => Lang::system(),
        }
    }

    /// Windows UI language → one of the three supported tags (anything else → en-US).
    pub fn system() -> Lang {
        #[cfg(windows)]
        {
            // GetUserDefaultUILanguage returns a LANGID: primary in the low 10 bits,
            // sublanguage in the high 6 bits.
            let langid = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
            let primary = langid & 0x03ff;
            let sub = langid >> 10;
            if primary == 0x04 {
                // LANG_CHINESE: 1 = traditional, 3 = Hong Kong, 5 = Macau,
                // 2 = simplified, 4 = Singapore.
                return match sub {
                    0x01 | 0x03 | 0x05 => Lang::ZhTw,
                    _ => Lang::ZhCn,
                };
            }
            Lang::EnUs
        }
        #[cfg(not(windows))]
        {
            Lang::EnUs
        }
    }

    pub fn tr(self, key: Key) -> &'static str {
        let table = match self {
            Lang::EnUs => EN,
            Lang::ZhCn => ZH_CN,
            Lang::ZhTw => ZH_TW,
        };
        table[key as usize]
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Key {
    AppName,
    Open,
    Bury,
    Plow,
    Clear,
    Snooze,
    Snooze15,
    Snooze60,
    SnoozeTomorrow,
    Wake,
    Enabled,
    Quit,
    NextPlowIn,
    OverlayUnavailable,
    Tooltip,
}

const COUNT: usize = Key::Tooltip as usize + 1;

const EN: [&str; COUNT] = [
    "chrisnow",
    "Open chrisnow…",
    "Bury my desktop",
    "Send the plow",
    "Clear snow now",
    "Snooze",
    "15 min",
    "1 hour",
    "Until tomorrow",
    "Wake up now",
    "Snow enabled",
    "Quit chrisnow",
    "Next plow in {n} min",
    "Overlay unavailable",
    "Snow on your desktop",
];

const ZH_CN: [&str; COUNT] = [
    "chrisnow",
    "打开 chrisnow…",
    "让桌面被雪埋住",
    "叫铲雪车",
    "立即清雪",
    "暂停下雪",
    "15 分钟",
    "1 小时",
    "到明天",
    "恢复下雪",
    "下雪已开启",
    "退出 chrisnow",
    "下次铲雪还有 {n} 分钟",
    "覆盖层不可用",
    "桌面上的雪",
];

const ZH_TW: [&str; COUNT] = [
    "chrisnow",
    "開啟 chrisnow…",
    "讓桌面被雪埋住",
    "叫鏟雪車",
    "立即清雪",
    "暫停下雪",
    "15 分鐘",
    "1 小時",
    "到明天",
    "恢復下雪",
    "下雪已開啟",
    "結束 chrisnow",
    "下次鏟雪還有 {n} 分鐘",
    "覆蓋層無法使用",
    "桌面上的雪",
];

impl Lang {
    pub fn next_plow(&self, minutes: i64) -> String {
        self.tr(Key::NextPlowIn).replace("{n}", &minutes.max(0).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_setting_wins_over_system() {
        assert_eq!(Lang::resolve(UiLanguage::ZhTw), Lang::ZhTw);
        assert_eq!(Lang::resolve(UiLanguage::EnUs), Lang::EnUs);
    }

    #[test]
    fn tables_are_consistent() {
        for key_idx in 0..COUNT {
            for lang in [Lang::EnUs, Lang::ZhCn, Lang::ZhTw] {
                let s = match lang {
                    Lang::EnUs => EN[key_idx],
                    Lang::ZhCn => ZH_CN[key_idx],
                    Lang::ZhTw => ZH_TW[key_idx],
                };
                assert!(!s.is_empty());
            }
        }
    }
}
