'use strict';
// Only a paired direct call with a proven early return supplies a trace.
function reviewSequence(root) {
  const {entry, target, condition, exit, blank, old, new: success} = root.dataset;
  const predicate = /^(!?)([A-Za-z_]\w*)\(\w+\)$/.exec(condition);
  const receiver = root.dataset.receiver;
  const actors = ['Caller', 'Service', predicate ? 'Policy' : 'Check',
    receiver ? receiver[0].toUpperCase() + receiver.slice(1) : 'Target'];
  const views = ['Side by side', 'Shared lanes', 'Walkthrough'];
  const scenarios = blank === 'true' ? ['Blank input', 'Nonblank input'] : ['Early return', 'Continue'];
  const revisions = ['Before', 'After'];
  const mobile = matchMedia('(max-width: 760px)');
  let mode = mobile.matches ? 1 : 0, path = 0, revision = 1, step = 0, chosen = false;
  const title = root.parentElement.querySelector('h1');
  const lead = root.parentElement.querySelector('.lede');
  const initialTitle = title.textContent;
  const initialLead = lead.textContent;

  function node(tag, cls, text) {
    const el = document.createElement(tag);
    el.className = cls;
    if (text !== undefined) el.textContent = text;
    return el;
  }
  function button(text, id, action, label) {
    const b = node('button', '', text);
    b.type = 'button';
    b.dataset.traceAction = id;
    if (label) b.setAttribute('aria-label', label);
    b.addEventListener('click', () => {
      action();
      render();
      const next = root.querySelector(`[data-trace-action="${id}"]:enabled`) || root.querySelector('.trace-steps button:enabled');
      next?.focus({preventScroll:true});
    });
    return b;
  }
  function choices(label, values, active, select) {
    const bar = node('div', 'trace-options');
    bar.setAttribute('role', 'group');
    bar.setAttribute('aria-label', label);
    values.forEach((value, index) => {
      const b = button(value, label + index, () => select(index));
      b.setAttribute('aria-pressed', String(index === active));
      bar.append(b);
    });
    return bar;
  }
  function events(after) {
    const list = [];
    function add(from, to, label, description, changed = false) {
      list.push({from, to, label, description, changed});
    }
    add(0, 1, entry, `The caller invokes ${entry}.`);
    if (after) {
      const test = predicate ? predicate[2] : condition;
      const result = String(predicate?.[1] ? !!path : !path);
      add(1, 2, test, `${entry} checks ${test}.`, true);
      add(2, 1, result, `${test} evaluates to ${result}.`, true);
      if (!path) {
        add(1, 0, exit, `${entry} returns ${exit} without calling ${target}.`, true);
        return list;
      }
    }
    add(1, 3, target, `${entry} calls ${target}.`);
    const outcome = after ? success : old;
    if (outcome) {
      add(3, 1, 'return', `Control returns to ${entry}.`);
      add(1, 0, outcome, `${entry} returns ${outcome}.`, after && old !== success);
    }
    return list;
  }
  function lanes(list) {
    const row = node('div', 'trace-lanes');
    actors.forEach((actor, i) => {
      const idle = list && !list.some(m => m.to === i || m.from === i);
      row.append(node('span', idle ? 'idle' : '', actor));
    });
    return row;
  }
  function diagram(list, walk) {
    const track = node('div', 'trace-track');
    const visible = walk ? list.slice(0, step + 1) : list;
    track.setAttribute('role', 'img');
    track.setAttribute('aria-label', visible.map(m => m.description).join(' '));
    const center = i => 12.5 + 25 * i;
    const y = i => (i + 1) * 100 / (list.length + .45);
    actors.forEach((_, i) => {
      track.append(node('div', 'trace-line'));
      const first = visible.findIndex(m => m.to === i && m.from < i);
      if (first < 0) return;
      const last = visible.findIndex(m => m.from === i && m.to < i);
      const bar = node('div', 'trace-life');
      bar.style.left = center(i) + '%';
      bar.style.top = y(first) + '%';
      bar.style.height = ((last < 0 ? y(visible.length - 1) + 5 : y(last)) - y(first)) + '%';
      track.append(bar);
    });
    visible.forEach(({from, to, label, changed}, index) => {
      const line = node('div', 'trace-message');
      if (from > to) line.classList.add('reply');
      if (changed) line.classList.add('changed-call');
      if (walk && index === step) line.classList.add('current-call');
      line.style.top = y(index) + '%';
      line.style.left = center(Math.min(from, to)) + '%';
      line.style.width = Math.abs(from - to) * 25 + '%';
      const text = node('span', '', label);
      text.title = label;
      line.append(text);
      track.append(line);
    });
    return track;
  }
  function walkThrough(stage) {
    const list = events(revision);
    const top = node('div', 'trace-toolbar');
    top.append(choices('Revision', revisions, revision, i => { revision = i; step = 0; }));
    top.append(button(step === list.length - 1 ? 'Restart' : 'Show full sequence', 'full', () => {
      step = step === list.length - 1 ? 0 : list.length - 1;
    }));
    const bottom = node('div', 'trace-toolbar');
    const controls = node('div', 'trace-steps');
    const prev = button('←', 'prev', () => step--, 'Previous step');
    const next = button('→', 'next', () => step++, 'Next step');
    prev.disabled = step === 0;
    next.disabled = step === list.length - 1;
    controls.append(prev, `Step ${step + 1} of ${list.length}`, next);
    bottom.append(node('p', '', list[step].description), controls);
    stage.append(top, lanes(list), diagram(list, true), bottom);
  }
  function render() {
    const tools = node('div', 'trace-toolbar');
    tools.append(choices('Layout', views, mode, i => { mode = i; chosen = true; }),
      choices('Scenario', scenarios, path, i => { path = i; step = 0; }));
    title.textContent = !path ? initialTitle : blank === 'true' ? `Nonblank input still reaches ${target}` : `${entry} continues to ${target}`;
    lead.textContent = !path ? initialLead : blank === 'true' ? `${entry} checks the input before calling ${target}.` : `When ${condition} is false, ${entry} calls ${target}.`;
    const stage = node('div', ['trace-split', 'trace-shared', 'trace-walk'][mode]);
    if (mode === 2) walkThrough(stage);
    else {
      if (mode === 1) stage.append(lanes());
      revisions.forEach((name, i) => {
        const panel = node('section', 'trace-panel');
        const list = events(i);
        panel.append(node('h2', '', name));
        if (mode === 0) panel.append(lanes(list));
        panel.append(diagram(list, false));
        stage.append(panel);
      });
    }
    root.replaceChildren(tools, stage);
  }
  mobile.addEventListener('change', () => {
    if (!chosen) { mode = mobile.matches ? 1 : 0; render(); }
  });
  render();
}
document.querySelectorAll('.change-slide .trace').forEach(reviewSequence);
