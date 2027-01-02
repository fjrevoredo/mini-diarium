// Rebrand announcement banner dismiss
const rebrandBanner = document.getElementById('rebrand-banner');
const rebrandBannerClose = document.getElementById('rebrand-banner-close');
if (rebrandBanner && rebrandBannerClose) {
  rebrandBannerClose.addEventListener('click', () => {
    rebrandBanner.hidden = true;
    try {
      localStorage.setItem('rebrand-banner-dismissed-v2', '1');
    } catch {
      // storage unavailable (private mode, blocked): dismissal just won't persist
    }
  });
}

// Demo video: starts, and downloads, when it first comes into view. Visitors who
// prefer reduced motion or save data start it themselves.
const demoVideo = document.getElementById('demo-video');
if (
  demoVideo &&
  'IntersectionObserver' in window &&
  !window.matchMedia('(prefers-reduced-motion: reduce)').matches &&
  !navigator.connection?.saveData
) {
  const demoObserver = new IntersectionObserver(
    (entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      demoObserver.disconnect();
      // A browser can refuse to play: the poster and the controls stay available.
      demoVideo.play().catch(() => {});
    },
    { threshold: 0.25 },
  );
  demoObserver.observe(demoVideo);
}

// Click count: tells our own server which download button was used and which channel address
// (/yt, /tt, /ig, /pin, /x, /fb) opened the page. It stores nothing in the browser and sends nothing about the
// visitor. nginx.conf accepts only these names.
const CLICK_TARGETS = [
  ['windows', /\/releases\/download\/.*\.(exe|msi)$/],
  ['macos', /\/releases\/download\/.*\.dmg$/],
  ['linux', /\/releases\/download\/.*\.(AppImage|deb|rpm)$/],
  ['store', /^https:\/\/apps\.microsoft\.com\//],
  ['sourceforge', /^https:\/\/sourceforge\.net\/projects\/mini-diarium\/files\//],
  ['releases', /^https:\/\/github\.com\/fjrevoredo\/mini-diarium\/releases\/?$/],
];
const CLICK_SOURCES = ['yt', 'tt', 'ig', 'pin', 'x', 'fb'];
const fromParam = new URLSearchParams(window.location.search).get('from');
const clickSource = CLICK_SOURCES.includes(fromParam) ? fromParam : 'direct';

function countClick(target) {
  navigator.sendBeacon?.(`/count/${target}/${clickSource}`);
}

if (clickSource !== 'direct') countClick('visit');

function onDownloadClick(event) {
  // "auxclick" is also sent for the right button, which opens a menu and follows no link.
  if (event.button > 1) return;
  const href = event.target.closest?.('a[href]')?.href;
  const match = href && CLICK_TARGETS.find(([, pattern]) => pattern.test(href));
  if (match) countClick(match[0]);
}
document.addEventListener('click', onDownloadClick);
document.addEventListener('auxclick', onDownloadClick);

// Mobile nav toggle
const navToggle = document.getElementById('nav-toggle');
const navLinks = document.getElementById('nav-links');

if (navToggle && navLinks) {
  navToggle.addEventListener('click', () => {
    const isOpen = navLinks.classList.toggle('open');
    navToggle.setAttribute('aria-expanded', isOpen);
  });

  // Close menu when a link is clicked
  navLinks.querySelectorAll('a').forEach(link => {
    link.addEventListener('click', () => {
      navLinks.classList.remove('open');
      navToggle.setAttribute('aria-expanded', 'false');
    });
  });

  // Close menu when clicking outside
  document.addEventListener('click', (e) => {
    if (!navToggle.contains(e.target) && !navLinks.contains(e.target)) {
      navLinks.classList.remove('open');
      navToggle.setAttribute('aria-expanded', 'false');
    }
  });
}

// Smooth scroll polyfill for anchor links (fallback for older browsers)
document.querySelectorAll('a[href^="#"]').forEach(anchor => {
  anchor.addEventListener('click', (e) => {
    const id = anchor.getAttribute('href');
    const target = document.querySelector(id);
    if (target) {
      e.preventDefault();
      target.scrollIntoView({ behavior: 'smooth', block: 'start' });
    }
  });
});

// Docs-specific: sidebar drawer + TOC scroll spy
if (document.querySelector('.docs-layout')) {
  const sidebarToggle = document.getElementById('docs-sidebar-toggle');
  const sidebar = document.querySelector('.docs-sidebar');
  if (sidebarToggle && sidebar) {
    sidebarToggle.addEventListener('click', () => {
      sidebar.classList.toggle('open');
    });
    document.addEventListener('click', (e) => {
      if (!sidebar.contains(e.target) && !sidebarToggle.contains(e.target)) {
        sidebar.classList.remove('open');
      }
    });
  }

  const tocLinks = document.querySelectorAll('.docs-toc a');
  if (tocLinks.length) {
    const headings = document.querySelectorAll('.prose h2[id], .prose h3[id]');
    const observer = new IntersectionObserver(
      (entries) => {
        entries.forEach(entry => {
          if (entry.isIntersecting) {
            tocLinks.forEach(a => a.classList.remove('active'));
            const active = document.querySelector(`.docs-toc a[href="#${entry.target.id}"]`);
            if (active) active.classList.add('active');
          }
        });
      },
      { rootMargin: '-60px 0px -70% 0px' }
    );
    headings.forEach(h => observer.observe(h));
  }
}

// Plugin catalog: search, filters and sort order. All cards are in the page, so nothing is sent.
// The address keeps the choices, so a visitor can share them or come back to them.
const pluginFilters = document.getElementById('plugin-filters');
if (pluginFilters) {
  const grid = document.getElementById('plugin-grid');
  const share = document.getElementById('plugin-share');
  const empty = document.getElementById('plugin-empty');
  const status = document.getElementById('plugin-status');
  const clear = document.getElementById('plugin-clear');
  // The page lists the cards by name.
  const cards = [...grid.querySelectorAll('.plugin-card')];
  const { q, type, format, sort } = pluginFilters.elements;
  const fields = { q, type, format, sort };

  // "resume" also finds "Résumé".
  const normalize = text => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

  const update = () => {
    const words = normalize(q.value).split(/\s+/).filter(Boolean);
    const isFiltered = words.length > 0 || type.value !== '' || format.value !== '';
    let count = 0;
    cards.forEach(card => {
      const { search, type: cardType, formats } = card.dataset;
      const text = normalize(search);
      const matches =
        words.every(word => text.includes(word)) &&
        (!type.value || type.value === cardType) &&
        (!format.value || formats.split(' ').includes(format.value));
      card.hidden = !matches;
      if (matches) count += 1;
    });

    const sorted =
      sort.value === 'updated'
        ? [...cards].sort((a, b) => b.dataset.updated.localeCompare(a.dataset.updated))
        : cards;
    grid.prepend(...sorted);

    const total = `${cards.length} ${cards.length === 1 ? 'plugin' : 'plugins'}`;
    status.textContent = isFiltered ? `${count} of ${total}` : total;
    share.hidden = isFiltered;
    clear.hidden = !isFiltered;
    empty.hidden = count > 0 || !isFiltered;
  };

  const params = new URLSearchParams(window.location.search);
  Object.entries(fields).forEach(([name, field]) => {
    const value = params.get(name);
    if (!value) return;
    field.value = value;
    // An unknown value selects nothing: use the default.
    if (field === type ? type.value !== value : field.selectedIndex === -1) field.value = '';
  });

  const onChange = () => {
    const url = new URL(window.location.href);
    Object.entries(fields).forEach(([name, field]) => {
      const value = field.value.trim();
      if (value) url.searchParams.set(name, value);
      else url.searchParams.delete(name);
    });
    try {
      window.history.replaceState(null, '', url);
    } catch {
      // Safari limits how often the address can change: the list still updates.
    }
    update();
  };

  // "input" is also sent for the radio buttons and the select elements.
  pluginFilters.addEventListener('input', onChange);
  pluginFilters.addEventListener('submit', e => e.preventDefault());
  clear.addEventListener('click', () => {
    q.value = '';
    // Chrome does not select the radio button for `type.value = ''`.
    type[0].checked = true;
    format.value = '';
    onChange();
    q.focus();
  });

  update();
  pluginFilters.hidden = false;
}

// Donate-specific: copy-to-clipboard buttons for the crypto addresses
document.querySelectorAll('.copy-btn').forEach(btn => {
  const idleLabel = btn.textContent;

  btn.addEventListener('click', async () => {
    let copied = false;
    try {
      if (navigator.clipboard && window.isSecureContext) {
        await navigator.clipboard.writeText(btn.dataset.address);
        copied = true;
      }
    } catch {
      copied = false;
    }

    // No clipboard API (or it refused): select the address so it can be copied by hand
    if (!copied) {
      const code = btn.parentElement.querySelector('code');
      if (code) {
        const range = document.createRange();
        range.selectNodeContents(code);
        const selection = window.getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
      }
    }

    btn.textContent = copied ? 'Copied' : 'Selected';
    setTimeout(() => {
      btn.textContent = idleLabel;
    }, 2000);
  });
});

// Docs-specific: "Copy page" split button + dropdown on section pages (not the hub)
document.querySelectorAll('.docs-copy-wrap').forEach(wrap => {
  const chevron = wrap.querySelector('.docs-copy-chevron');
  const menu = wrap.querySelector('.docs-copy-menu');

  const closeMenu = () => {
    if (!menu || !chevron) return;
    menu.classList.remove('open');
    chevron.setAttribute('aria-expanded', 'false');
  };

  if (chevron && menu) {
    chevron.addEventListener('click', () => {
      const isOpen = menu.classList.toggle('open');
      chevron.setAttribute('aria-expanded', isOpen);
    });

    document.addEventListener('click', (e) => {
      if (!wrap.contains(e.target)) closeMenu();
    });
  }

  const mirrorUrl =
    document.querySelector('link[rel="alternate"][type="text/markdown"]')?.href ||
    wrap.querySelector('[data-copy-target]')?.dataset.copyTarget;

  wrap.querySelectorAll('[data-copy-target]').forEach(btn => {
    const labelEl = btn.querySelector('.docs-copy-label, .docs-copy-menu-title');
    if (!labelEl) return;
    const idleLabel = labelEl.textContent;

    btn.addEventListener('click', async () => {
      let copied = false;
      try {
        if (navigator.clipboard && window.isSecureContext) {
          const response = await fetch(mirrorUrl);
          const text = await response.text();
          if (!response.ok || !text.trimStart().startsWith('#')) {
            throw new Error('Unexpected markdown mirror response');
          }
          await navigator.clipboard.writeText(text);
          copied = true;
        }
      } catch {
        copied = false;
      }

      labelEl.textContent = copied ? 'Copied' : 'Copy failed';
      closeMenu();
      setTimeout(() => {
        labelEl.textContent = idleLabel;
      }, 2000);
    });
  });
});
