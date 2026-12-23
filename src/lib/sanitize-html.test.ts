import { describe, it, expect } from 'vitest';
import { sanitizeEntryHtml } from './sanitize-html';

const PNG = 'data:image/png;base64,AAAA';

describe('sanitizeEntryHtml', () => {
  it.each([
    '<h1>One</h1><h2>Two</h2><h3>Three</h3><hr><p></p>',
    '<p dir="rtl">a<br>b <strong>c</strong> <em>d</em> <u>e</u> <s>f</s> <code>g</code></p>',
    '<p style="text-align: center">centered</p>',
    '<p><mark data-color="#faf594" style="background-color: rgb(250, 245, 148); color: inherit">m</mark></p>',
    '<p><span style="color: red; font-family: Georgia, serif; font-size: 18px">s</span></p>',
    '<p><span class="timestamp">10:30</span></p>',
    '<ul><li><p>a</p></li></ul><ol start="3"><li><p>b</p></li></ol>',
    '<blockquote><p>q</p></blockquote><pre><code class="language-rust">1 &lt; 2</code></pre>',
    '<p><a href="https://example.com/?a=1&amp;b=2" rel="noopener">l</a></p>',
    `<figure class="image-container" style="text-align: right"><img src="${PNG}" alt="x"></figure>`,
  ])('keeps what the editor writes: %s', (html) => {
    expect(sanitizeEntryHtml(html)).toBe(html);
  });

  it('keeps the print document of the backend', () => {
    const html =
      '<div class="md-print-doc-header"><h1>Fenmark</h1><p class="md-print-generated">x</p></div>' +
      '<div class="md-print-day"><div class="md-print-day-date">d</div><div class="md-print-entry">' +
      '<div class="md-print-entry-title">t</div><div class="md-print-entry-tags">Tags: a</div>' +
      '<div class="md-print-entry-content"><p>See <span class="md-print-attachment-ref">a.pdf</span></p></div>' +
      '<div class="md-print-entry-attachments">Attachments: a.pdf</div></div></div>';
    expect(sanitizeEntryHtml(html)).toBe(html);
  });

  it.each([
    ['a<script>alert(1)</script>b', 'ab'],
    ['<p>a</p><style>* { display: none }</style>', '<p>a</p>'],
    ['<p onclick="x()" id="i" class="fixed" data-x="1" aria-label="l">a</p>', '<p>a</p>'],
    ['<p>a</p><svg><style>*{}</style></svg>', '<p>a</p>'],
    ['<p>a</p><iframe src="https://e.example"></iframe>', '<p>a</p>'],
    ['<form action="https://e.example"><input value="v">a</form>', 'a'],
    ['<a href="javascript:alert(1)">a</a>', '<a>a</a>'],
    ['<a href="data:text/html,x">a</a>', '<a>a</a>'],
    ['<a href="ftp://e.example/x">a</a>', '<a>a</a>'],
    ['<a href="sms:123">a</a>', '<a>a</a>'],
    ['<a href="page.html">a</a>', '<a href="page.html">a</a>'],
    ['<span class="timestamp fixed">a</span>', '<span class="timestamp">a</span>'],
    ['<div style="color: red">a</div><div>b</div>', '<div>a</div><div>b</div>'],
    ['<p title="t" src="x">a</p>', '<p>a</p>'],
    [
      '<p style="position: fixed; color: red; background-image: url(https://e.example)">a</p>',
      '<p style="color: red">a</p>',
    ],
  ])('cleans %s', (html, expected) => {
    expect(sanitizeEntryHtml(html)).toBe(expected);
  });

  it.each([
    'https://e.example/a.png',
    '//e.example/a.png',
    'a.png',
    'image-id://1',
    'data:image/svg+xml;base64,AAAA',
  ])('drops the image %s', (src) => {
    const html = `<p>a<img alt="x" srcset="https://e.example 2x" src="${src}">b</p>`;
    expect(sanitizeEntryHtml(html)).toBe('<p>ab</p>');
  });

  it('drops an image without an address and keeps the images around it', () => {
    const image = `<img src="${PNG}">`;
    expect(sanitizeEntryHtml(`${image}<img>${image}`)).toBe(image + image);
  });
});
