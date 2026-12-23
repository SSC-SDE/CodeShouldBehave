'use strict';
// Scope all DOM construction to the current page. Repository text is always textContent.
function reviewDetails(openEvidence) {
  const get = id => document.querySelector('#' + id);
  const make = (tag, text, className) => {
    const element = document.createElement(tag);
    if (text !== undefined) element.textContent = text;
    if (className) element.className = className;
    return element;
  };
  const data = get('review-findings');
  const drawer = get('evidence-drawer');
  const search = get('finding-search');
  const classification = get('finding-class');
  const area = get('finding-area');
  const pageSize = 20;
  let rows, matches, start = 0;
  function load() {
    if (rows) return;
    rows = JSON.parse(data.textContent);
    matches = rows;
    const areas = new Map();
    for (const row of rows) {
      if (row[7]) areas.set(row[7], (areas.get(row[7]) || 0) + 1);
    }
    for (const [path, count] of areas) {
      const option = make('option', `${path} · ${count}`);
      option.value = path;
      area.append(option);
    }
  }
  function finding([id, classification, title, scope, name, limitation, pins, , claim]) {
    const detail = make('details', undefined, 'evidence finding-evidence');
    detail.id = 'finding-' + id;
    const label = [scope, name].filter(Boolean).join('::');
    const summary = make('summary', [classification, title, label, pins[0]?.[1]].filter(Boolean).join(' · '));
    detail.append(summary, make('p', limitation, 'muted'), make('code', `${claim} · ${id}`));
    const list = make('ul');
    for (const [side, heading] of [['before', 'Baseline'], ['after', 'Proposal']]) {
      if (!pins.some(pin => pin[0] === side)) list.append(make('li', heading + ': no pinned range for this finding.'));
      for (const [which, path, [line, column, end, last], symbol, commit, blob, producer, file] of pins) {
        if (which !== side) continue;
        const range = column ? `${line}:${column}–${end}:${last}` : `${line}–${end}`;
        const item = make('li');
        item.append(make('strong', heading + ' '), make('code', `${path}:${range} · ${symbol}`),
          make('small', `Commit ${commit} · blob ${blob} · ${producer}`));
        if (file !== null) {
          const button = make('button', 'Open source diff');
          button.type = 'button';
          button.addEventListener('click', () => {
            drawer.close();
            openEvidence(String(file), side, line);
          });
          item.append(button);
        } else item.append(make('small', 'Locator only; this source range is not in the included file diffs.'));
        list.append(item);
      }
    }
    detail.append(list);
    return detail;
  }
  function display(offset, target) {
    start = offset;
    const end = Math.min(start + pageSize, matches.length);
    get('finding-range').textContent = matches.length ? `${start + 1}–${end} of ${matches.length}` : 'No matching evidence';
    get('finding-prev').disabled = !start;
    get('finding-next').disabled = end >= matches.length;
    const page = get('finding-page');
    page.replaceChildren();
    drawer.scrollTop = 0;
    for (let i = start; i < end; i++) {
      const panel = finding(matches[i]);
      page.append(panel);
      if (matches[i][0] === target) panel.open = true;
    }
  }
  if (data) {
    const scope = get('scope-drawer');
    document.querySelectorAll('[data-all]').forEach(button => button.addEventListener('click', () => {
      load();
      search.value = classification.value = area.value = '';
      matches = rows;
      display(0);
      drawer.showModal();
      search.focus();
    }));
    document.querySelectorAll('[data-scope]').forEach(button => button.addEventListener('click', () => {
      scope.showModal();
      scope.scrollTop = 0;
    }));
    document.querySelectorAll('[data-close]').forEach(button => button.addEventListener('click', () => button.closest('dialog').close()));
    get('story-export')?.addEventListener('click', () => get('export').click());
    const pairs = [...document.querySelectorAll('[data-pair]')];
    let current;
    function selectPair(button) {
      if (current) {
        current.setAttribute('aria-expanded', 'false');
        get(current.getAttribute('aria-controls')).hidden = true;
      }
      current = current === button ? null : button;
      if (current) {
        current.setAttribute('aria-expanded', 'true');
        get(current.getAttribute('aria-controls')).hidden = false;
        if (current.getBoundingClientRect().top < 0) current.scrollIntoView({block:'start'});
      }
    }
    pairs.forEach(button => button.addEventListener('click', () => selectPair(button)));
    document.querySelectorAll('[data-fold]').forEach(button => button.addEventListener('click', () => {
      const pair = pairs[Number(button.dataset.fold)];
      selectPair(pair);
      pair.focus();
    }));
    const chapters = [...document.querySelectorAll('.toc nav a')];
    if (chapters.length) {
      const sections = chapters.map(link => get(link.hash.slice(1)));
      let active = 0;
      function track() {
        const end = window.scrollY + window.innerHeight >= document.documentElement.scrollHeight - 2;
        // Two anchors can share the last scroll position. Honor the requested
        // chapter while its heading is still visible, even without a scroll event.
        const anchor = end ? chapters.findIndex(link => link.hash === location.hash) : -1;
        const index = anchor >= 0 && sections[anchor].getBoundingClientRect().top >= 0
          ? anchor
          : end ? chapters.length - 1 : Math.max(0, sections.findLastIndex(section => section.getBoundingClientRect().top <= 90));
        if (index === active) return;
        chapters[active].removeAttribute('aria-current');
        chapters[index].setAttribute('aria-current', 'location');
        active = index;
      }
      window.addEventListener('scroll', track, {passive:true});
      window.addEventListener('resize', track);
      window.addEventListener('hashchange', track);
    }
    get('finding-prev').addEventListener('click', () => display(Math.max(0, start - pageSize)));
    get('finding-next').addEventListener('click', () => display(start + pageSize));
    function filter() {
      load();
      const query = search.value.trim().toLowerCase();
      matches = rows.filter(([id, kind, title, scope, name, , pins, path, claim]) =>
        (!classification.value || classification.value === kind) && (!area.value || area.value === path) &&
        (!query || [id, kind, title, scope, name, claim].some(value => value?.toLowerCase().includes(query)) ||
        pins.some(pin => pin[1].toLowerCase().includes(query) || pin[3].toLowerCase().includes(query))));
      display(0);
    }
    search.addEventListener('input', filter);
    area.addEventListener('change', filter);
    classification.addEventListener('change', filter);
  }
  function reveal(id) {
    if (!data) return false;
    load();
    const index = rows.findIndex(row => row[0] === id);
    if (index < 0) return false;
    search.value = classification.value = area.value = '';
    matches = rows;
    display(index - index % pageSize, id);
    if (!drawer.open) drawer.showModal();
    return true;
  }

  // Keep one active file and at most 400 source rows mounted, including on
  // history navigation. A hunk's two counters advance independently.
  let active, lines, page, controls, position;
  const chunk = 400;
  function patch(file, side, line) {
    const source = get('patch-' + file);
    if (!source) return;
    if (source !== active) {
      if (active) { page.replaceChildren(); controls.replaceChildren(); }
      active = source;
      controls = get('patch-controls-' + file);
      page = get('patch-page-' + file);
      let before, after;
      const raw = source.value.split('\n');
      if (raw.at(-1) === '') raw.pop();
      lines = raw.map(text => {
        const hunk = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(text);
        if (hunk) {
          before = Number(hunk[1]); after = Number(hunk[2]);
          return { text, kind:'diff-hunk' };
        }
        if (before === undefined) return { text, kind:'diff-header' };
        if (text[0] === '+') return { text, kind:'diff-add', after:after++ };
        if (text[0] === '-') return { text, kind:'diff-remove', before:before++ };
        if (text[0] === ' ') return { text, before:before++, after:after++ };
        return { text };
      });
      position = -1;
    }
    const index = side ? lines.findIndex(row => row[side] === line) : -1;
    if (position === -1 || index >= 0) show(Math.max(0, index - index % chunk));
    function show(offset) {
      if (offset === position) return;
      position = offset;
      const end = Math.min(offset + chunk, lines.length);
      page.replaceChildren();
      for (let i = offset; i < end; i++) {
        const row = lines[i];
        const span = make('span', row.text + '\n', row.kind);
        if (row.before !== undefined) span.dataset.beforeLine = row.before;
        if (row.after !== undefined) span.dataset.afterLine = row.after;
        page.append(span);
      }
      controls.replaceChildren();
      if (lines.length > chunk) {
        const prev = make('button', 'Previous lines'), next = make('button', 'Next lines');
        prev.disabled = offset === 0; next.disabled = end === lines.length;
        prev.addEventListener('click', () => show(offset - chunk));
        next.addEventListener('click', () => show(end));
        controls.append(prev, make('span', `${offset + 1}–${end} of ${lines.length} diff lines`), next);
      }
    }
  }
  return { reveal, patch };
}
