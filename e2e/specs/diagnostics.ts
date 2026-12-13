/**
 * TEMPORARY: evidence for the Linux E2E failures on PR #407. Remove with the fix.
 * Records input, layer and animation events, then reports them when a test fails.
 */
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';

const OUTPUT_DIR = join(process.cwd(), '.e2e-diagnostics');

export async function installDiagnostics(): Promise<void> {
  await browser.execute(() => {
    const w = window as unknown as { __e2eDiag?: string[] };
    if (w.__e2eDiag) return;
    const log: string[] = [];
    w.__e2eDiag = log;
    const name = (n: EventTarget | null): string => {
      if (!(n instanceof Element)) return n === document ? 'document' : String(n);
      const id = n.getAttribute('data-testid') ?? n.id;
      return `${n.tagName.toLowerCase()}${id ? `#${id}` : ''}`;
    };
    const add = (line: string) => {
      log.push(`${Math.round(performance.now())} ${line}`);
      if (log.length > 400) log.shift();
    };
    for (const type of ['pointerdown', 'pointerup', 'click', 'focusin']) {
      document.addEventListener(
        type,
        (e) => {
          const p = e as MouseEvent;
          add(`${type} ${name(e.target)} trusted=${e.isTrusted} xy=${p.clientX},${p.clientY}`);
        },
        true,
      );
    }
    // Only Escape is recorded. Other keys can be typed text or a password.
    window.addEventListener(
      'keydown',
      (e) => {
        if (e.key !== 'Escape') return;
        add(`Escape ${name(e.target)} active=${name(document.activeElement)}`);
        setTimeout(() => add(`Escape prevented=${e.defaultPrevented}`), 0);
      },
      true,
    );
    for (const type of ['animationstart', 'animationend', 'animationcancel']) {
      document.addEventListener(
        type,
        (e) => add(`${type} ${(e as AnimationEvent).animationName} ${name(e.target)}`),
        true,
      );
    }
    window.addEventListener('error', (e) => add(`ERROR ${e.message}`));
    window.addEventListener('unhandledrejection', (e) => add(`REJECTION ${String(e.reason)}`));
    const consoleError = console.error.bind(console);
    console.error = (...args: unknown[]) => {
      add(`console.error ${args.map(String).join(' ').slice(0, 300)}`);
      consoleError(...args);
    };
    new MutationObserver((records) => {
      for (const r of records) {
        if (r.type === 'attributes') {
          const el = r.target as Element;
          const isLayer = el === document.body || el.matches('[role="dialog"],[role="menu"]');
          const isTab = el.getAttribute('role') === 'tab';
          if ((isLayer && r.attributeName !== 'aria-selected') || isTab) {
            add(`attr ${name(el)} ${r.attributeName}=${el.getAttribute(r.attributeName ?? '')}`);
          }
          continue;
        }
        for (const [verb, nodes] of [
          ['added', r.addedNodes],
          ['removed', r.removedNodes],
        ] as const) {
          nodes.forEach((n) => {
            if (!(n instanceof Element)) return;
            const selector = '[role="dialog"],[role="menu"]';
            const layer = n.matches(selector) ? n : n.querySelector(selector);
            if (layer) add(`${verb} ${name(layer)}`);
          });
        }
      }
    }).observe(document, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ['style', 'data-expanded', 'data-closed', 'aria-selected'],
    });
  });
}

export async function reportDiagnostics(title: string): Promise<void> {
  const report = await browser.execute(() => {
    const describe = (n: Element | null) =>
      n
        ? `${n.tagName.toLowerCase()}#${n.getAttribute('data-testid') ?? n.id} role=${n.getAttribute('role')} class=${(n.getAttribute('class') ?? '').slice(0, 80)}`
        : null;
    const layers = [...document.querySelectorAll('[role="dialog"],[role="menu"]')].map((n) => {
      const style = getComputedStyle(n);
      return `${describe(n)} expanded=${n.hasAttribute('data-expanded')} closed=${n.hasAttribute('data-closed')} display=${style.display} opacity=${style.opacity} pe=${style.pointerEvents} animation=${style.animationName}/${style.animationDuration}`;
    });
    const hits = [
      'header-more-menu-trigger',
      'header-date-title',
      'header-prev-day-button',
      'pref-tab-backups',
    ].map((id) => {
      const el = document.querySelector(`[data-testid="${id}"]`) ?? document.getElementById(id);
      if (!el) return `${id}: missing`;
      const r = el.getBoundingClientRect();
      const hit = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
      return `${id}: rect=${Math.round(r.x)},${Math.round(r.y)},${Math.round(r.width)},${Math.round(r.height)} pe=${getComputedStyle(el).pointerEvents} hit=${describe(hit)}`;
    });
    return {
      viewport: `${innerWidth}x${innerHeight}`,
      focus: document.hasFocus(),
      visibility: document.visibilityState,
      userAgent: navigator.userAgent,
      body: document.body.getAttribute('style'),
      active: describe(document.activeElement),
      selectedTab: document.querySelector('[id^="pref-tab-"][aria-selected="true"]')?.id ?? null,
      layers,
      hits,
      animations: document
        .getAnimations()
        .map((a) => `${a.playState} t=${String(a.currentTime)}`),
      events: (window as unknown as { __e2eDiag?: string[] }).__e2eDiag ?? ['not installed'],
    };
  });
  console.log(`[e2e-diag] ${title}\n${JSON.stringify(report, null, 2)}`);
  mkdirSync(OUTPUT_DIR, { recursive: true });
  const file = `${process.env['E2E_MODE'] ?? 'clean'}-${title.replace(/[^a-z0-9]+/gi, '-').slice(0, 80)}.png`;
  await browser.saveScreenshot(join(OUTPUT_DIR, file));
}
