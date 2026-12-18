// Used only with --list. Playwright resolves inherited and title tags for us.
export default class TagReporter {
  printsToStdio() { return true; }

  onBegin(_config, suite) {
    const tags = new Set(suite.allTests().flatMap(test => test.tags ?? []));
    // Configs and test modules can also write to stdout.
    console.log('\nTESTUDO_TAGS=' + JSON.stringify([...tags].sort()));
  }

  onError(error) {
    console.error(error.message);
  }
}
