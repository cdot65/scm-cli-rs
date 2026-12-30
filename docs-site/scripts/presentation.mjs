// Makes the pages under /guide/ of the docs site from docs/guide/presentation.html: the whole presentation, and one file for
// each of its three parts. Every file stands alone: it has its own first slide, the fonts and the script, and needs no network.
// `pnpm build` and `pnpm start` run this first. Whatever does not fit together stops the build.
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises';

const SOURCE = new URL('../../docs/guide/presentation.html', import.meta.url);
const OUT = new URL('../static/guide/', import.meta.url);
const WHOLE = 'https://cdot65.github.io/scm-cli-rs/guide/';
/** The slide that opens each part, and the one for whoever has a problem. A part alone has them under the names of the whole. */
const PARTS = {
  setup: { 'part-setup': 'what-for', 'setup-problems': 'pattern' },
  commands: { 'part-commands': 'what-for' },
  code: { 'part-code': 'what-for', 'code-problems': 'pattern' },
};

/** The one match of a pattern. Two or none mean that the presentation changed and this script did not. */
function only(text, pattern, what) {
  const found = [...text.matchAll(pattern)];
  if (found.length !== 1) throw new Error(`docs/guide/presentation.html: expected one ${what}, found ${found.length}`);
  return found[0];
}

const idsOf = (html) => new Set([...html.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]));

/** Fails if a link leads to a slide or an entry that is not there. */
function checkLinks(name, html) {
  const ids = idsOf(html);
  for (const [, id] of html.matchAll(/\shref="#([^"]*)"/g)) {
    if (!ids.has(id)) throw new Error(`${name}: a link leads to #${id}, which is not there`);
  }
}

const source = await readFile(SOURCE, 'utf8');
const [covers] = [source.matchAll(/<template data-cover="(\w+)" data-file="([\w-]+\.html)" data-title="([^"]+)">\n(.*?)<\/template>\n/gs)];
const parts = [...covers].map(([, section, file, title, cover]) => ({ section, file, title, cover }));
if (parts.map((p) => p.section).join() !== Object.keys(PARTS).join()) throw new Error('docs/guide/presentation.html: the first slides of the parts do not fit PARTS');

const whole = source.replace(/<template data-cover=.*?<\/template>\n/gs, '');
const main = only(whole, /<main>\n(.*?)<\/main>/gs, '<main>');
const slides = [...main[1].matchAll(/<section class="slide[^>]*>.*?\n<\/section>\n/gs)].map(([html]) => ({
  html,
  section: /^<section[^>]*\sdata-section="(\w+)"/.exec(html)?.[1],
}));
const starts = main[1].match(/<section class="slide/g).length;
if (slides.length !== starts) throw new Error(`docs/guide/presentation.html: ${starts} slides begin, but ${slides.length} end with </section> at the start of a line`);
slides.forEach(({ section }, i) => {
  if (i < 2 ? section : !(section in PARTS)) throw new Error(`docs/guide/presentation.html: slide ${i + 1} has the wrong data-section`);
});
const beforeSlides = main[1].slice(0, main[1].indexOf('<!-- ===')); // the arrow heads
const keys = only(whole, /<!-- keys -->\n(.*?) *<!-- \/keys -->/gs, 'block "keys"')[1];
const state = only(whole, /<!-- state -->\n(.*?) *<!-- \/state -->/gs, 'block "state"')[1];
checkLinks('presentation.html', whole);

const pages = { 'index.html': whole };
for (const { section, file, title, cover } of parts) {
  const names = PARTS[section];
  let body = slides.filter((s) => s.section === section).map((s) => s.html).join('\n');
  body = body.replace(only(body, /<!-- whole -->.*?<!-- \/whole -->\n/gs, `block "whole" in ${section}`)[0], () => keys);
  body = body.replace(only(body, / *<!-- state here -->\n/g, `place for "state" in ${section}`)[0], () => state);
  for (const [from, to] of Object.entries(names)) {
    body = body.replace(only(body, new RegExp(`\\sid="${from}"`, 'g'), `slide ${from}`)[0], ` id="${to}"`);
  }
  // What is not in this part is in the published whole. There, `pattern` is another slide than in the part, unless it is the same.
  const ids = idsOf(body);
  const taken = new Set(Object.values(names).filter((name) => !slides.some((s) => s.section === section && idsOf(s.html).has(name))));
  body = body.replace(/\shref="#([^"]*)"/g, (link, id) => {
    if (names[id]) return ` href="#${names[id]}"`;
    return ids.has(id) && !taken.has(id) ? link : ` href="${WHOLE}#${id}"`;
  });
  body = `${beforeSlides}${cover}\n${body}`;
  const html = whole
    .replace(main[0], () => `<main>\n${body}</main>`)
    .replace(only(whole, /<title>[^<]*<\/title>/g, '<title>')[0], `<title>${title}</title>`);
  checkLinks(file, html);
  pages[file] = html;
}

await rm(OUT, { recursive: true, force: true });
await mkdir(OUT, { recursive: true });
for (const [file, html] of Object.entries(pages)) {
  await writeFile(new URL(file, OUT), html);
  console.log(`static/guide/${file}: ${html.match(/^<section class="slide/gm).length} slides`);
}
