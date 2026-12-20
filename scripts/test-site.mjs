import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import test from 'node:test';
import {names, preferredLanguage} from '../docs/language.mjs';

const read = path => readFile(new URL(path, import.meta.url), 'utf8');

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
  const keys = [...html.matchAll(/data-key="([^"]+)"/g)].map(m => m[1]);
  keys.push('alt','description');
  assert.equal(names.size, 13);
  for (const tag of names.keys()) {
    const words = JSON.parse(await read('../docs/i18n/'+tag+'.json'));
    assert.deepEqual(Object.keys(words).sort(), [...keys].sort(), tag);
    assert.ok(Object.values(words).every(s => typeof s === 'string' && s.trim()), tag);
    assert.ok(words.jpegSearch.includes('JPEG') && words.jpegSearch.includes('PixMinima'), tag);
    assert.doesNotMatch(words.jpegSearch + words.adaptivePng, /[%％]/, tag);
    assert.ok(words.adaptivePng.includes('PNG') && words.adaptivePng.includes('Mac'), tag);
    assert.ok(words.lastPng.includes('LastPNG') && words.lastPng.includes('Rust'), tag);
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
  for (const key of ['jpegSearch', 'adaptivePng', 'lastPng']) {
    assert.ok(changes.includes('data-key="' + key + '"'), key);
  }
  assert.equal(href('class="source-version"'), repo + '/tree/main');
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
