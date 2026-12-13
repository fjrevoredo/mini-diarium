// Runs in the external test driver. The installed wrapper lives for one scenario.
export async function withIPC(page, command, mode, scenario, expected = 1) {
  if (!/^[a-z_]+$/.test(command) || !['request', 'response', 'fail'].includes(mode))
    throw new Error('invalid interception');
  await page.evaluate(
    ({ command, mode }) => {
      if (window.__fenmarkProbe) throw new Error('already intercepted');
      const original = window.fetch;
      let release;
      const gate = new Promise((resolve) => {
        release = resolve;
      });
      const state = { original, release, events: [], hit: false };
      window.__fenmarkProbe = state;
      window.fetch = async (input, init) => {
        if (String(input?.url ?? input) !== 'http://ipc.localhost/' + command)
          return original.call(window, input, init);
        const event = { command, sequence: state.events.length + 1, at: performance.now() };
        state.events.push(event);
        if (event.sequence !== 1) return original.call(window, input, init);
        if (mode === 'response') {
          const response = await original.call(window, input, init);
          state.hit = true;
          await gate;
          return response;
        }
        state.hit = true;
        if (mode === 'fail')
          return new Response(JSON.stringify('synthetic failure'), {
            headers: { 'Content-Type': 'application/json', 'Tauri-Response': 'error' },
          });
        await gate;
        return original.call(window, input, init);
      };
    },
    { command, mode },
  );
  const control = {
    wait: async (timeout = 5000) => {
      const deadline = Date.now() + timeout;
      async function waitForHit() {
        if (await page.evaluate(() => window.__fenmarkProbe.hit)) return;
        if (Date.now() >= deadline) throw new Error('interception timeout');
        await new Promise((resolve) => setTimeout(resolve, 20));
        return waitForHit();
      }
      return waitForHit();
    },
    release: () =>
      page.evaluate(() => {
        window.__fenmarkProbe.release();
      }),
  };
  try {
    await scenario(control);
    const events = await page.evaluate(() => window.__fenmarkProbe.events);
    if (events.length !== expected) throw new Error('unexpected IPC count');
    return events;
  } finally {
    await page.evaluate(() => {
      const state = window.__fenmarkProbe;
      if (state) {
        window.fetch = state.original;
        state.release();
        delete window.__fenmarkProbe;
      }
    });
  }
}
