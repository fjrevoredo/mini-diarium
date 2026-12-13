use crate::menu::TranslatableMenuItems;
use tauri::State;

struct MenuLabels {
    quit: &'static str,
    preferences: &'static str,
    #[cfg(not(target_os = "macos"))]
    file_menu: &'static str,
}

/// Map locale code → static menu label strings.
/// Add a new `"xx" =>` arm here whenever a new community locale JSON file is
/// added to `src/i18n/locales/` — the key must match the locale code used in
/// the frontend `localeMap` in `src/i18n/index.ts`.
fn labels_for_locale(locale: &str) -> MenuLabels {
    match locale {
        "es" => MenuLabels {
            quit: "Salir",
            preferences: "Preferencias...",
            #[cfg(not(target_os = "macos"))]
            file_menu: "Archivo",
        },
        "de" => MenuLabels {
            quit: "Beenden",
            preferences: "Einstellungen...",
            #[cfg(not(target_os = "macos"))]
            file_menu: "Datei",
        },
        "it" => MenuLabels {
            quit: "Esci",
            preferences: "Preferenze...",
            #[cfg(not(target_os = "macos"))]
            file_menu: "File",
        },
        "hi" => MenuLabels {
            quit: "बाहर निकलें",
            preferences: "प्राथमिकताएं...",
            #[cfg(not(target_os = "macos"))]
            file_menu: "फ़ाइल",
        },
        "ja" => MenuLabels {
            quit: "終了",
            preferences: "環境設定...",
            #[cfg(not(target_os = "macos"))]
            file_menu: "ファイル",
        },
        "pt-BR" => MenuLabels {
            quit: "Sair",
            preferences: "Preferências...",
            #[cfg(not(target_os = "macos"))]
            file_menu: "Arquivo",
        },
        "ru" => MenuLabels {
            quit: "Выйти",
            preferences: "Настройки...",
            #[cfg(not(target_os = "macos"))]
            file_menu: "Файл",
        },
        "zh-CN" => MenuLabels {
            quit: "退出",
            preferences: "首选项...",
            #[cfg(not(target_os = "macos"))]
            file_menu: "文件",
        },
        "fr" => MenuLabels {
            quit: "Quitter",
            preferences: "Préférences...",
            #[cfg(not(target_os = "macos"))]
            file_menu: "Fichier",
        },
        // Default / fallback — English for any unknown locale code
        _ => MenuLabels {
            quit: "Quit",
            preferences: "Preferences...",
            #[cfg(not(target_os = "macos"))]
            file_menu: "File",
        },
    }
}

/// Update all native menu item texts to match the given locale code.
/// Called from the frontend `createEffect` whenever `preferences().language` changes.
/// Unknown locale codes silently fall back to English.
#[tauri::command]
pub fn update_menu_locale(
    locale: String,
    state: State<TranslatableMenuItems>,
) -> Result<(), String> {
    let l = labels_for_locale(&locale);
    state.quit.set_text(l.quit).map_err(|e| e.to_string())?;

    state
        .preferences
        .set_text(l.preferences)
        .map_err(|e| e.to_string())?;
    #[cfg(not(target_os = "macos"))]
    {
        state
            .file_menu
            .set_text(l.file_menu)
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::labels_for_locale;

    #[test]
    fn pt_br_arm_returns_brazilian_portuguese_labels() {
        let l = labels_for_locale("pt-BR");
        assert_eq!(l.preferences, "Preferências...");
        assert_eq!(l.quit, "Sair");
        #[cfg(not(target_os = "macos"))]
        assert_eq!(l.file_menu, "Arquivo");
    }

    #[test]
    fn ru_arm_returns_russian_labels() {
        let l = labels_for_locale("ru");
        assert_eq!(l.preferences, "Настройки...");
        #[cfg(not(target_os = "macos"))]
        assert_eq!(l.file_menu, "Файл");
    }

    #[test]
    fn zh_cn_arm_returns_chinese_labels() {
        let l = labels_for_locale("zh-CN");
        assert_eq!(l.preferences, "首选项...");
        #[cfg(not(target_os = "macos"))]
        assert_eq!(l.file_menu, "文件");
    }

    #[test]
    fn ja_arm_returns_japanese_labels() {
        let l = labels_for_locale("ja");
        assert_eq!(l.preferences, "環境設定...");
        #[cfg(not(target_os = "macos"))]
        assert_eq!(l.file_menu, "ファイル");
    }

    #[test]
    fn remaining_locale_arms_return_their_own_labels() {
        for (locale, preferences) in [
            ("es", "Preferencias..."),
            ("de", "Einstellungen..."),
            ("it", "Preferenze..."),
            ("hi", "प्राथमिकताएं..."),
        ] {
            assert_eq!(labels_for_locale(locale).preferences, preferences);
        }
    }

    #[test]
    fn unknown_locale_falls_back_to_english() {
        let l = labels_for_locale("xx");
        assert_eq!(l.preferences, "Preferences...");
        #[cfg(not(target_os = "macos"))]
        assert_eq!(l.file_menu, "File");
    }
}
