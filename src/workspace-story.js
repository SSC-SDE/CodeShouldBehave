'use strict';

// Inert data only. The broker and the public projector supply the Rust story;
// this view owns navigation, never findings or authorization decisions.
function workspaceStory({root, back, status, inspect, node}) {
  let current = null;
  const make = (tag, cls, ...children) => {
    const el = node(tag, cls);
    el.append(...children);
    return el;
  };
  const button = (label, action, cls = 'link') => {
    const el = node('button', cls, label);
    el.type = 'button';
    el.addEventListener('click', action);
    return el;
  };
  const hide = () => {
    root.querySelector('dialog[open]')?.close();
    document.body.classList.remove('review-focus');
    root.hidden = true;
  };
  function bind(details) {
    if (current === details) return;
    hide();
    root.replaceChildren();
    current = details;
    back.hidden = !details?.story;
    status.hidden = !details || !!details.story;
    status.textContent = status.hidden ? '' : details.synthetic_preview ?
      'Synthetic workspace preview. No repository was analyzed.' :
      'This review has no architectural story. Inspect the available detail; missing evidence does not establish unchanged behavior.';
  }
  function evidenceDrawer(story) {
    const drawer = node('dialog');
    drawer.setAttribute('aria-label', 'Evidence and scope');
    const query = node('input');
    query.type = 'search'; query.placeholder = 'Search path, classification, claim or ID';
    query.setAttribute('aria-label', query.placeholder);
    const results = node('div');
    const count = node('output');
    const prev = button('Previous', () => { page--; list(); });
    const next = button('Next', () => { page++; list(); });
    let page = 0, scope = null;
    const all = button('All evidence', () => reset(null));
    const metadata = make('dl', 'metadata');
    for (const [term, value] of [['Comparison',story.mode],['Selected',story.selected_baseline],['Before',story.baseline],['After',story.proposal],['Analysis',story.analysis_review_id],['Canonical SHA-256',story.canonical_sha256]]) {
      if (value) metadata.append(node('dt','',term),node('dd','',value));
    }
    const coverage = make('details','scope',node('summary','','Scope and provenance'),
      node('p','',story.limit || 'Pinned observations only. No architectural story was retained.'),metadata);
    for (const gap of current.public_coverage?.gaps || []) coverage.append(node('p','',gap));
    for (const limit of story.design_limits || []) coverage.append(node('p','',limit));
    drawer.append(make('header','drawerHead',make('div','pair',node('h2','','Evidence'),button('Close',()=>drawer.close(),'outline')),
      make('div','finder',query,all),make('div','paging',count,make('div','row',prev,next))),make('div','drawerBody',coverage,results));
    function list() {
      const q = query.value.trim().toLowerCase();
      const rows = story.evidence.filter(f => (!scope || scope.has(f.id)) && (!q ||
        [f.id,f.claim.replaceAll('_',' '),f.claim,f.classification].some(s => s.toLowerCase().includes(q)) ||
        f.evidence.some(p => p.path.toLowerCase().includes(q) || p.blob.includes(q))));
      const from = page * 20;
      count.textContent = rows.length ? `${from+1}–${Math.min(from+20,rows.length)} of ${rows.length}` : 'No matching evidence';
      prev.disabled = !page; next.disabled = from + 20 >= rows.length;
      results.replaceChildren();
      for (const fact of rows.slice(from,from+20)) {
        const row = make('details','',make('summary','',fact.claim.replaceAll('_',' '),node('small','',fact.classification)),node('code','',fact.id));
        row.open = !!scope;
        if (!fact.evidence.length) row.append(node('p','','No valid source pin is available.'));
        for (const pin of fact.evidence) {
          const [line,col,end,last] = pin.range;
          const range = col ? `${line}:${col}–${end}:${last} (byte columns, end exclusive)` : `lines ${line}–${end}`;
          const loc = `${pin.side === 'before' ? 'Before' : 'After'} · ${pin.path} · ${range}`;
          const detail = make('div','pin',node('h4','',loc),node('code','',`Blob ${pin.blob}`));
          const available = !story.retained_sources || story.retained_sources.some(source =>
            source.path === pin.path && source.side === pin.side && source.blob === pin.blob && source.lines >= line);
          if (available && current.capabilities.includes('source')) detail.append(button('Inspect source', () => {hide(); inspect(pin);}));
          else detail.append(node('p','fine','Source not retained for this view.'));
          row.append(detail);
        }
        results.append(row);
      }
      drawer.scrollTop = 0;
    }
    function reset(refs) {
      scope = refs?.length ? new Set(refs) : null;
      all.hidden = !scope; query.value = ''; coverage.open = false; page = 0; list();
      if (!drawer.open) drawer.showModal();
      query.focus();
    }
    query.addEventListener('input', () => {page = 0; list();});
    return {drawer, reset};
  }
  function inspectEvidence() {
    if (!current?.canonical_evidence) return;
    const {drawer, reset} = evidenceDrawer(current.canonical_evidence);
    drawer.addEventListener('close', () => {
      if (drawer.parentNode !== root) return;
      drawer.remove();
      root.hidden = true;
    }, {once:true});
    root.replaceChildren(drawer);
    root.hidden = false;
    reset(null);
  }
  function draw(story) {
    const {drawer, reset} = evidenceDrawer(story);
    const evidence = (refs, label='Inspect evidence') => button(refs?.length ? label : 'Evidence and scope', () => reset(refs));
    const tools = make('div','barTools',button('Detailed review', () => {hide(); back.focus();},''));
    const download = document.getElementById('public-export-report');
    if (download && current.capabilities.includes('export')) tools.append(button('Export Markdown',()=>download.click(),''));
    tools.append(button('Evidence',()=>reset(null),'outline'));
    const identity = make('div','identity',node('strong','','CodeShouldBehave'),node('span','','Architectural Storyboard'));
    const bar = make('header','bar',make('div','mast',identity,tools));
    const nav = node('nav'); nav.setAttribute('aria-label','Story sections');
    const toc = make('aside','toc',node('div','label','In this story'),nav,node('p','fine',story.limit),evidence(null));
    const sheet = node('article','sheet');
    function section(number, label) {
      const el = node('section',number === 1 ? '' : 'essay');
      el.tabIndex = -1; el.id = `story-${number}`;
      const link = make('a','',node('i','',`0${number}`),label);
      link.href = `#${el.id}`;
      if (number === 1) link.setAttribute('aria-current','location');
      link.addEventListener('click', event => {
        event.preventDefault(); nav.querySelector('[aria-current]')?.removeAttribute('aria-current');
        link.setAttribute('aria-current','location'); el.focus(); el.scrollIntoView();
      });
      nav.append(link);
      if (number > 1) el.append(make('h2','',node('span','',`0${number}`),label));
      sheet.append(el);
      return el;
    }
    const change = section(1,'The change');
    change.append(node('h1','',story.title),node('p','lede',story.lead),node('p','fine mobile-limit',story.limit));
    const plate = make('figure','plate',make('div','duo plateHead',node('h3','','Before'),node('h3','','After')));
    for (const [index,pair] of story.pairs.entries()) {
      const preview = make('div','peek',node('p','fine',pair.note)); preview.hidden = true;
      const sources = node('div','duo');
      const row = button('',()=>{preview.hidden = !preview.hidden; row.setAttribute('aria-expanded', String(!preview.hidden));},`slice ${index===0?'first ':''}${index===story.pairs.length-1?'middle':''}`);
      row.setAttribute('aria-expanded','false');
      for (const [i,side] of pair.sides.entries()) {
        const sign = node('span','sign'); sign.setAttribute('aria-hidden','true');
        row.append(make('span',i?'portion after':'portion',make('span','kicker',pair.label,sign),node('span','term',side.term),node('span','expression',side.detail)));
        const source = node('div',i?'pin afterSource':'pin');
        if (side.location) source.append(node('h4','',side.location));
        if (side.source) source.append(node('pre','source',side.source));
        sources.append(source);
      }
      preview.append(sources,evidence(pair.refs)); plate.append(row,preview);
    }
    if (story.pairs.length) change.append(plate);
    const [title,reason] = story.central || [story.focus[0].title,story.focus[0].reason];
    change.append(make('div','central',node('h2','',title),node('p','',reason)));
    for (const [n,label,chapter] of [[2,'Build time',story.build],[3,'Runtime',story.runtime]]) {
      section(n,label).append(make('div','',node('h3','',chapter.heading),node('p','',chapter.text),node('p','qualification',chapter.limit),make('div','actions',evidence(chapter.refs))));
    }
    const questions = node('ol','queries');
    for (const q of story.focus) questions.append(make('li','',node('h3','',q.title),node('p','',q.reason),evidence(q.refs)));
    section(4,'Review focus').append(questions);
    sheet.append(make('footer','basefoot',node('p','',story.limit),button('Back to top',show)));
    root.append(bar,make('div','wrap',make('div','folio',toc,sheet)),drawer);
  }
  function show() {
    if (!current?.story) return;
    if (!root.childElementCount) draw(current.story);
    document.body.classList.add('review-focus'); root.hidden = false;
    root.querySelector('section').focus({preventScroll:true}); window.scrollTo(0,0);
  }
  back.addEventListener('click',show);
  return {bind,show,hide,inspectEvidence};
}
