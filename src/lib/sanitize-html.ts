import DOMPurify, { type Config } from 'dompurify';

/**
 * Allowlist sanitizer for HTML that the app shows outside the editor schema (the print
 * layer) or that comes from a file (Markdown import).
 *
 * Keep the lists in step with the editor extensions and with
 * `crates/mini-diarium-core/src/import/sanitize.rs`, which applies the same rules to
 * imported entries before they are stored.
 */

/** Elements that the editor stores. */
const EDITOR_TAGS =
  'a b blockquote br code del em figure h1 h2 h3 hr i img li mark ol p pre s span strike strong u ul';

/** Containers that carry no style, and stay so that the text of neighbours is not joined. */
const CONTAINER_TAGS =
  'address article aside caption dd div dl dt figcaption footer h4 h5 h6 header main section table tbody td tfoot th thead tr';

const CONTAINERS = new Set(CONTAINER_TAGS.split(' '));

/** Allowed attributes per element; `style` is allowed on every editor element. */
const ATTRIBUTES: Readonly<Record<string, readonly string[]>> = {
  a: ['href', 'rel', 'title'],
  h1: ['dir'],
  h2: ['dir'],
  h3: ['dir'],
  img: ['alt', 'height', 'src', 'title', 'width'],
  mark: ['data-color'],
  ol: ['start', 'type'],
  p: ['dir'],
};

const STYLE_PROPERTIES = [
  'background-color',
  'color',
  'font-family',
  'font-size',
  'font-style',
  'font-weight',
  'text-align',
  'text-decoration',
  'text-decoration-line',
];

const EMBEDDED_IMAGE = /^data:image\/(?:png|jpeg|gif|webp|bmp);base64,/;

/** Links with the protocols of `safe-links.ts`, and links without a protocol. */
const SAFE_URI = /^(?:(?:https?|mailto|tel):|[^a-z]|[a-z+.-]+(?:[^a-z+.\-:]|$))/i;

const CONFIG: Config = {
  ALLOWED_TAGS: [...EDITOR_TAGS.split(' '), ...CONTAINER_TAGS.split(' ')],
  ALLOWED_ATTR: [...new Set(Object.values(ATTRIBUTES).flat()), 'class', 'style'],
  ALLOWED_URI_REGEXP: SAFE_URI,
  ALLOW_DATA_ATTR: false,
  ALLOW_ARIA_ATTR: false,
};

/** The classes that the editor and the print document of the backend (`export/html.rs`) write. */
function isKnownClass(tag: string, name: string): boolean {
  switch (tag) {
    case 'code':
      return name.startsWith('language-');
    case 'figure':
      return name === 'image-container';
    case 'span':
      return name === 'timestamp' || name === 'md-print-attachment-ref';
    default:
      return name.startsWith('md-print-');
  }
}

function allowedStyle(element: HTMLElement): string {
  return STYLE_PROPERTIES.map((name) => [name, element.style.getPropertyValue(name)] as const)
    .filter(([, value]) => value !== '')
    .map(([name, value]) => `${name}: ${value}`)
    .join('; ');
}

// A separate instance, because hooks apply to every call on the instance that holds them.
const purifier = DOMPurify(window);

purifier.addHook('uponSanitizeAttribute', (element, data) => {
  const tag = element.tagName.toLowerCase();
  if (data.attrName === 'class') {
    data.attrValue = data.attrValue
      .split(/\s+/)
      .filter((name) => isKnownClass(tag, name))
      .join(' ');
    data.keepAttr = data.attrValue !== '';
  } else if (data.attrName === 'style') {
    data.attrValue = CONTAINERS.has(tag) ? '' : allowedStyle(element as HTMLElement);
    data.keepAttr = data.attrValue !== '';
  } else if (!ATTRIBUTES[tag]?.includes(data.attrName)) {
    data.keepAttr = false;
  } else if (tag === 'img' && data.attrName === 'src') {
    data.keepAttr = EMBEDDED_IMAGE.test(data.attrValue);
  }
});

purifier.addHook('afterSanitizeAttributes', (element) => {
  if (element.tagName === 'IMG' && !element.hasAttribute('src')) element.remove();
});

/**
 * Removes everything the editor cannot store: scripts, style elements, event handlers,
 * unknown elements and attributes, and images that are not embedded in the text. The
 * result makes no network request when it enters the page.
 */
export function sanitizeEntryHtml(html: string): string {
  return purifier.sanitize(html, CONFIG);
}
