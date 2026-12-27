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
// (/yt, /tt, /ig, /pin, /x) opened the page. It stores nothing in the browser and sends nothing about the
// visitor. nginx.conf accepts only these names.
const CLICK_TARGETS = [
  ['windows', /\/releases\/download\/.*\.(exe|msi)$/],
  ['macos', /\/releases\/download\/.*\.dmg$/],
  ['linux', /\/releases\/download\/.*\.(AppImage|deb|rpm)$/],
  ['store', /^https:\/\/apps\.microsoft\.com\//],
  ['sourceforge', /^https:\/\/sourceforge\.net\/projects\/mini-diarium\/files\//],
  ['releases', /^https:\/\/github\.com\/fjrevoredo\/mini-diarium\/releases\/?$/],
];
const CLICK_SOURCES = ['yt', 'tt', 'ig', 'pin', 'x'];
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
