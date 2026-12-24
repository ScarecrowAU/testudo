<p align="center"><img src="packaging/testudo.svg" alt="Testudo logo: a tortoise whose shell is a stack of locked shields" width="128"></p>

<h1 align="center">Testudo</h1>

<p align="center"><em>Watch your tests, not your terminal.</em></p>

Testudo is a native test runner written in [Blood](https://github.com/anomalyco/blood). It runs your test suites, shows live views of the headless browsers they drive, and reports their results. Every run is recorded so you can scrub through it, compare it with earlier runs and spot flaky tests. It uses your project's existing runners and requires no changes to your tests.

![Testudo running a Playwright suite: live and finished browser pages, a Vitest suite queued behind it and runner output below](docs/screenshots/live.png)

## Compatibility

| Test system | Status | Live browser view | Re-run one test | Tested with |
|---|---|:---:|:---:|---|
| [Playwright Test](https://playwright.dev) | ✅ Supported | ✅ | ✅ | 1.60, 1.64 |
| [Vitest](https://vitest.dev) 3+ | ✅ Supported | ✅ ¹ | ✅ | 3.0–3.2, 4.1 |
| [Storybook](https://storybook.js.org) | ✅ Supported ² | ✅ | ✅ | addon-vitest |
| [Jest](https://jestjs.io) | 🗓️ Planned | — | | |
| [Bun](https://bun.sh/docs/cli/test) | 🗓️ Planned | — | | |
| [Rstest](https://rstest.rs) | 🗓️ Planned | | | |
| Go | 🗓️ Planned ³ | — | | |
| Rust | 🗓️ Planned | — | | |

<sub>¹ In browser mode (Playwright provider).</sub><br><sub>² Through its Vitest addon or a Playwright story suite.</sub><br><sub>³ Already found by Scan, not runnable yet.</sub><br><sub>— The runner drives no browser.</sub>

Point Testudo at any directory, including a monorepo root, and it finds `playwright*.config.*`, Vitest configs and workspaces, and `vite.config.*` files with a `test` block. Each suite runs with the runner installed in its own project and the Node version from its `.nvmrc` or `.node-version` through nvm or fnm, so a monorepo can mix versions. Testudo captures Chromium on every supported Playwright version, and Firefox and WebKit on Playwright versions that have `page.screencast`.

In a git repository with linked worktrees, the directory box shows the main worktree and a selector beside it picks which worktree to scan and run; opening Testudo inside a linked worktree preselects it. Scans skip any folder below the root that has its own `.git`, such as linked worktrees in `.claude/worktrees/*`, nested clones and submodules. One worktree never lists another's suites.

If Testudo warns about missing Chromium, open the Playwright suite and click **Copy command**. Run it in a terminal, then click **Scan**. The command uses the suite's own Playwright version, which can require a different Chromium revision from the one `pnpx` installs. It also accounts for the suite's browser cache, including `PLAYWRIGHT_BROWSERS_PATH` set in a project rule or `env_file`. `testudo-cli suites <dir>` prints the same command.

Runs on Linux and macOS. The desktop and CLI share settings, SQLite history and frame recordings with earlier Testudo releases.

## Screenshots

**Watch or scrub one page** with its steps, network and console in step with the recording:

![Focus view: one recorded page with a timeline scrubber and its test steps](docs/screenshots/focus.png)

**Compare with up to 5 earlier runs** of the same test, played side by side and aligned by step:

![Comparison: this run and three earlier runs of the same test in a grid, aligned by step](docs/screenshots/compare.png)

**[Compare Storybook renders](#storybook-visual-comparisons)** against a design PNG or a previous run. Here the highlighted checkout label changed within the configured tolerance:

![Storybook comparison: the reference says Checkout and the current story says Continue to checkout, with changed pixels highlighted](docs/screenshots/storybook.png)

**Unit tests without a browser** get a tile per test file, with each test's result and what it printed; click one to read its whole log:

![A Vitest run: one tile per test file listing its tests, their times and their console output](docs/screenshots/unit-tests.png)

**History** of every run, with pass rate, flaky tests and a timeline you can replay:

![History: run list with summary, run timeline and recorded pages](docs/screenshots/history.png)

## Install

Download an archive for Linux (x86-64-v3 or newer) or Apple silicon from [Releases](https://github.com/ScarecrowAU/testudo/releases). Extract it and keep `testudo`, `testudo-cli` and `adapters/` together. See [Verifying releases](SECURITY.md#verifying-releases) for signature checks.

The Blood build uses SQLite 3.42 or newer. The Linux desktop needs Wayland or X11, a Vulkan driver and the [font and window libraries](CONTRIBUTING.md#setting-up). The Linux CLI runs without a display or graphics libraries. On Apple silicon, use macOS 15 or newer.

To build from source, install the [build dependencies](CONTRIBUTING.md#setting-up), then run:

```sh
make toolchain                   # checksum-verified Blood 0.0.21 under target/
make install                     # into ~/.local, with a desktop entry
make install PREFIX=/usr/local   # if you have write access to /usr/local
make uninstall                   # run history is kept
```

On Linux this adds a desktop entry and icons. On macOS it adds `Testudo.app` to `~/Applications`. Set `MACAPPDIR=/Applications` to install it for all users. The app runs the installed `bin/testudo`, so updates apply to it.

MP4 export needs `ffmpeg`. Update checks use `curl`, and installing a stable update requires `minisign` on `PATH`.

### Updates

If a local build or CLI update replaces the running desktop executable, Testudo offers to restart and reopen your project, even with GitHub checks disabled. Dismiss the banner to keep working and restart later from Settings → Updates.

Testudo checks GitHub for a newer version at startup and once a day, and offers to install it in place; restart to use it. Pick the channel in Settings or with `testudo-cli update --channel`:

| Channel | Follows | Installs |
|---|---|---|
| `stable` (default) | GitHub releases | The release archive for your platform, after checking its signature against the key built into Testudo. |
| `bleeding-edge` | Every commit on `main` | A build of that commit in `~/.cache/testudo/src`. Needs Git and the [build dependencies](CONTRIBUTING.md#setting-up). The updater fetches the pinned Blood toolchain. |

**Upgrading from the Rust version?** Its `bleeding-edge` updater calls Cargo. For the first upgrade to Blood, follow the [source install steps](#install) or install a signed Blood release. Your settings and recordings carry over.

```sh
testudo-cli update --check   # report whether there's a newer version
testudo-cli update           # install it
```

Development builds, and installs that Testudo can't write to such as `/usr/local` without sudo, only report updates.

Testudo stages both programs and the adapters before replacing any files. If a replacement fails, it rolls back the changes. If the rollback itself fails, the error points to the `.testudo-update` folders containing the previous files. Restore those files or reinstall before trying another update.

## Usage

```sh
testudo ~/dev/my-repo                      # list the suites found in the repo
testudo ~/dev/my-repo --run playwright     # ...and start the matching ones
testudo --replay <run-id> --at 1.5         # open a recorded run at 1.5 s

testudo-cli suites ~/dev/my-repo           # list discovered suites
testudo-cli run ~/dev/my-repo              # run every suite headlessly, recorded
testudo-cli history
testudo-cli show <run-id>                  # see test results and page IDs
testudo-cli export <run-id> <page-id> out.mp4
```

Filters match `all`, a runner name, or part of a suite name or config path. Arguments after `--` go to every started runner.

Click a suite name to configure a run in the main pane. Add extra arguments (quote values containing spaces), optionally stop after the first failure, then press **Start**. The queue keeps the options you chose at that point. **Cancel** returns to the live view. Drafts stay separate for each suite until you scan again. The ▶ shortcut and **Run all** use project and startup defaults for newly queued suites. Suites already in the queue keep their saved arguments.

Workers, retries and test timeout stay in sync with **Extra arguments** in both directions. Workers accepts a count or percentage such as `50%`. Playwright also offers **Repeat each**, and Vitest offers **Hook timeout**. Timeouts are in milliseconds. Clear a field to omit its flag and use the project or runner default. For example, typing `--workers=2` in Playwright sets Workers to 2. Changing Workers to 4 updates the flag to `--workers=4`.

Opening a Playwright suite loads its config and test files with `--list` to discover tags without running tests. Search and check tags to run tests matching **any** selection. Tags are case-sensitive. Searching keeps hidden selections. **Clear all** removes the tag filter. The checklist adds a trailing `--grep` to **Extra arguments**. Editing the generated expression updates the checks for known tags. A custom grep stays intact and disables the checklist until you remove it. Discovery ignores editable startup arguments so clearing a filter reveals all suite tags. If a project rule in `.testudo/config.json` supplies a grep, remove it and click **Retry** to enable tag selection.

Suites run one at a time. **Run all** queues them, and so does ▶ while a run is going. The next suite starts when the running one finishes. A queued suite's **Start** button runs it straight away, alongside the running one.

In the live view, the sidebar lists each run with its counts and the tests running right now; click a run to show its results in the grid. Tests that open no browser page get a tile with their output and error instead. API tests and setup projects get a tile per test, and plain Vitest gets a tile per test file. Click such a tile to read its whole log. **Hide completed** leaves completed tests out of the grid, except failures. Untick it to bring them back.

Click a test in the sidebar to open its page or log and see its last 20 results, oldest first. For long logs, **Read full log** loads the recorded output, including earlier attempts, in pages of 200 lines. New output appears automatically in Live and when you refresh History, keeping your current page. If recording is disabled, only the latest 2,000 lines of the current attempt are available.

A finished run’s **Re-run** button runs its suite again with the original arguments. Use **Re-run test** on a browser page or in a test log to run just that test. For a shared Vitest browser page, click the test in the sidebar to open its log.

Testudo keeps the runner options and selects the test by project, file and full name, so parameterized cases on the same line can run separately. It also matches the source line for Playwright and Node-based Vitest tests. Vitest browser mode, including Storybook, can change line numbers when it transforms a file. Testudo runs repeated Playwright tests once. From a browser page, it follows the new page and keeps any comparison. Each retry’s recording shows the steps and result of that attempt.

In Vitest watch mode, the test list and counts reflect the latest cycle. History shows the new counts after each cycle and marks the run as running until the process exits. Earlier cycles remain on the recording timeline. **Refresh** in History picks up changes to an open recording and keeps your playback position.

In the focus view, the mouse wheel scrubs, Shift+wheel or the ← and → keys step one frame, Space plays or pauses, and Esc returns to the grid. When you stop a run with its Stop button, by closing the window or with Ctrl+C, the runner gets time to shut down cleanly before Testudo kills anything.

### Storybook visual comparisons

With Storybook 10.6, addon-vitest, Vitest 4.1 and the Playwright Chromium
provider, opt in from a story:

```ts
export const Primary = {
  parameters: {
    testudo: {
      reference: 'designs/primary.png',
      compareToPrevious: true,
      comparison: { design: { ignoreAntialiasing: true, maxDiffPercent: 0.1 } },
    },
  },
};
```

Use either source or both. The reference is a local 1× sRGB PNG relative to the
project config root (otherwise the suite directory). The first recorded pass
seeds history. Future runs check the latest compatible passing story, even
with `--no-record`. Exact matching is the default. A failed check fails the test.

Click **Visual** on a test row in Live or History to open a local browser
review, or run `testudo-cli visuals <run-id>` to print the review file paths.
Keep the files with their recordings. [Configuration, tolerances and viewer controls](docs/storybook-comparisons.md)
include project-level mappings for suites where you cannot edit the stories.

## Configuration

Open **Settings** at the top right to set the recording resolution, frame rate and storage folder, delete old recordings or check for updates. Testudo saves settings to `~/.config/testudo/settings.json`, and `testudo-cli` uses them too.

If the desktop can't open your history, you can still run tests and watch live previews. Testudo shows the storage error and disables recording for that session. Check the folder in **Settings → Storage** and restart to resume recording.

If another process is writing to the database, Testudo keeps showing live output and retries the recording. **Replay** appears once the finished run is saved. The recorder buffers up to 32 MiB of pending events across runs and writes browser frames separately. If that buffer fills, Testudo warns you and marks partial recordings as interrupted. A run that couldn't fit even its first event is unavailable in History. If SQLite repeatedly rejects an event for another reason, Testudo stops recording that run, reports the error and lets the queue continue. Recording errors leave the runner's exit code intact.

| Environment variable | Default | Effect |
|---|---|---|
| `TESTUDO_DATA_DIR` | `~/.local/share/testudo` | Where history and recordings live. Relative paths start in the directory where you launched Testudo. |
| `TESTUDO_CONFIG_DIR` | `~/.config/testudo` | Where settings live. |
| `TESTUDO_KEEP_RUNS` | 200 | Delete whole runs beyond the newest N. |
| `TESTUDO_MAX_FRAMES_MB` | 5120 | Cap on recorded frames. The oldest runs lose their frames first and keep their results. |
| `TESTUDO_KEEP_FRAMES` | `all` | `failed` keeps failed attempts even when a retry passes. In mixed Vitest runs, shared browser recordings are kept unless Vitest confirms that browser mode passed and only Node tests failed. Pages opened directly by failing Node workers are kept. Stories with `compareToPrevious` keep their final passing PNG as a baseline until frame or run pruning. |

To apply retention immediately, run `testudo-cli prune [--keep N] [--max-frames-mb N]`. Omitted limits use the settings above. **This deletes data without prompting.** `--keep 0` deletes all finished runs. `--max-frames-mb 0` removes their recordings, including Storybook baselines. Active runs are always skipped.

### Project config

A project can give its runs extra environment variables and arguments in `.testudo/config.json`. The file is JSON5, so comments, unquoted keys, single quotes and trailing commas are fine. Testudo uses the nearest one at or above the scanned directory, up to the repository root, and paths in it are relative to the folder holding `.testudo`.

```json5
{
  $schema: "https://raw.githubusercontent.com/ScarecrowAU/testudo/main/schemas/testudo-config.schema.json",
  rules: [
    // Global: no `path`, applies to every suite (of the listed runners).
    { runner: "playwright", env: { CI: "1" }, args: ["--retries=1"] },
    // Local: applies to suites whose directory matches the glob.
    {
      path: "apps/web/**",
      runner: ["playwright", "vitest"],     // optional, default: all runners
      env: { API_URL: "http://localhost:4000" },
      env_file: "apps/web/.env.test",       // KEY=value lines
      args: ["--workers=2"],
      replaceGlobalArgs: true,              // drop the global rules' args
    },
  ],
}
```

`path` matches the suite's directory: `*` stays within one folder, `**` crosses folders, and `apps/{web,admin}` matches either named folder. Matching rules merge, globals first and then locals, each in file order, so local rules win conflicts. `env` merges by name, and within a rule `env` overrides `env_file`. Global arguments precede local arguments.

Run arguments from the GUI or after the CLI's `--` normally follow project arguments. Three exceptions apply.

- Vitest run values for `--maxWorkers`, `--minWorkers` (Vitest 3), `--retry`, `--testTimeout`, `--hookTimeout` and `--bail` replace the corresponding project defaults. Clearing a field restores its project default.
- Playwright rejects a run grep (including a tag selection) if the project also supplies `--grep` or `-g`.
- If project arguments include a runner `--` separator, Playwright and Vitest receive run options before that separator. Project positional arguments follow it, then any positional arguments after the run's own separator.

Testudo's own variables take precedence, and `NODE_OPTIONS` and `PATH` are combined with Testudo's. The run output lists the names of the variables Testudo set, but not their values. Each run reads the config and its `env_file`s when it starts, so edits apply to the next run without a rescan. A config that doesn't parse, or a missing `env_file`, shows as a warning on the affected suites when scanned, and a run won't start until it's fixed.

The `$schema` line gives editors completion, hover docs and validation from [`schemas/testudo-config.schema.json`](schemas/testudo-config.schema.json). Editors read `.json` files as JSON with comments, so quote keys and use double quotes to avoid editor errors. Testudo uses SQLite's JSON5 reader.

## How it works

```mermaid
flowchart LR
  subgraph testudo["Testudo (Blood)"]
    orch[Runner]
    ingest["Ingest<br/>(Unix socket)"]
    ui["Desktop or CLI"]
    rec["Recorder<br/>(SQLite + frame files)"]
    ingest --> orch
    orch --> ui
    orch --> rec
    rec -- replay --> ui
  end
  subgraph project["your project (untouched)"]
    runner["playwright test / vitest run"]
    reporter["reporter"]
    preload["preload.mjs<br/>(frames, network, console)"]
    runner --- reporter
    runner --- preload
  end
  orch -- "spawn + env" --> runner
  reporter -- "test events" --> ingest
  preload -- "frames + events" --> ingest
```

The adapters in `adapters/js` are injected only through the runner's command line and environment: `PW_TEST_REPORTER`, `--reporter` and `NODE_OPTIONS=--import`. Frames are stored as the browser's own JPEGs, with repeated frames deduplicated.

| Path | What |
|---|---|
| `src/discovery.blood`, `src/project.blood`, `src/launch.blood` | Suite discovery, project rules and runner setup. |
| `src/runner.blood`, `src/protocol.blood` | Process orchestration and wire protocol shared with `adapters/js/transport.mjs`. |
| `src/store.blood`, `src/recorder.blood`, `src/frames.blood` | SQLite history, frame recordings, retention and MP4 export. |
| `src/storage_worker.blood` | Desktop background thread for recording, measuring storage and deleting old runs. |
| `src/visual.blood`, `src/pixels.blood`, `src/review.blood` | Storybook comparisons, lossless snapshots and review pages. |
| `src/main.blood`, `src/desktop.blood`, `src/view.blood` | Native desktop built with Blood's `ui` and `ui.app` packages. |
| `src/cli.blood`, `src/dev.blood` | The headless CLI and development watcher. |
| `src/update.blood` | Update checks and in-place installs from releases or `main`. |
| `adapters/js` | Zero-dependency Node adapters. |
| `examples/` | Demo projects. `acme-shop` has a Playwright and a Vitest suite and is used for the screenshots. `playwright-demo` and `vitest-browser-demo` cover Playwright and Vitest browser mode. |

## Developing

```sh
make toolchain                                   # once per checkout
make dev                                         # rebuild on change, restart the GUI
make dev ARGS="~/dev/some-app --run playwright"  # args are passed to testudo
make test
make lint
```

`make dev` restarts only after a successful build and logs to `target/dev/testudo.log`. To export Testudo's own traces over OTLP/HTTP, set `TESTUDO_OTLP_ENDPOINT=http://127.0.0.1:4318` in the environment or `dev/.env`. Logs require a separate opt-in, `TESTUDO_OTLP_LOGS=1`.

See [CONTRIBUTING.md](CONTRIBUTING.md) for setup, conventions and how pull requests are reviewed.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in Testudo by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
