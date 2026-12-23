// Turns the working copy into the npm package of one build tier. Used by CI only: do not commit what it changes.
//   node scripts/tier-package.mjs <slim|full|max>
// slim  -> @davidkit/sumi        (+ @davidkit/sumi-<platform>)
// full  -> @davidkit/sumi-full   (+ @davidkit/sumi-full-<platform>)
// max   -> @davidkit/sumi-max    (+ @davidkit/sumi-max-<platform>)
// It renames the package, points the generated loader (index.js) at that tier's platform packages, keeps the loader's
// version strings in step with package.json, and puts a short note at the top of the README.
import fs from 'node:fs';

const tier = process.argv[2];
if (!['slim', 'full', 'max'].includes(tier)) { console.error('usage: node scripts/tier-package.mjs <slim|full|max>'); process.exit(2); }
const pkg = JSON.parse(fs.readFileSync('package.json', 'utf8'));
if (pkg.name !== '@davidkit/sumi') { console.error(`package.json is already rewritten (${pkg.name}); run this on a clean checkout`); process.exit(1); }
let js = fs.readFileSync('index.js', 'utf8');
js = js.replace(/(!== ')\d+\.\d+\.\d+(')/g, `$1${pkg.version}$2`).replace(/(expected )\d+\.\d+\.\d+( but)/g, `$1${pkg.version}$2`);

if (tier !== 'slim') {
  const name = `@davidkit/sumi-${tier}`;
  const adds = tier === 'full'
    ? 'floats, tables, multi-column layout, CSS animations, the rest of text layout, WOFF2 fonts, form controls and newer CSS syntax'
    : 'everything in the full tier plus a JavaScript engine with a small DOM for inline <script>, color emoji, system fonts and automatic hyphenation';
  pkg.name = name;
  pkg.napi.packageName = name;
  pkg.description = `Sumi, ${tier} tier: native HTML+CSS to PNG for Node (Rust + napi-rs) with ${tier === 'full' ? 'the larger CSS feature set' : 'JavaScript, emoji and system fonts'}. No browser.`;
  const before = js;
  js = js.replace(/@davidkit\/sumi-/g, `${name}-`);
  if (js === before) { console.error('index.js has no platform package names to rewrite'); process.exit(1); }
  const readme = fs.readFileSync('README.md', 'utf8');
  fs.writeFileSync('README.md', `> **This is the \`${tier}\` tier of [Sumi](https://www.npmjs.com/package/@davidkit/sumi).** Same API as \`@davidkit/sumi\`, a larger binary: it adds ${adds}. See [Build tiers](#build-tiers).\n\n` + readme);
}
fs.writeFileSync('package.json', JSON.stringify(pkg, null, 2) + '\n');
fs.writeFileSync('index.js', js);
console.log(`tier ${tier}: package ${pkg.name}@${pkg.version}`);
