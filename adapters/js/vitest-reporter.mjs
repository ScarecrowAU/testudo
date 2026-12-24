// Vitest reporter (Vitest 3+ reporter API): streams test lifecycle to Testudo.
// Injected by Testudo with `--reporter=<path>`; covers Storybook's addon-vitest.

import { resolve } from 'node:path';
import { stripVTControlCharacters as plain } from 'node:util';
import { connect } from './transport.mjs';
import { installVisuals } from './storybook.mjs';

const STATUS = { passed: 'passed', failed: 'failed', skipped: 'skipped', pending: 'skipped' };

// Vitest's CLI matches filenames by substring and project names by wildcard.
// Narrow the project's own discovery results, preserving its include/exclude
// rules. Otherwise Button.test.ts can also run Primary in IconButton.test.ts.
function selectFile(ctx, [location, name]) {
  const file = resolve(location.replace(/:\d+$/, ''));
  for (const project of ctx.projects) {
    const glob = project.globTestFiles.bind(project);
    project.globTestFiles = async (filters) => {
      if (project.name !== name) return { testFiles: [], typecheckTestFiles: [] };
      const files = await glob(filters);
      return {
        testFiles: files.testFiles.filter(path => path === file),
        typecheckTestFiles: files.typecheckTestFiles.filter(path => path === file),
      };
    };
  }
}

function details(testCase) {
  // A literal " > " in a suite or test name is indistinguishable from the
  // separator in fullName. The runner matches the actual names joined by spaces.
  const titlePath = [testCase.name];
  for (let parent = testCase.parent; parent?.type === 'suite'; parent = parent.parent)
    titlePath.unshift(parent.name);
  return {
    testId: testCase.id,
    title: testCase.name,
    titlePath,
    file: testCase.module.moduleId,
    line: testCase.location?.line,
    project: testCase.project?.name || undefined,
    browserMode: testCase.project?.config?.browser?.enabled,
  };
}

// Setup, collection and teardown can fail without a failed test case. Check
// the complete module results before declaring shared browser footage safe
// to discard. Vitest's ok() alone also accepts unfinished modules.
function onlyNodeFailures(modules) {
  let failed = false;
  let browserPassed = false;
  for (const mod of modules) {
    const browser = mod.project.config.browser?.enabled;
    if (!mod.ok()) {
      if (browser !== false) return false;
      failed = true;
    } else {
      const state = mod.state();
      if ((state !== 'passed' && state !== 'skipped') || mod.errors().length) return false;
      if (browser && state === 'passed') browserPassed = true;
    }
  }
  return failed && browserPassed;
}

export default class TestudoVitestReporter {
  constructor() {
    this.t = connect({ role: 'reporter', runner: 'vitest' });
    // Vitest can deliver console output or a result before onTestCaseReady.
    // Announce the start once, even if the ready callback arrives at the end.
    this.queued = new Map();
    this.begun = new Set();
  }

  onInit(ctx) {
    if (!this.t.enabled) return;
    if (process.env.TESTUDO_VITEST_RERUN) {
      this.single = true;
      selectFile(ctx, JSON.parse(process.env.TESTUDO_VITEST_RERUN));
    }
    if (process.env.TESTUDO_VISUAL_EXE) this.visual = installVisuals(ctx);
  }

  onTestRunStart(specifications) {
    // Browser-mode location filtering runs before Vitest maps generated
    // lines to source. Use the exact file and full name there, even when
    // replaying an older recording that predates the browserMode field.
    if (this.single) {
      for (const spec of specifications)
        if (spec.project.config.browser?.enabled) spec.testLines = undefined;
    }
    this.expectedModules = specifications.length;
    this.queued.clear(); // watch mode: each run starts fresh
    this.begun.clear();
    this.visual?.reset();
    this.t.send({ type: 'runBegin' });
  }

  // A file's tests are known before they run: announce them as pending.
  onTestModuleCollected(testModule) {
    for (const testCase of testModule.children.allTests()) {
      if (this.begun.has(testCase.id)) continue;
      this.queued.set(testCase.id, testCase);
      this.t.send({ type: 'testQueued', ...details(testCase) });
    }
  }

  onTestCaseReady(testCase) {
    if (this.begun.has(testCase.id)) return;
    this.queued.delete(testCase.id);
    this.begun.add(testCase.id);
    this.t.send({ type: 'testBegin', ...details(testCase) });
  }

  onTestCaseResult(testCase) {
    if (!this.begun.has(testCase.id)) this.onTestCaseReady(testCase);
    const result = testCase.result();
    const diagnostic = testCase.diagnostic();
    this.visual?.report(testCase, this.t);
    this.t.send({
      type: 'testEnd',
      testId: testCase.id,
      status: STATUS[result.state] ?? 'unknown',
      durationMs: diagnostic?.duration,
      // Vitest can collapse several attempts into a single passing result.
      flaky: diagnostic?.flaky || undefined,
      error: result.errors?.[0]?.message && plain(result.errors[0].message),
      note: result.state === 'skipped' && result.note ? plain(result.note) : undefined,
    });
  }

  // console.log and friends, attributed to the test (or suite) that logged.
  onUserConsoleLog(log) {
    if (!log?.taskId || !log.content) return;
    const testCase = this.queued.get(log.taskId);
    if (testCase) this.onTestCaseReady(testCase);
    this.t.send({
      type: 'testOutput',
      testId: log.taskId,
      stream: log.type === 'stderr' ? 'stderr' : 'stdout',
      text: plain(String(log.content)),
    });
  }

  async onTestRunEnd(modules, errors, reason) {
    const unmatched = (reason === 'passed' || reason === 'failed') && this.visual?.unmatched();
    if (unmatched) {
      reason = 'failed';
      process.exitCode = 1;
    }
    const nodeOnlyFailure = reason === 'failed' && !unmatched && !errors.length &&
      modules.length === this.expectedModules && onlyNodeFailures(modules);
    this.t.send({ type: 'runEnd', status: reason, nodeOnlyFailure: nodeOnlyFailure || undefined });
    // Flush, don't close: in watch mode another run follows on the same connection.
    await this.t.flush();
  }
}
