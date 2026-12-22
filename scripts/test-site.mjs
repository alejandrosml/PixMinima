import assert from 'node:assert/strict';
import {readFile, readdir} from 'node:fs/promises';
import test from 'node:test';
import {names, preferredLanguage} from '../docs/language.mjs';

const read = path => readFile(new URL(path, import.meta.url), 'utf8');

// Only numeric fields, names, ISO timestamps and hashes occur in this CSV.
// The published factor is the ratio of elapsed totals for 16 matched files.
async function measuredPerformance() {
  const csv = await read('../bench/maximum/results.csv');
  const [header, ...lines] = csv.trim().split(/\r?\n/);
  const keys = header.split(',');
  const rows = lines.map(line => {
    const values = line.split(',');
    assert.equal(values.length, keys.length);
    return Object.fromEntries(keys.map((key, i) => [key, values[i]]));
  }).filter(r => r.split === 'validate');
  assert.equal(rows.length, 32);
  const [previous, current] = ['0.1.6', '0.1.7'].map(version => {
    const cohort = rows.filter(r => r.version === version);
    assert.equal(new Set(cohort.map(r => r.id)).size, 16);
    assert.ok(cohort.every(r => r.status === 'verified' && Number(r.wall_ns) > 0));
    return {
      ns: cohort.reduce((ns, r) => ns + Number(r.wall_ns), 0),
      peak: Math.round(Math.max(...cohort.map(r => Number(r.rss_bytes))) / 2**20),
    };
  });
  for (const id of new Set(rows.map(r => r.id))) {
    const pair = rows.filter(r => r.id === id);
    assert.equal(pair.length, 2);
    assert.match(pair[0].sha256_out, /^[a-f0-9]{64}$/);
    assert.equal(pair[0].sha256_out, pair[1].sha256_out);
  }
  return {
    speedup: (previous.ns / current.ns).toFixed(2) + '×',
    peaks: [previous.peak, current.peak].map(String),
  };
}

test('browser preferences select PixMinima languages and regional variants', () => {
  const cases = [
    [['fr-CA'], 'fr'], [['de-CH'], 'de'], [['es-MX'], 'es'], [['it-IT'], 'it'],
    [['nl-BE'], 'nl'], [['pt_BR'], 'pt'], [['pt'], 'pt'], [['pt-PT'], 'pt-PT'],
    [['pt-AO'], 'pt-PT'], [['ru-RU'], 'ru'], [['ja-JP'], 'ja'], [['ko-KR'], 'ko'],
    [['zh-CN'], 'zh-Hans'], [['zh-SG'], 'zh-Hans'], [['zh-TW'], 'zh-Hant'],
    [['zh-MO'], 'zh-Hant'], [['zh-Hant-CN'], 'zh-Hant'], [['zh-Hans-HK'], 'zh-Hans'],
    [['ar-EG','nb-NO','de-DE','en'], 'de'], [['%%%','fr-CH'], 'fr'], [['pl'], 'en'],
  ];
  for (const [tags, expected] of cases) assert.equal(preferredLanguage(tags), expected);
});

test('each language covers the visible page, controls, screenshot and metadata', async () => {
  const html = await read('../docs/index.html');
  const {speedup, peaks} = await measuredPerformance();
  const keys = [...html.matchAll(/data-key="([^"]+)"/g)].map(m => m[1]);
  keys.push('alt','description');
  assert.equal(names.size, 13);
  for (const tag of names.keys()) {
    const words = JSON.parse(await read('../docs/i18n/'+tag+'.json'));
    assert.deepEqual(Object.keys(words).sort(), [...keys].sort(), tag);
    assert.ok(Object.values(words).every(s => typeof s === 'string' && s.trim()), tag);
    assert.ok(words.parallelPng.includes('PNG') && words.parallelPng.includes('PixMinima'), tag);
    assert.ok(words.parallelPng.includes('Mac'), tag);
    assert.ok(words.measurements.includes('M1 Max'), tag);
    assert.equal(words.speedup.replace(',', '.'), speedup, tag);
    const digits = words.testConditions.replace(/[.,\u202f]/g, '');
    assert.ok(peaks.every(peak => digits.includes(peak)), tag);
    assert.ok(['16', 'PNG', 'M1 Max'].every(s => words.testConditions.includes(s)), tag);
    assert.ok(words.largePng.includes('192') && words.largePng.includes(tag === 'fr' ? 'RVBA' : 'RGBA'), tag);
    assert.doesNotMatch(words.parallelPng + words.batchPng + words.largePng, /[%％]/, tag);
    assert.doesNotMatch(Object.values(words).join('\n'), /\b0\.1\.\d+\b/, tag);
    assert.doesNotMatch(words.download, /\d+\.\d+\.\d+/, tag);
  }
});

test('the French fallback and link previews agree with the catalog and screenshots', async () => {
  const html = await read('../docs/index.html');
  const fr = JSON.parse(await read('../docs/i18n/fr.json'));
  const canonical = 'https://alejandrosml.github.io/PixMinima/';
  const title = 'PixMinima · ' + fr.title;
  assert.ok(html.includes('<link rel="canonical" href="' + canonical + '">'));
  assert.ok(html.includes('<title>' + title + '</title>'));
  assert.ok(html.includes('<meta name="description" content="' + fr.description + '">'));
  assert.ok(html.includes('alt="' + fr.alt + '"'));
  for (const [, key, value] of html.matchAll(/data-key="([^"]+)"[^>]*>([^<]+)</g)) {
    assert.equal(value, fr[key], key);
  }
  const graph = Object.fromEntries([...html.matchAll(/property="og:([^"]+)" content="([^"]+)"/g)]
    .map(([, key, value]) => [key, value]));
  assert.equal(graph.url, canonical);
  assert.equal(graph.title, title);
  assert.equal(graph.description, fr.description);
  assert.equal(graph.image, canonical + 'images/pixminima-fr.png');
  assert.equal(graph['image:alt'], fr.alt);
  for (const tag of ['fr','en','es']) {
    const png = await readFile(new URL('../docs/images/pixminima-' + tag + '.png', import.meta.url));
    assert.equal(png.readUInt32BE(16), Number(graph['image:width']), tag);
    assert.equal(png.readUInt32BE(20), Number(graph['image:height']), tag);
  }
});

test('source notes match the workspace version and downloads follow the latest stable release', async () => {
  const html = await read('../docs/index.html');
  const workspace = await read('../Cargo.toml');
  const version = workspace.match(/\[workspace\.package\][\s\S]*?^version\s*=\s*"([^"]+)"/m)[1];
  const repo = 'https://github.com/alejandrosml/PixMinima';
  const release = repo + '/releases/latest';
  const dmg = release + '/download/PixMinima-macOS-arm64.dmg';
  const href = selector => [...html.matchAll(/<a\b[^>]*>/g)]
    .find(([anchor]) => anchor.includes(selector))[0].match(/href="([^"]+)"/)[1];
  assert.equal(href('data-key="navChanges"'), '#changes');
  const changes = html.match(/<section id="changes"[\s\S]*?<\/section>/)[0];
  assert.ok(changes.includes('<bdi id="source-version">' + version + '</bdi>'));
  assert.ok(html.includes('<bdi class="stable-version">' + version + '</bdi>'));
  assert.deepEqual([...new Set(html.match(/\b\d+\.\d+\.\d+\b/g))], [version]);
  const notes = (await readdir(new URL('../docs/', import.meta.url)))
    .filter(name => /^\d+\.\d+\.\d+\.md$/.test(name));
  assert.deepEqual(notes, [version + '.md']);
  const metadata = await read('../packaging/macos/Info.plist');
  const macVersion = metadata.match(/<key>CFBundleShortVersionString<\/key>\s*<string>([^<]+)<\/string>/)[1];
  assert.equal(macVersion, version);
  for (const key of ['parallelPng', 'batchPng', 'largePng', 'speedup', 'testConditions']) {
    assert.ok(changes.includes('data-key="' + key + '"'), key);
  }
  assert.equal(href('class="source-version"'), repo + '/tree/v' + version);
  assert.equal(href('class="bench-link"'), repo + '/tree/v' + version + '/bench/maximum');
  assert.ok(html.includes('site.css?v=' + version + '"') && html.includes('site.js?v=' + version + '"'));
  assert.equal(href('data-key="source"'), repo);
  assert.equal(href('data-key="release"'), release);
  assert.equal(href('data-key="download"'), dmg);
  assert.equal(href('data-key="checksum"'), dmg + '.sha256');
});

test('the public format list matches the extensions accepted by the Mac app and engine', async () => {
  const [html, rust, plist] = await Promise.all([
    read('../docs/index.html'), read('../crates/core/src/lib.rs'), read('../packaging/macos/Info.plist'),
  ]);
  const section = html.match(/<section id="formats"[\s\S]*?<\/section>/)[0];
  const visible = [...section.matchAll(/<code>\.([a-z0-9]+)<\/code>/g)].map(m => m[1]).sort();
  const engine = [...rust.match(/pub const EXTENSIONS:[\s\S]*?= &\[([\s\S]*?)\];/)[1].matchAll(/"(\w+)"/g)].map(m => m[1]).sort();
  const registration = plist.match(/<key>CFBundleTypeExtensions<\/key>\s*<array>([\s\S]*?)<\/array>/)[1];
  const mac = [...registration.matchAll(/<string>(\w+)<\/string>/g)].map(m => m[1]).sort();
  assert.deepEqual(visible, engine);
  assert.deepEqual(visible, mac);
  assert.equal(visible.length, new Set(visible).size);
  assert.ok(html.includes('href="#formats"'));
});
