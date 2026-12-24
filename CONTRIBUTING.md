# Contributing to Testudo

Bug reports, runner requests and pull requests are welcome. For anything bigger than a small fix, open an issue first so we can agree on the approach before you spend time on it.

## Setting up

You need:

- Git, Make, curl, tar, Clang with C23 `#embed` support, and SQLite 3.42 or newer. `make toolchain` downloads the pinned [Blood](https://github.com/anomalyco/blood) compiler and standard library into `target/` and verifies the archive's SHA-256. You can also set `BLOOD` to the absolute path of a matching compiler.
- Perl for the process and Unix socket tests, and Node 24 for the example projects. Testudo runs each project's own Node tools.
- On Apple silicon, macOS 15 or newer and the Xcode command line tools. CI uses Xcode 26.3 for C23 `#embed` in the Metal shaders.
- On Linux, an x86-64-v3 or ARM64 system, a Vulkan driver and the desktop development libraries. For example, on Ubuntu 24.04:

  ```sh
  sudo apt install git make curl unzip perl clang-20 lld-20 libsqlite3-dev \
    libfontconfig-dev libfreetype-dev libharfbuzz-dev libwayland-dev \
    libxkbcommon-dev libxcb1-dev libxcb-randr0-dev libvulkan1 mesa-vulkan-drivers
  ```

- The first Linux build fetches and verifies wgpu-native in `target/wgpu`. `scripts/blood` configures Clang for the pinned UI package and uses Blood's LLD selection, with mold 3 as a fallback. Set `CLANG` to select a non-default Linux compiler.
- Optionally `ffmpeg` for MP4 export and `minisign` for installing signed releases.

Then:

```sh
make toolchain
make build                                       # target/release/{testudo,testudo-cli}
make dev                                         # rebuild on change, restart the GUI
make dev ARGS="~/dev/some-app --run playwright"  # args are passed to testudo
```

`make dev` only restarts the app after a successful build, so a compile error keeps the current window. Edits to `adapters/js` need no restart; every run loads them fresh. `make debug` builds both programs in `target/debug/` once. For individual compiler commands use `scripts/blood`, for example `scripts/blood test src/frames_tests.blood`. Run one command per store at a time; `make build` uses a separate copy under `target/blood-release/` to stamp the version and commit.

The watcher writes JSON lines to `target/dev/testudo.log` and rotates the previous log to `testudo.prev.log`. Outside the watcher, set `TESTUDO_LOG_FILE` to enable file logging. Use `TESTUDO_LOG=debug` for window timing. The watcher also reads `TESTUDO_*` settings from the ignored `dev/.env`; exported variables take precedence. Set `TESTUDO_OTLP_ENDPOINT` to your collector's base URL for traces, `TESTUDO_OTLP_LOGS=1` to also send logs, and `TESTUDO_OTLP_FILTER` to adjust the minimum level. `TESTUDO_OTLP_TOKEN` supplies a bearer token. Use a local collector or HTTPS. Testudo removes its diagnostic settings from runner and tag discovery environments.

The projects in `examples/` are for pointing Testudo at:

- `acme-shop`: a small shop with a Playwright end-to-end suite and a Vitest unit suite. Playwright serves the shop's pages at `https://acme.shop/`, so the tests need no server or network. The README screenshots come from it.
- `playwright-demo`: three bare Playwright tests, one of them failing on purpose.
- `vitest-browser-demo`: Vitest browser mode, the setup Storybook's addon-vitest uses.
- `storybook-demo`: run `make debug` at the repository root,
  then `npm ci`, `npx playwright install chromium` and `npm test` in the
  example. The test creates an isolated project and recording store, checks
  visual verdicts and retries, and drives the review page in Chromium. Set
  `VISUAL_SCREENSHOTS` to a directory to save screenshots of the three modes.

```sh
(cd examples/acme-shop && npm install && npx playwright install chromium-headless-shell)
(cd examples/playwright-demo && npm install && npx playwright install chromium-headless-shell)
(cd examples/vitest-browser-demo && npm install)
make dev ARGS="examples/acme-shop --run all"
```

To retake the README screenshots after a UI change, run `make screenshots`. To retake only some, name them, for example `scripts/screenshots.sh live focus`. The script runs Acme Shop in a throwaway home and captures Testudo's native headless renderer. If the live shots catch the wrong moment on your machine, adjust `LIVE_WAIT` and `UNIT_WAIT` in milliseconds. To capture a specific recording, use `target/release/testudo --replay <run-id> --at 3 --screenshot history.png`.

## Before opening a pull request

```sh
make test   # Blood tests, including headless UI input
make lint   # Blood type, ownership and lint checks
make build  # both release entry points
```

CI tests the locked dependencies, stages an install and records Vitest on Ubuntu and macOS. On Linux it also runs Playwright, checks the rendered pixels in History and focused comparisons, and verifies Storybook comparisons and the review controls in Chromium.

To check the native renderer locally after `make build`, run:

```sh
TESTUDO_SCREENSHOT_BIN="$PWD/target/release/testudo" \
BLOOD_NO_VERDICT_CACHE=1 scripts/blood test src/pictures_tests.blood --timeout 90
```

Set `TESTUDO_HISTORY_PNG` as well to check a History screenshot taken at the end of an Acme Shop Playwright run.

To exercise single-test reruns locally, install the Acme Shop and Storybook demo dependencies and Chromium as above, then run:

```sh
TESTUDO_RERUN_MODULES=examples/acme-shop/node_modules \
TESTUDO_BROWSER_MODULES=examples/storybook-demo/node_modules \
BLOOD_NO_VERDICT_CACHE=1 scripts/blood test src/runner_tests.blood -k reruns --timeout 90
```

To test the embedded release key locally, set `TESTUDO_SIGNED_ARCHIVE` to a published archive with its `.minisig` file alongside it and run `make test` with `minisign` on `PATH`.

For changes to recording, adapters or the UI, also run a real suite through Testudo, from an example project or your own, and check the result in the live view and in History. Include a screenshot or short recording for UI changes.

## Conventions

- **Tests** live beside the code they cover in `src/*_tests.blood`. Add a regression test with a bug fix where the behaviour can be tested without a browser.
- **Blood** uses the `testudo` namespace. Keep helpers private, declare required services with `needs`, and pair owned resources with `defer` or `errdefer`.
- **Errors** use `fails { Error }` with enough context for the user to act. Surface background failures in the window without interrupting a run.
- **Project configuration** changes belong in both `src/project.blood` and `schemas/testudo-config.schema.json`. The Blood tests and Linux CI check the parser and editor schema against the README example and `schemas/testudo-config.cases.json`. Add examples there when changing the format.
- **Comments** explain design decisions and non-obvious constraints.
- **Adapters** in `adapters/js` are plain ESM with no dependencies, and must never write to or install anything in the user's project. They must do nothing when `TESTUDO_SOCKET` isn't set.
- **The protocol** in `src/protocol.blood` is mirrored by hand in `adapters/js/transport.mjs`. Change both together.
- **GPU memory** is managed in `src/pictures.blood`: replace textures in place and release images when their pages leave the view.
- **The README** describes how Testudo works now. Update it in the same pull request when behaviour, commands or settings change.

## Pull requests

- Keep each pull request to one change. Several small ones review faster than one big one.
- Title it in conventional-commit style: `fix: …`, `feat: …`, `docs: …`, `chore: …`, `ci: …`.
- Fill in the template: what and why, how you tested it, and the checklist.
- Pull requests need the `CI` check to pass and a maintainer's approval, and are squash-merged.

## Reporting bugs and requesting runners

Use the [issue forms](https://github.com/ScarecrowAU/testudo/issues/new/choose). For a bug, the Testudo version, runner version and OS matter most, plus the log if there is one. For a new runner, describe how you run it and whether it drives a browser.

## License

By contributing, you agree that your contributions are dual-licensed under the [MIT](LICENSE-MIT) and [Apache-2.0](LICENSE-APACHE) licenses, like the rest of Testudo.
