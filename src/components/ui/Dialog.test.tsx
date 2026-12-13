import { describe, it, expect } from 'vitest';
import { createSignal } from 'solid-js';
import { render, screen, waitFor } from '@solidjs/testing-library';
import { Dialog } from './Dialog';

const frames = async (count: number) => {
  for (let i = 0; i < count; i++) {
    await new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));
  }
};

function TestDialog() {
  const [open] = createSignal(true);
  return (
    <Dialog open={open()}>
      <Dialog.Portal>
        <Dialog.Content>
          <Dialog.Title>Title</Dialog.Title>
          <button>First</button>
          <input aria-label="Password" />
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog>
  );
}

describe('Dialog', () => {
  it('moves focus to the first control when nothing in the dialog has focus', async () => {
    render(() => <TestDialog />);

    await waitFor(() => expect(screen.getByRole('button', { name: 'First' })).toHaveFocus());
  });

  it('does not take focus from a field that the user already uses', async () => {
    render(() => <TestDialog />);
    const input = await screen.findByLabelText('Password');
    input.focus();

    // Kobalte moves the initial focus two animation frames after the dialog opens.
    await frames(5);

    expect(input).toHaveFocus();
  });
});
