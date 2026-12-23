// Vitest reporter (Vitest 3+ reporter API): streams test lifecycle to Testudo.
// Injected by Testudo with `--reporter=<path>`; covers Storybook's addon-vitest.

import { stripVTControlCharacters as plain } from 'node:util';
import { connect } from './transport.mjs';
import { installVisuals } from './storybook.mjs';

const STATUS = { passed: 'passed', failed: 'failed', skipped: 'skipped', pending: 'skipped' };

export default class TestudoVitestReporter {
  constructor() {
    this.t = connect({ role: 'reporter', runner: 'vitest' });
    // Vitest can deliver onTestCaseResult before onTestCaseReady for fast tests
    // under load. Testudo's protocol requires begin before end (a begin for an
    // ended test means "retry, reset"), so synthesize the begin when the result
    // comes first and drop the late ready.
    this.begun = new Set();
  }

  onInit(ctx) {
    if (process.env.TESTUDO_VISUAL_EXE) this.visual = installVisuals(ctx);
  }

  onTestRunStart() {
    this.begun.clear(); // watch mode: each run starts fresh
    this.visual?.reset();
    this.t.send({ type: 'runBegin' });
  }

  // A file's tests are known before they run: announce them as pending.
  onTestModuleCollected(testModule) {
    for (const testCase of testModule.children.allTests()) {
      if (this.begun.has(testCase.id)) continue;
      this.t.send({
        type: 'testQueued',
        testId: testCase.id,
        title: testCase.name,
        titlePath: testCase.fullName.split(' > '),
        file: testCase.module.moduleId,
        line: testCase.location?.line,
        project: testCase.project?.name || undefined,
        browserMode: testCase.project?.config?.browser?.enabled,
      });
    }
  }

  onTestCaseReady(testCase) {
    if (this.begun.has(testCase.id)) return;
    this.begun.add(testCase.id);
    this.t.send({
      type: 'testBegin',
      testId: testCase.id,
      title: testCase.name,
      titlePath: testCase.fullName.split(' > '),
      file: testCase.module.moduleId,
      line: testCase.location?.line,
      project: testCase.project?.name || undefined,
      browserMode: testCase.project?.config?.browser?.enabled,
    });
  }

  onTestCaseResult(testCase) {
    if (!this.begun.has(testCase.id)) this.onTestCaseReady(testCase);
    const result = testCase.result();
    this.visual?.report(testCase, this.t);
    this.t.send({
      type: 'testEnd',
      testId: testCase.id,
      status: STATUS[result.state] ?? 'unknown',
      durationMs: testCase.diagnostic()?.duration,
      error: result.errors?.[0]?.message && plain(result.errors[0].message),
      note: result.state === 'skipped' && result.note ? plain(result.note) : undefined,
    });
  }

  // console.log and friends, attributed to the test (or suite) that logged.
  onUserConsoleLog(log) {
    if (!log?.taskId || !log.content) return;
    this.t.send({
      type: 'testOutput',
      testId: log.taskId,
      stream: log.type === 'stderr' ? 'stderr' : 'stdout',
      text: plain(String(log.content)),
    });
  }

  async onTestRunEnd(_modules, _errors, reason) {
    if ((reason === 'passed' || reason === 'failed') && this.visual?.unmatched()) {
      reason = 'failed';
      process.exitCode = 1;
    }
    this.t.send({ type: 'runEnd', status: reason });
    // Flush, don't close: in watch mode another run follows on the same connection.
    await this.t.flush();
  }
}
