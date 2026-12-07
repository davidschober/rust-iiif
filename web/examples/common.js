// Shared helpers for the example pages (no build step, no dependencies).
(function () {
  'use strict';

  const DEFAULT_IDS = ['sample-pyramid.tif', 'sample.jp2', 'sample.jpg', 'sample-deflate.tif', 'sample.png'];
  const params = new URLSearchParams(location.search);
  const ids = (params.get('ids') || params.get('id') || DEFAULT_IDS.join(','))
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean);

  const origin = location.origin;
  const imageBase = `${origin}/iiif/3/`;
  const manifestUrl =
    ids.length === 1
      ? `${origin}/manifest/${ids[0]}`
      : `${origin}/manifest?ids=${ids.map(encodeURIComponent).join(',')}`;

  const PAGES = [
    ['index.html', 'Overview'],
    ['img.html', '<img> tags'],
    ['mirador.html', 'Mirador'],
    ['clover.html', 'Clover'],
    ['uv.html', 'Universal Viewer'],
    ['static.html', 'No IIIF server'],
  ];

  function header() {
    const here = location.pathname.split('/').pop() || 'index.html';
    const q = location.search;
    const links = PAGES.map(
      ([href, label]) => `<a href="${href}${q}"${href === here ? ' aria-current="page"' : ''}>${label.replace('<', '&lt;')}</a>`,
    ).join('');
    const el = document.createElement('header');
    el.className = 'site';
    el.innerHTML = `<span class="brand">rust-iiif · client-side rendering</span><nav>${links}</nav>`;
    document.body.prepend(el);
  }

  /** Toolbar with an identifier field so any image in the server's source dir can be tried. */
  function idPicker(container) {
    const wrap = document.createElement('div');
    wrap.className = 'toolbar';
    wrap.innerHTML =
      '<label for="ids">Identifiers (comma separated)</label>' +
      `<input id="ids" type="text" size="60" value="${ids.join(',')}">` +
      '<button type="button">Load</button>' +
      `<a class="muted" href="${manifestUrl}" target="_blank" rel="noopener">manifest</a>` +
      '<span class="muted" data-status></span>';
    wrap.querySelector('button').onclick = () => {
      const p = new URLSearchParams(location.search);
      p.set('ids', wrap.querySelector('input').value);
      p.delete('id');
      location.search = p.toString();
    };
    wrap.querySelector('input').onkeydown = (e) => e.key === 'Enter' && wrap.querySelector('button').click();
    (container || document.body).append(wrap);
    return wrap.querySelector('[data-status]');
  }

  /** Report whether the worker is active before a viewer starts. */
  async function whenReady(statusEl) {
    const r = await window.IIIFWasm.ready;
    if (statusEl) {
      statusEl.textContent = r.active ? 'Service Worker active: tiles are rendered in WebAssembly' : `Server rendering only (${r.reason})`;
    }
    return r;
  }

  async function checkManifest(statusEl) {
    try {
      const res = await fetch(manifestUrl);
      if (!res.ok) throw new Error(`${res.status} ${await res.text()}`);
      return true;
    } catch (e) {
      if (statusEl) {
        statusEl.innerHTML = `<span class="error">Manifest failed (${String(e.message || e)}). ` +
          'Generate samples with <code>scripts/make-sample-images.py</code> or pass <code>?ids=</code>.</span>';
      }
      return false;
    }
  }

  window.Examples = { ids, imageBase, manifestUrl, header, idPicker, whenReady, checkManifest };
})();
