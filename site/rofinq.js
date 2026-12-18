// Tabs: one sheet at a time, chosen by the part of the address after #.
const pane = document.querySelector('.pane');
const strip = document.querySelector('.tabs');
const tabs = [...strip.children];
const sheetOf = (tab) => document.querySelector(tab.hash);

strip.setAttribute('role', 'tablist');
for (const tab of tabs) {
  tab.setAttribute('role', 'tab');
  tab.setAttribute('aria-controls', tab.hash.slice(1));
  sheetOf(tab).setAttribute('role', 'tabpanel');
}

function show() {
  const chosen = tabs.find((tab) => tab.hash === location.hash) ?? tabs[0];
  for (const tab of tabs) {
    tab.setAttribute('aria-selected', tab === chosen);
    tab.tabIndex = tab === chosen ? 0 : -1;
    sheetOf(tab).hidden = tab !== chosen;
  }
  chosen.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  pane.scrollTop = 0;
}
addEventListener('hashchange', show);
show();

strip.addEventListener('keydown', (event) => {
  const at = tabs.indexOf(document.activeElement);
  const to = {
    ArrowLeft: at - 1, ArrowRight: at + 1, Home: 0, End: tabs.length - 1, ' ': at,
  }[event.key];
  if (at < 0 || to === undefined) return;
  event.preventDefault();
  const tab = tabs[(to + tabs.length) % tabs.length];
  tab.focus();
  tab.click();
});

// Display properties: the picture and the config for the chosen layout and colors.
const form = document.querySelector('.choices');
const picture = document.getElementById('look');
const config = document.getElementById('look-config');
let latest = 0;

async function look() {
  const { layout, colors } = Object.fromEntries(new FormData(form));
  config.textContent = `layout = "${layout}"\ncolors = "${colors}"`;
  // Keep the old picture until the new one is there, and skip those that come too late.
  const request = ++latest;
  const next = new Image();
  next.src = `/img/looks/${layout}-${colors}.webp`;
  await next.decode().catch(() => {});
  if (request !== latest) return;
  picture.src = next.src;
  picture.alt = `The ${layout} layout in ${colors} colors`;
}
form.addEventListener('change', look);
// Browsers may restore an earlier choice on reload.
look();

const copy = document.getElementById('copy');
if (navigator.clipboard) {
  copy.hidden = false;
  copy.addEventListener('click', async () => {
    const copied = await navigator.clipboard.writeText(config.textContent).then(() => true, () => false);
    copy.textContent = copied ? 'Copied' : 'Not copied';
    setTimeout(() => { copy.textContent = 'Copy'; }, 1500);
  });
}
