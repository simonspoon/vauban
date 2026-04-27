//! Static assets served by the viewer.
//!
//! Dark-mode single-page shell for the canvas pivot. Routes:
//!   - `GET /api/canvas?path=…`   → seed `CanvasState`
//!   - `GET /api/canvas/watch?path=…` → SSE feed of `WatchEvent`
//!   - `POST /api/canvas/apply_user_edit` → user edit → `ApplyOk`
//!
//! Real tldraw embed is the gui-wire role's job (per SPEC: gui-only
//! design lives in the gui skin). This shell ships the dark theme +
//! status banner contract / skeleton so the server skin's html test
//! has something concrete to assert.
//!
//! States covered (per SPEC design.states): loading, empty, error,
//! success, degraded.

pub const INDEX_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>vauban — canvas</title>
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <style>
    :root { color-scheme: dark; }
    body {
      background: #0f0f10; color: #e4e4e7; margin: 0;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      display: flex; flex-direction: column;
      height: 100vh; overflow: hidden;
    }
    header {
      padding: 8px 14px; border-bottom: 1px solid #27272a;
      font-size: 13px; color: #a1a1aa;
      display: flex; align-items: center; justify-content: space-between;
    }
    main {
      flex: 1; padding: 24px; overflow: auto; position: relative;
    }
    #canvas {
      min-height: 100%; border: 1px dashed #27272a; border-radius: 6px;
      padding: 24px; color: #71717a;
    }
    #status {
      font-size: 11px; color: #71717a;
      background: #18181b; padding: 4px 8px; border-radius: 4px;
      border: 1px solid #27272a;
    }
    #status.live { color: #86efac; }
    #status.disconnected { color: #fca5a5; }
    #status.error { color: #fca5a5; }
    #banner {
      display: none; padding: 6px 14px; background: #422006;
      color: #fde68a; font-size: 12px;
    }
    #banner.show { display: block; }
  </style>
</head>
<body>
  <header>
    <span>vauban — canvas</span>
    <span id="status">connecting…</span>
  </header>
  <div id="banner"></div>
  <main>
    <div id="canvas">no canvas loaded — pass ?path=… to bind to a file.</div>
  </main>
  <script>
    const params = new URLSearchParams(window.location.search);
    const path = params.get('path');
    const statusEl = document.getElementById('status');
    const bannerEl = document.getElementById('banner');
    const canvasEl = document.getElementById('canvas');

    function setStatus(text, cls) {
      statusEl.textContent = text;
      statusEl.className = cls || '';
    }
    function showBanner(text) {
      bannerEl.textContent = text;
      bannerEl.className = 'show';
    }
    function hideBanner() {
      bannerEl.className = '';
    }

    async function loadInitial() {
      if (!path) {
        setStatus('idle', '');
        return;
      }
      setStatus('loading…', '');
      try {
        const url = '/api/canvas?path=' + encodeURIComponent(path);
        const res = await fetch(url);
        if (!res.ok) {
          if (res.status === 409) {
            const body = await res.json().catch(() => ({}));
            showBanner('schema mismatch: ' + (body.kind || 'incompatible'));
          }
          throw new Error('http ' + res.status);
        }
        const state = await res.json();
        canvasEl.textContent = (state.items || []).length + ' items';
        setStatus('live', 'live');
        connect();
      } catch (e) {
        setStatus('error', 'error');
      }
    }

    function connect() {
      if (!path) return;
      const url = '/api/canvas/watch?path=' + encodeURIComponent(path);
      const es = new EventSource(url);
      es.addEventListener('message', () => {
        // gui-wire role replaces this with tldraw integration.
        setStatus('live', 'live');
        hideBanner();
      });
      es.addEventListener('error', () => {
        setStatus('disconnected — retrying…', 'disconnected');
        showBanner('reconnecting…');
        es.close();
        setTimeout(connect, 1000);
      });
    }

    loadInitial();
  </script>
</body>
</html>
"#;
