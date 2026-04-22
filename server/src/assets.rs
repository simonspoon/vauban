//! Static assets served by the viewer.
//!
//! Dark-mode single-page viewer per SPEC design:
//!   - sidebar lists diagram ids (+ optional title)
//!   - main pane renders the selected diagram via mermaid.js (CDN)
//!   - states: empty, loading, live, render-failed, disconnected
//!
//! Source arrives via SSE from `/events` (contract `DiagramEvent`).
//! Sidebar is seeded from `GET /api/diagrams` (contract
//! `ListDiagrams`). Existing diagrams with no recent event render when
//! their next event arrives — contract provides no GetDiagram, per
//! SPEC commands list.

pub const INDEX_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>vauban — live</title>
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <style>
    :root { color-scheme: dark; }
    body {
      background: #0f0f10; color: #e4e4e7; margin: 0;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      display: flex; height: 100vh; overflow: hidden;
    }
    #sidebar {
      width: 240px; border-right: 1px solid #27272a;
      padding: 12px 8px; overflow-y: auto; box-sizing: border-box;
    }
    #sidebar h1 {
      font-size: 14px; margin: 0 0 12px 4px; font-weight: 600;
      color: #a1a1aa;
    }
    #list .item {
      padding: 6px 8px; cursor: pointer; border-radius: 4px;
      font-size: 13px; color: #d4d4d8;
    }
    #list .item:hover { background: #18181b; }
    #list .item.selected { background: #27272a; color: #fafafa; }
    #list .meta { color: #71717a; font-size: 11px; }
    #main { flex: 1; padding: 24px; overflow: auto; position: relative; }
    #title { font-size: 18px; font-weight: 600; margin-bottom: 4px; }
    #meta { color: #71717a; font-size: 12px; margin-bottom: 16px; }
    #render { }
    #render svg { max-width: 100%; height: auto; }
    #status {
      position: fixed; bottom: 10px; right: 14px;
      font-size: 11px; color: #71717a;
      background: #18181b; padding: 4px 8px; border-radius: 4px;
      border: 1px solid #27272a;
    }
    #status.live { color: #86efac; }
    #status.disconnected { color: #fca5a5; }
    .state-msg { color: #a1a1aa; font-style: italic; }
  </style>
</head>
<body>
  <aside id="sidebar">
    <h1>vauban — live</h1>
    <div id="list"></div>
  </aside>
  <main id="main">
    <div id="title"></div>
    <div id="meta"></div>
    <div id="render"><div class="state-msg">select a diagram.</div></div>
  </main>
  <div id="status">connecting…</div>
  <script src="https://cdn.jsdelivr.net/npm/mermaid@10.9.1/dist/mermaid.min.js"></script>
  <script>
    mermaid.initialize({ startOnLoad: false, theme: 'dark' });

    const state = { diagrams: new Map(), selected: null };

    const listEl = document.getElementById('list');
    const renderEl = document.getElementById('render');
    const titleEl = document.getElementById('title');
    const metaEl = document.getElementById('meta');
    const statusEl = document.getElementById('status');

    function setStatus(text, cls) {
      statusEl.textContent = text;
      statusEl.className = cls || '';
    }

    function renderSidebar() {
      listEl.innerHTML = '';
      const ids = Array.from(state.diagrams.keys()).sort();
      if (ids.length === 0) {
        const empty = document.createElement('div');
        empty.className = 'meta';
        empty.textContent = '(no diagrams yet)';
        listEl.appendChild(empty);
        return;
      }
      for (const id of ids) {
        const d = state.diagrams.get(id);
        const el = document.createElement('div');
        el.className = 'item' + (id === state.selected ? ' selected' : '');
        const idLine = document.createElement('div');
        idLine.textContent = id;
        el.appendChild(idLine);
        if (d.title) {
          const t = document.createElement('div');
          t.className = 'meta';
          t.textContent = d.title;
          el.appendChild(t);
        }
        el.addEventListener('click', () => select(id));
        listEl.appendChild(el);
      }
    }

    async function renderSelected() {
      const id = state.selected;
      if (!id) {
        titleEl.textContent = '';
        metaEl.textContent = '';
        renderEl.innerHTML = '<div class="state-msg">select a diagram.</div>';
        return;
      }
      const d = state.diagrams.get(id);
      titleEl.textContent = d.title ? d.title + ' · ' + id : id;
      if (!d.source) {
        metaEl.textContent = 'loading…';
        renderEl.innerHTML = '<div class="state-msg">waiting for source (update the diagram to render)</div>';
        return;
      }
      metaEl.textContent = 'v' + d.version;
      try {
        const res = await mermaid.render('g' + Math.random().toString(36).slice(2), d.source);
        renderEl.innerHTML = res.svg;
      } catch (e) {
        renderEl.innerHTML = '<div class="state-msg">render failed: ' + (e && e.message || e) + '</div>';
      }
    }

    function select(id) {
      state.selected = id;
      renderSidebar();
      renderSelected();
    }

    async function loadList() {
      try {
        const res = await fetch('/api/diagrams');
        if (!res.ok) throw new Error('list http ' + res.status);
        const rows = await res.json();
        for (const r of rows) {
          const cur = state.diagrams.get(r.id) || {};
          state.diagrams.set(r.id, {
            ...cur, title: r.title || null, version: r.version,
          });
        }
        renderSidebar();
      } catch (e) {
        setStatus('list failed', 'disconnected');
      }
    }

    function connect() {
      setStatus('live', 'live');
      const es = new EventSource('/events');
      es.addEventListener('message', (e) => {
        let ev;
        try { ev = JSON.parse(e.data); } catch { return; }
        const id = ev.id;
        const cur = state.diagrams.get(id) || {};
        state.diagrams.set(id, {
          ...cur,
          title: ev.title || null,
          version: ev.version,
          source: ev.source,
        });
        renderSidebar();
        if (id === state.selected) renderSelected();
      });
      es.addEventListener('error', () => {
        setStatus('disconnected — retrying…', 'disconnected');
        es.close();
        setTimeout(connect, 1000);
      });
    }

    loadList().then(connect);
  </script>
</body>
</html>
"#;
