/** The name of the shortcut modifier on this platform: `Cmd` on macOS, `Ctrl` elsewhere. */
export function getModKeyLabel(): 'Cmd' | 'Ctrl' {
  const platform =
    (typeof navigator !== 'undefined'
      ? (navigator.userAgentData?.platform ?? navigator.platform)
      : '') ?? '';
  return /Mac/i.test(platform) ? 'Cmd' : 'Ctrl';
}
