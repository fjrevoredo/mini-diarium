/* @refresh reload */
import { render } from '@solidjs/web';
// Import critical CSS first for instant auth screen styling
import './styles/critical-auth.css';
import './index.css';
import './styles/editor.css';
// UnoCSS loads after critical CSS
import 'virtual:uno.css';
import App from './App';
import { createLogger } from './lib/logger';
import { installExitHandler } from './state/exit';
import { I18nProvider } from './i18n';

const root = document.getElementById('root') as HTMLElement;

// One listener for the lifetime of the WebView, independent of editor mounts.
async function registerExitHandler() {
  try {
    const dispose = await installExitHandler();
    import.meta.hot?.dispose(dispose);
  } catch {
    createLogger('App').error('Could not register the native exit handler');
  }
}
void registerExitHandler();

// Render the app
render(
  () => (
    <I18nProvider>
      <App />
    </I18nProvider>
  ),
  root,
);

// Remove loading screen and show app once rendered
requestAnimationFrame(() => {
  const loadingScreen = document.getElementById('app-loading');
  if (loadingScreen) {
    loadingScreen.style.opacity = '0';
    loadingScreen.style.transition = 'opacity 0.3s ease-out';
    setTimeout(() => {
      loadingScreen.remove();
      root.classList.add('loaded');
    }, 300);
  } else {
    root.classList.add('loaded');
  }
});
