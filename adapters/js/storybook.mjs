// Runs in the Vitest coordinator. Only viewport dimensions cross into the
// browser; design paths, baselines and image bytes stay on the Node side.
import { spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { copyFileSync, mkdirSync, readFileSync, realpathSync, statSync, unlinkSync, writeFileSync } from 'node:fs';
import { isAbsolute, join, relative, resolve } from 'node:path';

const scratch = process.env.TESTUDO_VISUAL_TEMP;
function reference(root, path) {
  const file = realpathSync(resolve(root, path));
  const rel = relative(root, file);
  if (isAbsolute(path) || rel.startsWith('../') || rel === '..' || !statSync(file).isFile())
    throw Error(`Expected a PNG inside ${root}: ${path}`);
  if (statSync(file).size > 128 * 1024 * 1024) throw Error(`Reference too large: ${path}`);
  const bytes = readFileSync(file);
  if (bytes.length < 24 || bytes.toString('ascii', 1, 4) !== 'PNG') throw Error(`Invalid PNG: ${path}`);
  const frozen = join(scratch, randomUUID());
  writeFileSync(frozen, bytes);
  return { frozen, file, width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) };
}

function compare(header, design, actual) {
  return new Promise((resolve, reject) => {
    const child = spawn(process.env.TESTUDO_VISUAL_EXE, ['--visual-worker'], { timeout: 30000 });
    let out = '', err = '';
    child.stdout.setEncoding('utf8').on('data', chunk => out += chunk);
    child.stderr.setEncoding('utf8').on('data', chunk => err += chunk);
    child.on('error', reject);
    child.stdin.on('error', reject);
    child.on('close', code => {
      if (code !== 0) return reject(Error(err || 'Comparison worker stopped'));
      try { resolve(JSON.parse(out)); } catch (e) { reject(e); }
    });
    child.stdin.write(JSON.stringify({ ...header, design_bytes: design?.length ?? 0 }) + '\n');
    if (design) child.stdin.write(design);
    child.stdin.end(actual);
  });
}

async function capture(ctx) {
  let timer;
  try {
    return await Promise.race([
      stableFrame(ctx),
      new Promise((_, reject) => {
        timer = setTimeout(() => reject(Error('Unstable story: freeze timers and animations before capture')), 4000);
      }),
    ]);
  } finally { clearTimeout(timer); }
}

async function stableFrame(ctx) {
  const frame = await ctx.frame();
  const element = await frame.frameElement();
  const { width, height, scale } = await frame.evaluate(() => ({
    width: innerWidth, height: innerHeight, scale: devicePixelRatio,
  }));
  if (scale !== 1) throw Error('Set browser deviceScaleFactor to 1 for visual comparisons');
  // Vitest zooms its tester iframe to fit the outer browser. Undo that
  // transform temporarily; a scaled screenshot loses pixels even at CSS scale.
  const transform = await element.evaluate(el => {
    const parent = el.parentElement;
    const old = parent.style.transform;
    parent.style.transform = 'none';
    return old;
  });
  const deadline = Date.now() + 4000;
  try {
    await frame.evaluate(async () => {
      let timer;
      try {
        await Promise.race([
          Promise.all([document.fonts.ready, ...Array.from(document.images, img => img.decode())]),
          new Promise((_, reject) => {
            timer = setTimeout(() => reject(Error('Fonts or images did not settle')), 3000);
          }),
        ]);
      } finally { clearTimeout(timer); }
    });
    let previous;
    while (Date.now() < deadline) {
      await frame.evaluate(ms => new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(Error('Unstable story: animation frame timed out')), ms);
        requestAnimationFrame(() => { clearTimeout(timer); resolve(); });
      }), deadline - Date.now());
      const png = await element.screenshot({
        type: 'png', scale: 'css', animations: 'disabled', caret: 'hide',
        timeout: Math.max(1, deadline - Date.now()),
      });
      if (png.readUInt32BE(16) !== width || png.readUInt32BE(20) !== height)
        throw Error(`Expected an unscaled ${width}×${height} story iframe`);
      if (previous?.equals(png)) return png;
      previous = png;
    }
    throw Error('Unstable story: freeze timers and animations before capture');
  } finally {
    await element.evaluate((el, value) => el.parentElement.style.transform = value, transform).catch(() => {});
    await element.dispose();
  }
}

export function installVisuals(vitest) {
  const { root = process.cwd(), rules = {} } = JSON.parse(readFileSync(join(scratch, 'config.json'), 'utf8'));
  const { references = {}, compareToPrevious = {}, comparison = {} } = rules;
  const pending = new Map(), results = new Map(), seen = new Set(), referencesByPath = new Map();
  const selected = new Set(), baselines = new Map();
  const ids = new Set([...Object.keys(references), ...Object.keys(compareToPrevious).filter(id => compareToPrevious[id])]);
  function failure(info, err) {
    const attempts = results.get(info.test);
    const summary = `${info.story} · attempt ${attempts.length + 1} · Error: ${err.message}`;
    attempts.push({ summary, identity: '', artifact: `error-${randomUUID()}`, passed: false });
    throw Error(summary);
  }
  for (const project of vitest.projects) {
    const { browser, setupFiles } = project.config;
    // addon-vitest registers this command for its browser setup file.
    if (!/^4\./.test(vitest.version) || !browser?.enabled || !browser.commands?.resetMousePosition || browser.name !== 'chromium') continue;
    // Vite resolves the project's vitest/browser from its own cache directory.
    const dir = project.vite.config.cacheDir;
    mkdirSync(dir, { recursive: true });
    const file = join(dir, `testudo-storybook-${randomUUID()}.mjs`);
    copyFileSync(new URL('./storybook-setup.mjs', import.meta.url), file);
    process.once('exit', () => { try { unlinkSync(file); } catch {} });
    setupFiles.push(file);
    browser.commands.testudoPrepare = (_, info) => {
      const { story, test, options = {} } = info;
      selected.add(story);
      const path = Object.hasOwn(references, story) ? references[story] : options.reference;
      const previous = Object.hasOwn(compareToPrevious, story) ? compareToPrevious[story] : options.compareToPrevious;
      if (path === undefined && (previous === undefined || previous === false)) return null;
      if (!results.has(test)) results.set(test, []);
      try {
        if (previous !== undefined && typeof previous !== 'boolean') throw Error('compareToPrevious must be boolean');
        if (options.comparison && Object.keys(options.comparison).some(key => !['design', 'previous'].includes(key)))
          throw Error('Expected comparison.design or comparison.previous');
        if (path !== undefined && !referencesByPath.has(path))
          referencesByPath.set(path, reference(realpathSync(root), path));
        const design = referencesByPath.get(path);
        const viewport = options.viewport ?? design;
        if (viewport && (![viewport.width, viewport.height].every(n => Number.isInteger(n) && n > 0)
          || viewport.width * viewport.height > 32000000)) throw Error('Invalid visual viewport');
        const policy = {};
        for (const key of ['design', 'previous']) {
          const override = options.comparison?.[key];
          if (override !== undefined && (!override || typeof override !== 'object' || Array.isArray(override)))
            throw Error(`Invalid comparison.${key}`);
          if (Object.values(override ?? {}).some(v => v === null)) throw Error('Invalid null tolerance');
          policy[key] = { ...comparison[key], ...options.comparison?.[key] };
        }
        pending.set(test, { design, previous: previous ?? false, comparison: policy });
        return { width: viewport?.width, height: viewport?.height };
      } catch (e) { failure(info, e); }
    };
    browser.commands.testudoCapture = async (ctx, info) => {
      const { story, test } = info;
      const { design, previous, comparison } = pending.get(test);
      pending.delete(test);
      const attempts = results.get(test);
      let result;
      try {
        const actual = await capture(ctx);
        if (!baselines.has(test)) baselines.set(test, randomUUID());
        result = await compare({
          baseline_key: baselines.get(test),
          // Vite resolves both the discovered config and any CLI override.
          suite: vitest.vite.config.configFile || vitest.config.root,
          story, project: project.name ?? '', browser: browser.name,
          environment: `${process.platform} · ${await (await ctx.frame()).evaluate(() => {
            const fonts = new Set(Array.from(document.querySelectorAll('#storybook-root, #storybook-root *'),
              el => getComputedStyle(el).fontFamily));
            return `${navigator.userAgent} · Fonts: ${[...fonts].join('; ')}`;
          })}`,
          artifact: randomUUID(), attempt: attempts.length + 1, comparison, previous, design: design?.file,
        }, design && readFileSync(design.frozen), actual);
      } catch (e) { failure(info, e); }
      attempts.push(result);
      if (!result.passed) throw Error(result.summary);
    };
  }
  return {
    reset() {
      for (const map of [pending, results, seen, selected, baselines, referencesByPath]) map.clear();
    },
    report(test, transport) {
      const id = test.meta?.()?.storyId;
      // A selected test that bypassed the capture hook must not silently
      // satisfy a configured project mapping.
      if (id) {
        selected.add(id);
        if (test.result().state === 'skipped' || results.get(test.id)?.length) seen.add(id);
      }
      for (const attempt of results.get(test.id) ?? []) {
        transport.send({ type: 'visualComparison', testId: test.id, ...attempt });
      }
    },
    unmatched() {
      const filtered = vitest.filenamePattern?.length || vitest.config.cliExclude?.length
          || vitest.config.testNamePattern || vitest.config.project?.length || vitest.config.changed
          || vitest.config.shard || vitest.config.related || vitest.config.tagsFilter?.length
          || process.argv.some(arg => /\.(stories|story)\./.test(arg));
      const missing = [...ids].filter(id => !seen.has(id) && (!filtered || selected.has(id)));
      if (missing.length) console.error(`Unmatched Storybook visual checks: ${missing.join(', ')}. Check story IDs and addon-vitest Chromium setup.`);
      return missing.length > 0;
    },
  };
}
