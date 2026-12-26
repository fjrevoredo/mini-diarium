// Drives the Fenmark window through the WebView2 debug port that start.ps1 opens.
// Needs Node.js 22 or later (global WebSocket) and pwsh.
import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

export const testId = (name) => `[data-testid="${name}"]`;
export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function connect(port = 9333) {
  const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  const target = targets.find(
    (t) => t.type === 'page' && t.url.startsWith('http://tauri.localhost'),
  );
  if (!target) throw new Error('No Fenmark page on this port');
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = reject;
  });
  const pending = new Map();
  let nextId = 0;
  socket.onmessage = ({ data }) => {
    const reply = JSON.parse(data);
    const call = pending.get(reply.id);
    if (!call) return;
    pending.delete(reply.id);
    if (reply.error) call.reject(new Error(reply.error.message));
    else call.resolve(reply.result);
  };
  // Without this, a call that waits when the app stops never ends.
  socket.onclose = () => {
    for (const call of pending.values()) call.reject(new Error('Fenmark closed the connection'));
    pending.clear();
  };
  const send = (method, params = {}) =>
    new Promise((resolve, reject) => {
      if (socket.readyState !== WebSocket.OPEN) return reject(new Error('Not connected'));
      const id = ++nextId;
      pending.set(id, { resolve, reject });
      socket.send(JSON.stringify({ id, method, params }));
    });

  // Runs a function in the page. The arguments and the result must be JSON values.
  async function run(fn, ...args) {
    const { result, exceptionDetails } = await send('Runtime.evaluate', {
      expression: `(${fn})(...${JSON.stringify(args)})`,
      awaitPromise: true,
      returnByValue: true,
    });
    if (exceptionDetails)
      throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  }

  async function wait(fn, ...args) {
    const end = Date.now() + 15000;
    for (;;) {
      const value = await run(fn, ...args);
      if (value) return value;
      if (Date.now() > end) throw new Error(`Timeout: ${fn} ${JSON.stringify(args)}`);
      await sleep(50);
    }
  }

  const visible = (selector) =>
    wait((s) => !!document.querySelector(s)?.getBoundingClientRect().width, selector);

  async function click(selector) {
    await visible(selector);
    const point = await run((s) => {
      const element = document.querySelector(s);
      element.scrollIntoView({ block: 'center', behavior: 'instant' });
      const r = element.getBoundingClientRect();
      return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
    }, selector);
    for (const type of ['mousePressed', 'mouseReleased'])
      await send('Input.dispatchMouseEvent', { type, ...point, button: 'left', clickCount: 1 });
  }

  const type = (text) => send('Input.insertText', { text });

  async function fill(selector, text) {
    await visible(selector);
    await run((s) => {
      const element = document.querySelector(s);
      element.focus();
      element.select?.();
    }, selector);
    await type(text);
  }

  async function screenshot(path) {
    const { data } = await send('Page.captureScreenshot', { format: 'png' });
    await writeFile(path, Buffer.from(data, 'base64'));
  }

  return { send, run, wait, visible, click, type, fill, screenshot, close: () => socket.close() };
}

// Starts send-os-event.ps1 one time, so that an event follows the last key with no process start.
export async function osEvents(processId) {
  const script = fileURLToPath(new URL('./send-os-event.ps1', import.meta.url));
  const child = spawn('pwsh', ['-NoProfile', '-File', script, '-ProcessId', String(processId)], {
    stdio: ['pipe', 'pipe', 'inherit'],
  });
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  const expect = async (text) => {
    const { value } = await lines.next();
    if (value !== text) throw new Error(`Expected "${text}", got "${value}"`);
  };
  await expect('ready');
  return {
    send: async (name) => {
      child.stdin.write(`${name}\n`);
      await expect(`sent ${name}`);
    },
    close: () => child.stdin.end(),
  };
}
