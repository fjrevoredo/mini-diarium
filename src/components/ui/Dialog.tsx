import type { ComponentProps } from 'solid-js';
import { Dialog as KobalteDialog } from '@kobalte/core/dialog';
import { keepFocusInside } from '../../lib/focus-guard';

type ContentProps = ComponentProps<typeof KobalteDialog.Content<'div'>>;

function Content(props: ContentProps) {
  return <KobalteDialog.Content onOpenAutoFocus={keepFocusInside} {...props} />;
}

function Root(props: ComponentProps<typeof KobalteDialog>) {
  return <KobalteDialog {...props} />;
}

/**
 * Kobalte's `Dialog`, with a `Content` that does not take focus from a field inside the dialog that
 * the user already uses. App code imports `Dialog` from here, not from `@kobalte/core/dialog`.
 */
export const Dialog = Object.assign(Root, {
  Portal: KobalteDialog.Portal,
  Overlay: KobalteDialog.Overlay,
  Content,
  Title: KobalteDialog.Title,
  Description: KobalteDialog.Description,
  CloseButton: KobalteDialog.CloseButton,
});
