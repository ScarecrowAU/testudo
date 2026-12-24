// Run with npm test after building testudo-cli and installing Chromium.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { resolve, join, relative } from 'node:path';
import { pathToFileURL } from 'node:url';
import { PNG } from 'pngjs';
import { chromium } from 'playwright';

const cli = process.env.TESTUDO_CLI ?? resolve('../../target/debug/testudo-cli');
const project = mkdtempSync(resolve('.smoke-'));
const data = join(project, '.history');
// The CLI starts here, but the visual worker starts in the suite. They must
// share storage even before the intermediate folder exists.
const storage = `${relative(process.cwd(), project)}/new/../.history`;
let conflict = '1', retention = 'all';
function exec(args, expected = 0, change = '') {
  const result = spawnSync(cli, args, {
    env: { ...process.env, TESTUDO_DATA_DIR: storage, STORYBOOK_DISABLE_TELEMETRY: '1',
      TESTUDO_KEEP_FRAMES: retention, VITE_CHANGE: change, VITE_REFERENCE: '1', VITE_CONFLICT: conflict },
    encoding: 'utf8', timeout: 90000,
  });
  const log = result.stdout + result.stderr;
  assert.equal(result.status, expected, log);
  return log;
}
function run(expected, change, ...args) {
  const log = exec(['run', '--quiet', project, ...args], expected, change);
  const id = log.match(/started .+ \((\d+-\d+)\)/)[1];
  console.log(id, log.split('\n').filter(line => line.startsWith('demo-')).join('\n'));
  return { id, log };
}
function configure(id) {
  const storybook = { references: { [id]: 'blue.png' }, comparison: { design: { maxDiffPercent: 0.1 } } };
  writeFileSync(join(project, '.testudo/config.json'), JSON.stringify({ rules: [{ runner: 'vitest', storybook }] }));
}
async function viewer(id, followUpId, baselineId) {
  const files = exec(['visuals', id]).trim().split('\n');
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    for (const file of files) {
      await page.goto(pathToFileURL(file).href);
      if (await page.title() === 'Visual comparison · Testudo' &&
          await page.locator('#title').innerText() === 'demo-button--primary') break;
    }
    await page.waitForFunction(() => document.querySelector('#result').textContent.includes('Fail'));
    assert.equal(await page.locator('#attempt option').count(), 2);
    assert.equal(await page.locator('#layers span').first().innerText(), 'Counted · 12801');
    assert.equal(await page.locator('canvas:visible').count(), 2);
    // Sample actual rendered pixels, including the overlay, from Chromium.
    const sample = async (pane = 0, x = 240) => {
      const box = await page.locator('canvas').nth(pane).boundingBox();
      const clip = { x: Math.floor(box.x + (x + 0.5) * box.width / 320),
        y: Math.floor(box.y + 0.5 * box.height), width: 1, height: 1 };
      return [...PNG.sync.read(await page.screenshot({ clip })).data];
    };
    assert.deepEqual(await sample(), [127, 0, 128, 255]);
    await page.uncheck('#show');
    assert.deepEqual(await sample(), [0, 0, 255, 255]);
    assert.deepEqual(await sample(1), [255, 0, 0, 255]);
    for (const mode of ['side', 'single', 'slider']) {
      await page.click(`[data-mode=${mode}]`);
      if (mode === 'single') {
        await page.click('#flip');
        assert.deepEqual(await sample(), [255, 0, 0, 255]);
      }
      if (mode === 'slider') {
        await page.locator('#divider').press('Home');
        assert.deepEqual(await sample(), [255, 0, 0, 255]);
        assert.equal(await page.locator('#divider').getAttribute('aria-valuenow'), '0');
        await page.locator('#divider').press('End');
        assert.deepEqual(await sample(), [0, 0, 255, 255]);
        await page.locator('#divider').press('ArrowLeft');
        assert.equal(await page.locator('#divider').getAttribute('aria-valuenow'), '99');
        await page.locator('#divider').press('ArrowRight');
        await page.mouse.move(1275, 350);
        await page.mouse.down();
        await page.mouse.move(640, 350);
        await page.mouse.up();
        assert.equal(await page.locator('#divider').getAttribute('aria-valuenow'), '50');
      }
      await page.check('#show');
      assert.deepEqual(await sample(0, 40), [0, 0, 255, 255]);
      if (process.env.VISUAL_SCREENSHOTS)
        await page.screenshot({ path: join(process.env.VISUAL_SCREENSHOTS, mode + '.png') });
      await page.uncheck('#show');
    }
    await page.locator('input[aria-label="Counted hex"]').fill('#ff33cc');
    await page.locator('input[aria-label="Counted opacity"]').press('End');
    assert.equal(await page.locator('output').first().innerText(), '100%');
    await page.click('#show');
    assert.deepEqual(await sample(), [255, 51, 204, 255]);
    await page.click('#native');
    await page.selectOption('#source', '1');
    await page.waitForFunction(() => document.querySelector('#result').textContent.includes('12800/'));
    await page.selectOption('#source', '2');
    await page.waitForFunction(() => document.querySelector('#result').textContent.startsWith('Exploratory'));
    assert.equal(await page.locator('input[aria-label="Counted colour"]').inputValue(), '#ff33cc');
    await page.click('#restore');
    await page.waitForFunction(() => document.querySelector('#result').textContent.includes('12801/'));

    // The passing retry kept only its baseline PNG. A later review must
    // still be able to open that render as an exploratory comparison.
    const followUp = exec(['visuals', followUpId]).trim();
    await page.goto(pathToFileURL(followUp).href);
    const option = page.locator('#source option').filter({ hasText: 'Previous run' }).filter({ hasText: baselineId });
    assert.equal(await option.count(), 1);
    assert.ok(await option.isEnabled());
    await page.selectOption('#source', await option.getAttribute('value'));
    await page.waitForFunction(() => document.querySelector('#result').textContent.startsWith('Exploratory · Pass'));
    assert.deepEqual(await sample(), [0, 0, 255, 255]);
    assert.equal(await page.locator('#verdict').innerText(), 'Recorded visual check: Pass');
    assert.deepEqual(errors, []);
  } finally { await browser.close(); }
}

try {
  for (const file of ['package.json', 'Button.stories.jsx', 'Icon.stories.jsx', 'vitest.config.mjs', '.storybook'])
    cpSync(file, join(project, file), { recursive: true });
  mkdirSync(join(project, '.testudo'));
  const png = new PNG({ width: 320, height: 80 });
  for (let i = 0; i < png.data.length; i += 4) png.data.set([0, 0, 255, 255], i);
  png.data[2] = 254;
  writeFileSync(join(project, 'blue.png'), PNG.sync.write(png));
  for (let i = 0; i < png.data.length; i += 4) png.data.set([0, 128, 0, 255], i);
  // One flat change and a small brightness ramp. Classify the intermediate
  // pixel as smoothing before applying colour tolerance to the other two.
  png.data[1] = 127;
  png.data[4 * 330 + 1] = 127;
  png.data[4 * 331 + 1] = 126;
  writeFileSync(join(project, 'green.png'), PNG.sync.write(png));
  configure('demo-button--primary');
  const a = run(0);
  assert.match(a.log, /Pass \(within tolerance\).*counted 1\/25600/);
  assert.match(a.log, /green.png: Pass \(within tolerance\).*ignored AA 1, colour 2/);
  assert.equal(a.log.match(/No baseline/g)?.length, 2);
  const b = run(0);
  assert.equal(b.log.split(`Run ${a.id}: Pass`).length, 3);
  cpSync(join(project, 'vitest.config.mjs'), join(project, 'alternate.mjs'));
  const alternate = run(0, '', '--', '--config=alternate.mjs');
  assert.equal(alternate.log.match(/No baseline/g)?.length, 2);
  const c = run(1, 'yes', '--', '--retry=1');
  assert.match(c.log, /demo-button--primary · attempt 2 .*counted 12800\/25600/);
  const before = readdirSync(join(data, 'runs'));
  const d = run(1, 'yes', '--no-record');
  assert.ok(d.log.includes(`Run ${b.id}: Fail`));
  assert.deepEqual(readdirSync(join(data, 'runs')), before);
  const recovered = run(0, 'recover', '--', '--retry=1');
  assert.match(exec(['show', recovered.id]), /attempt 1 · Error:.*attempt 2 · .*Pass/s);
  retention = 'failed';
  const retry = run(0, 'retry', '--', '--retry=1', 'Button.stories.jsx');
  assert.match(retry.log, /attempt 1 · .*Fail.*attempt 2 · .*Pass/s);
  const review = exec(['visuals', retry.id]).trim();
  const attempts = JSON.parse(readFileSync(review, 'utf8').match(/const entries = (.*);/)[1]);
  assert.deepEqual(attempts.map(entry => entry.attempt), [1]);
  assert.match(attempts[0].recorded.join(' '), /Fail/);
  assert.ok(readdirSync(join(data, 'runs', retry.id, 'frames')).some(name => name.endsWith('.tfr')));
  retention = 'all';
  const followUp = run(0, '', '--', 'Button.stories.jsx');
  assert.ok(followUp.log.includes(`Run ${retry.id}: Pass`));
  assert.match(run(1, 'assert').log, /Original play assertion/);
  assert.match(run(1, 'unstable', '--', '--testTimeout=10000').log, /Unstable story/);
  // Make the design match the changed render exactly. History must still fail.
  for (let y = 0; y < 80; y++) for (let x = 0; x < 320; x++)
    png.data.set(x < 160 ? [0, 0, 255, 255] : [255, 0, 0, 255], 4 * (320 * y + x));
  writeFileSync(join(project, 'blue.png'), PNG.sync.write(png));
  const independent = run(1, 'yes');
  assert.match(independent.log, /blue.png: Pass · .*raw 0 .*Run .*: Fail/);
  assert.match(exec(['show', independent.id]), /12800\/25600/);
  rmSync(join(project, 'blue.png'));
  assert.match(run(1).log, /blue\.png/);
  await viewer(c.id, followUp.id, retry.id);
  conflict = '';
  configure('does-not-exist');
  assert.match(run(1).log, /Unmatched Storybook visual checks/);
  run(0, '', '--', '-t', 'Unconfigured');
  configure('demo-button--primary');
  retention = 'failed';
  writeFileSync(join(project, 'blue.png'), PNG.sync.write(png));
  const excluded = run(0, '', '--', '--exclude', '**/Button.stories.jsx');
  assert.doesNotMatch(excluded.log, /demo-button--primary/);
  const repeat = run(0, '', '--', '--exclude=**/Button.stories.jsx');
  assert.ok(repeat.log.includes(`Run ${excluded.id}: Pass`));
  assert.match(exec(['visuals', excluded.id], 1), /recording expired/);
  const mixed = exec(['visuals', run(1, 'yes').id]);
  assert.match(mixed, /review-.*\.html/);
  assert.match(mixed, /recording expired/);
  console.log('Storybook smoke checks passed');
} finally {
  rmSync(project, { recursive: true, force: true });
}
