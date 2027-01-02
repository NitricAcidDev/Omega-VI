// Releases and commits come from GitHub's public API. Everything from it is shown as text only.
'use strict';
const REPO = 'https://github.com/NitricAcidDev/Omega-VI';
const API = 'https://api.github.com/repos/NitricAcidDev/Omega-VI';
const FRESH = 10 * 60 * 1000; // the API allows 60 anonymous requests an hour
const $ = (id) => document.getElementById(id);

function el(tag, props, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children.filter(Boolean));
  return node;
}
const link = (url, props, ...children) =>
  el('a', { ...props, href: String(url).startsWith('https://github.com/') ? url : REPO }, ...children);

async function get(url) {
  const key = 'omega:' + url;
  let old = null;
  try { old = JSON.parse(localStorage.getItem(key)); } catch { /* no storage */ }
  if (old && Date.now() - old.at < FRESH) return old;
  try {
    const res = await fetch(url, { headers: { Accept: 'application/vnd.github+json' } });
    if (!res.ok) throw new Error(res.status === 403 || res.status === 429
      ? 'GitHub’s hourly limit for this network is used up.' : `GitHub answered ${res.status}.`);
    const next = /<([^>]+)>;\s*rel="next"/.exec(res.headers.get('link') || '');
    const entry = { at: Date.now(), data: await res.json(), next: next && next[1] };
    try { localStorage.setItem(key, JSON.stringify(entry)); } catch { /* full or blocked */ }
    return entry;
  } catch (error) {
    if (old) return old;
    throw error;
  }
}

const day = (iso) => new Date(iso).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
const relative = new Intl.RelativeTimeFormat('en', { numeric: 'auto' });
function ago(iso) {
  const seconds = (new Date(iso) - Date.now()) / 1000;
  for (const [unit, size] of [['year', 31536000], ['month', 2592000], ['day', 86400], ['hour', 3600], ['minute', 60]]) {
    if (Math.abs(seconds) >= size) return relative.format(Math.round(seconds / size), unit);
  }
  return 'just now';
}

// Releases.
function showRelease(box, title, release) {
  box.replaceChildren(el('h3', { textContent: title }));
  if (!release) {
    box.append(el('p', { className: 'muted', textContent: 'None published right now.' }), link(REPO + '/releases', {}, 'All releases'));
    return;
  }
  const nightly = release.tag_name.startsWith('nightly-');
  const name = nightly ? (release.name || 'Nightly').split(' · ')[0] : release.tag_name;
  const assets = [...release.assets].sort((a, b) => (b.name === 'Omega.Launcher.exe') - (a.name === 'Omega.Launcher.exe'));
  box.append(
    el('p', { className: 'version', textContent: name }),
    el('p', { className: 'small faint', textContent: `${day(release.published_at)} · ${ago(release.published_at)}` }),
    el('p', { className: 'assets' }, ...assets.map((a) => link(a.browser_download_url,
      { className: a.name === 'Omega.Launcher.exe' ? 'btn primary' : 'btn' }, `${a.name} · ${(a.size / 1048576).toFixed(1)} MB`))),
    link(release.html_url, { className: 'small' }, 'Release notes and files'));
  if (!nightly) {
    const exe = assets.find((a) => a.name === 'Omega.Launcher.exe');
    if (exe && exe.browser_download_url.startsWith('https://github.com/')) $('hero-download').href = exe.browser_download_url;
  }
}
function failed(box, title, error) {
  box.replaceChildren(el('h3', { textContent: title }), el('p', { className: 'muted', textContent: error.message }),
    link(REPO + '/releases', {}, 'See the releases on GitHub'));
}
get(API + '/releases/latest').then((r) => showRelease($('stable'), 'Latest Stable', r.data))
  .catch((e) => failed($('stable'), 'Latest Stable', e));
get(API + '/releases?per_page=10').then((r) => showRelease($('nightly'), 'Latest Nightly',
  r.data.find((x) => x.prerelease && !x.draft && x.tag_name.startsWith('nightly-'))))
  .catch((e) => failed($('nightly'), 'Latest Nightly', e));

// Commits. Subjects are "type(scope): summary"; see design.md.
const commits = [];
let nextPage = API + '/commits?sha=Main&per_page=50';
let filter = 'all';

const OWNER = { match: /^(nitric\s*acid|nitricaciddev)$/i, login: 'NitricAcidDev', id: 73795881 };
const BOTS = [
  [/^claude\b/i, 'Claude', 81847],
  [/^codex\b/i, 'Codex', 267193182],
  [/^cursor(\s*agent|agent)?$/i, 'Cursor Agent', 199161495],
];

function displayName(name) {
  const trimmed = String(name || '').trim();
  if (OWNER.match.test(trimmed)) return OWNER.login;
  return BOTS.find(([match]) => match.test(trimmed))?.[1] || trimmed;
}
function personAvatar(name, fallback) {
  if (OWNER.match.test(name) || name === OWNER.login) return `https://avatars.githubusercontent.com/u/${OWNER.id}?s=40`;
  const bot = BOTS.find((entry) => entry[1] === name || entry[0].test(name));
  if (bot) return `https://avatars.githubusercontent.com/u/${bot[2]}?s=40`;
  return fallback || '';
}
function peopleOf(author, coauthors) {
  const people = [...new Set([author, ...coauthors].map(displayName).filter(Boolean))];
  return people.includes(OWNER.login) ? [OWNER.login, ...people.filter((name) => name !== OWNER.login)] : people;
}

function parse(raw) {
  const [subject, ...rest] = raw.commit.message.split('\n');
  const body = rest.filter((line) => !/^\s*(co-authored-by|signed-off-by|claude-session):/i.test(line))
    .join('\n').replace(/\s*<[^<>\s]+@[^<>\s]+>/g, '').replace(/[\w.+-]+@[\w-]+\.[\w.]+/g, '').trim();
  // Co-author names only; addresses are never shown. Assistants go by their GitHub profile.
  const coauthors = [...new Set(Array.from(raw.commit.message.matchAll(/^co-authored-by:\s*([^<\r\n]+)/gim),
    (m) => displayName(m[1])))];
  const tagged = /^(feat|fix|perf|docs|test|build|chore)(?:\(([^)]+)\))?!?:\s*(.+)$/.exec(subject);
  const launcher = /^launcher:\s*(.+)$/i.exec(subject);
  const author = displayName(raw.author ? raw.author.login : raw.commit.author.name);
  const people = peopleOf(author, coauthors);
  const c = {
    type: tagged ? tagged[1] : '',
    scope: tagged ? tagged[2] || '' : launcher ? 'launcher' : '',
    title: tagged ? tagged[3] : launcher ? launcher[1] : subject,
    body,
    coauthors,
    people,
    sha: raw.sha,
    url: raw.html_url,
    date: raw.commit.author.date,
    author,
    avatar: raw.author ? raw.author.avatar_url : '',
  };
  c.text = `${subject}\n${body}\n${people.join('\n')}\n${c.sha}`.toLowerCase();
  return c;
}

const filters = {
  all: () => true,
  features: (c) => c.type === 'feat',
  fixes: (c) => c.type === 'fix' || c.type === 'perf',
  gpu: (c) => /^(gpu|shader|rt)(\/|$)/.test(c.scope),
  launcher: (c) => /^launcher(\/|$)/.test(c.scope),
};

function entry(c) {
  const short = c.sha.slice(0, 7);
  const copy = el('button', { type: 'button', textContent: 'Copy', ariaLabel: 'Copy hash ' + short });
  copy.onclick = () => navigator.clipboard.writeText(c.sha).then(() => {
    copy.textContent = 'Copied';
    setTimeout(() => { copy.textContent = 'Copy'; }, 1500);
  });
  const item = el('li', {},
    el('div', { className: 'row' },
      c.type && el('span', { className: 'tag ' + c.type, textContent: c.type }),
      c.scope && el('span', { className: 'tag scope', textContent: c.scope }),
      el('span', { className: 'hash' }, link(c.url, {}, short), copy)),
    el('p', { className: 'subject', textContent: c.title }));
  if (c.body) {
    const long = c.body.length > 420 || c.body.split('\n').length > 6;
    const pre = el('pre', { textContent: c.body, className: long ? 'clip' : '' });
    item.append(pre);
    if (long) {
      const more = el('button', { type: 'button', className: 'expand', textContent: 'Show all', ariaExpanded: 'false' });
      more.onclick = () => {
        const clipped = pre.classList.toggle('clip');
        more.textContent = clipped ? 'Show all' : 'Show less';
        more.ariaExpanded = String(!clipped);
      };
      item.append(more);
    }
  }
  const face = (src) => src.startsWith('https://avatars.githubusercontent.com/') &&
    el('img', { src, alt: '', width: 20, height: 20, loading: 'lazy' });
  // Owner first, then the other names. Faces follow the same order.
  item.append(el('div', { className: 'who' },
    el('span', { className: 'faces' }, ...c.people.map((name) => face(personAvatar(name, name === c.author ? c.avatar : '')))),
    el('span', { textContent: c.people.join(' and ') }),
    el('time', { dateTime: c.date, title: day(c.date), textContent: '· ' + ago(c.date) })));
  return item;
}

function render() {
  const query = $('search').value.trim().toLowerCase();
  const shown = commits.filter((c) => filters[filter](c) && (!query || c.text.includes(query)));
  $('list').replaceChildren(...shown.map(entry));
  $('count').textContent = `${shown.length} shown of ${commits.length} loaded` + (nextPage ? '. Load more to search further back.' : '.');
}

async function load() {
  const more = $('more');
  more.disabled = true;
  try {
    const page = await get(nextPage);
    // Pages move when new commits arrive, so skip any already shown.
    const seen = new Set(commits.map((c) => c.sha));
    commits.push(...page.data.map(parse).filter((c) => !seen.has(c.sha)));
    nextPage = page.next && page.next.startsWith('https://api.github.com/') ? page.next : null;
    more.hidden = !nextPage;
    render();
  } catch (error) {
    $('count').replaceChildren(error.message + ' ', link(REPO + '/commits/Main', {}, 'See the commits on GitHub'));
    more.hidden = false;
  }
  more.disabled = false;
}

$('more').onclick = load;
$('search').oninput = render;
for (const button of document.querySelectorAll('[data-filter]')) {
  button.onclick = () => {
    filter = button.dataset.filter;
    for (const other of document.querySelectorAll('[data-filter]')) other.ariaPressed = String(other === button);
    render();
  };
}
document.addEventListener('keydown', (event) => {
  if (event.key === '/' && document.activeElement !== $('search')) {
    event.preventDefault();
    $('search').focus();
  }
});
load();
