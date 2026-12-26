// Shared parts of compose-vertical-search.html and compose-vertical-export.html.
export const $ = (id) => document.getElementById(id);
export const clamp = (x) => Math.max(0, Math.min(1, x));
export const ease = (x) => { x = clamp(x); return x < 0.5 ? 4 * x ** 3 : 1 - (-2 * x + 2) ** 3 / 2; };
export const smooth = (x) => { x = clamp(x); return x * x * (3 - 2 * x); };
export const out = (x) => 1 - (1 - clamp(x)) ** 4;
export const seg = (t, a, b) => clamp((t - a) / (b - a));
/** One screen fades out before the next one appears, so two texts never overlap. */
export const show = (t, from, to) => Math.min(seg(t, from, from + 0.3), 1 - seg(t, to - 0.2, to));

/** Shows the part of the app that starts at (x, y) in app pixels. */
export const camera = (id, x, y, zoom) => { $(id).style.transform = `scale(${zoom}) translate(${-x}px,${-y}px)`; };

export async function load(img, name) {
  const url = `/work/cap-vertical/${name}.jpg`;
  if (img.dataset.url === url) return;
  img.dataset.url = url;
  img.src = url;
  await img.decode();
}

/** Each caption is [start, end, [line, ...], font size]. The second line comes a little later. */
export function captions(list) {
  const all = list.map(([a, b, rows, size = 84]) => {
    const e = document.createElement('div');
    e.className = 'abs cap';
    e.style.fontSize = size + 'px';
    if (rows.length === 1) e.style.top = '334px';
    e.innerHTML = rows.map((h) => `<div>${h}</div>`).join('');
    $('caps').append(e);
    return { a, b, e };
  });
  return (t) => {
    for (const { a, b, e } of all) {
      e.style.opacity = t < a ? 0 : 1 - seg(t, b - 0.2, b);
      [...e.children].forEach((row, i) => {
        const p = smooth(seg(t, a + i * 0.35, a + i * 0.35 + 0.5));
        row.style.opacity = p;
        row.style.transform = `translateY(${(1 - p) * 24}px)`;
      });
    }
  };
}

export function endCard() {
  $('end').innerHTML = `
    <img src="/repo/docs/brand/fenmark-lockup-light.svg" style="width: 800px; left: 140px; top: 600px" />
    <div style="top: 860px; font-size: 56px; font-weight: 650; letter-spacing: -0.02em">Free, open-source desktop journal</div>
    <div style="top: 944px; font-size: 56px; font-weight: 650; letter-spacing: -0.02em">for Windows, macOS and Linux</div>
    <div style="top: 1090px; font-size: 104px; line-height: 130px; font-weight: 750; letter-spacing: -0.02em; color: #f5c94d">fenmark.app</div>`;
  return (t, start) => {
    const gone = seg(t, start - 0.2, start + 0.1);
    $('label').style.opacity = 1 - gone;
    [...$('end').children].forEach((e, i) => {
      const s = start + [0.1, 0.9, 1.2, 1.9][i];
      const p = ease(seg(t, s, s + 1));
      e.style.opacity = p;
      e.style.transform = `translateY(${(1 - p) * 30}px)`;
    });
    $('glow').style.opacity = 0.5 + 0.5 * out(seg(t, start, start + 2));
  };
}

export const setFrame = (top, height) => {
  $('frame').style.top = top + 'px';
  $('frame').style.height = height + 'px';
};
