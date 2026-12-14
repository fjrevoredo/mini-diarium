// Kobalte moves focus two animation frames after an overlay opens or closes, and it does not check
// where focus is at that time. On a slow machine the user can already type in a field by then, and
// the late move sends the rest of the input to another element. These functions cancel the move.

/**
 * `onOpenAutoFocus` handler: keeps focus where it is when it is already inside the overlay.
 */
export function keepFocusInside(event: Event): void {
  const container = event.currentTarget as HTMLElement;
  if (container.contains(document.activeElement)) event.preventDefault();
}

/**
 * `ref` for a `DropdownMenu.Content`: keep focus in a field or dialog the user has
 * already moved to while the menu opens or closes.
 *
 * `onCloseAutoFocus` cannot do this, because Kobalte's menu focuses its trigger directly after that
 * handler and ignores `preventDefault()`. This listener runs before Kobalte's own listener and stops
 * the event.
 */
export function keepFocusOutside(content: HTMLElement): void {
  // A fast selection can hand off focus before the opening animation finishes.
  // Allow the initial move from the opener, but never reclaim a newly focused field.
  const opener = document.activeElement;
  function guard(event: Event) {
    const active = document.activeElement;
    if (!active || active === document.body || content.contains(active)) return;
    if (event.type === 'focusTrap.initialFocus' && active === opener) return;
    event.preventDefault();
    event.stopImmediatePropagation();
  }
  content.addEventListener('focusTrap.initialFocus', guard);
  content.addEventListener('focusTrap.finalFocus', guard);
}
