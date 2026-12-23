import type { T } from '../i18n';
import type { PluginFailureReason } from './tauri';
import { visibleText } from './untrusted-text';

type Key = Parameters<T>[0];

/**
 * The texts of `PluginError` in `rhai_loader/validate.rs`, by code. A `failures` entry has the
 * code; a refused command has only the message, which `message` recognizes.
 */
const PLUGIN_ERRORS: Readonly<Record<string, { key: Key; message: RegExp } | undefined>> = {
  unreadable: { key: 'errors.plugin.unreadable', message: /^The plugin file cannot be read: / },
  too_large: {
    key: 'errors.plugin.tooLarge',
    message: /^The plugin file is larger than 1 MiB$/,
  },
  missing_name: { key: 'errors.plugin.missingName', message: /^The plugin has no @name line$/ },
  missing_type: { key: 'errors.plugin.missingType', message: /^The plugin has no @type line$/ },
  unknown_type: {
    key: 'errors.plugin.unknownType',
    message: /^The plugin has an unknown @type: (.*)$/s,
  },
  invalid_id: { key: 'errors.plugin.invalidId', message: /^The @id of the plugin is not valid\./ },
  builtin_id: {
    key: 'errors.plugin.builtinId',
    message: /^The plugin uses the ID of a built-in plugin$/,
  },
  invalid_homepage: {
    key: 'errors.plugin.invalidHomepage',
    message: /^The @homepage of the plugin is not a web address$/,
  },
  invalid_min_app_version: {
    key: 'errors.plugin.invalidMinAppVersion',
    message: /^The @min_app_version of the plugin is not a version with three numbers$/,
  },
  needs_newer_app: {
    key: 'errors.plugin.needsNewerApp',
    message: /^The plugin needs Fenmark (.*)$/s,
  },
  does_not_compile: {
    key: 'errors.plugin.doesNotCompile',
    message: /^The plugin has an error: (.*)$/s,
  },
  missing_entry_point: {
    key: 'errors.plugin.missingEntryPoint',
    message: /^The plugin has no function '(.*)' with at most one parameter$/s,
  },
  duplicate_id: {
    key: 'errors.plugin.duplicateId',
    message: /^The file '(.*)' has the same plugin ID$/s,
  },
  not_a_script_file: {
    key: 'errors.plugin.notAScriptFile',
    message: /^A plugin must be a \.rhai file$/,
  },
  invalid_file_name: {
    key: 'errors.plugin.invalidFileName',
    message: /^The name of the plugin file is not a valid file name on all systems\./,
  },
  changed_since_inspection: {
    key: 'errors.plugin.changedSinceInspection',
    message: /^The plugin file changed after you checked it\./,
  },
  already_installed: {
    key: 'errors.plugin.alreadyInstalled',
    message: /^A plugin with this ID is already installed$/,
  },
  type_changed: {
    key: 'errors.plugin.typeChanged',
    message: /^The installed plugin with this ID has another type\./,
  },
  file_name_taken: {
    key: 'errors.plugin.fileNameTaken',
    message: /^Another plugin already uses the file name '(.*)'$/s,
  },
  not_installed: {
    key: 'errors.plugin.notInstalled',
    message: /^This plugin is not installed$/,
  },
  builtin_plugin: {
    key: 'errors.plugin.builtinPlugin',
    message: /^Built-in plugins cannot be removed$/,
  },
  not_saved: { key: 'errors.plugin.notSaved', message: /^The plugin could not be saved: / },
  not_removed: { key: 'errors.plugin.notRemoved', message: /^The plugin could not be removed: / },
};

/** The text for a script that is not loaded. */
export function describePluginFailure(reason: PluginFailureReason, t: T): string {
  const known = PLUGIN_ERRORS[reason.code];
  return known
    ? t(known.key, { detail: visibleText(reason.detail ?? '') })
    : t('errors.unexpectedError');
}

/** The text for a plugin message of the backend, or `null` when `raw` is another message. */
export function describePluginMessage(raw: string, t: T): string | null {
  for (const code in PLUGIN_ERRORS) {
    const match = PLUGIN_ERRORS[code]?.message.exec(raw);
    if (match) return describePluginFailure({ code, detail: match[1] }, t);
  }
  return null;
}
