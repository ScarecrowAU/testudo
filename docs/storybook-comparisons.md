# Storybook image comparisons

Supported setup: Storybook 10.6 with addon-vitest, Vitest 4.1 and Chromium
through `@vitest/browser-playwright`. The Testudo reporter adds a temporary
setup module in Vite's cache. This integration relies on addon-vitest assigning
the composed story to the Vitest context before calling `run`.

For each opted-in story, compare the rendered state against a designer-supplied
image, an earlier render of the same story, or both. Require identical dimensions
and default to an exact pixel match. Each source can independently ignore likely
anti-aliasing, tolerate small colour shifts and allow a percentage of remaining
differences.
The same verdict appears in the desktop app, History and the CLI.

## Configure a story

Export a design frame from Figma, Doop or another tool as a 1× sRGB PNG.
For example, save a 320 × 80 frame as `designs/button-primary.png`. Include
the intended padding and background. Choose either configuration below.

**In a story** (Storybook CSF):

```ts
export const Primary = {
  parameters: {
    testudo: { reference: 'designs/button-primary.png' },
  },
};
```

**In `.testudo/config.json`** (no story edits):

```json
{
  "rules": [
    {
      "path": "packages/ui",
      "runner": "vitest",
      "storybook": {
        "references": {
          "components-button--primary": "designs/button-primary.png"
        }
      }
    }
  ]
}
```

- Use the canonical Storybook ID within the suite. Show it and the resolved
  reference path in the result so a user can diagnose an incorrect mapping.
- Both forms resolve paths from the directory containing `.testudo`, or the
  suite directory when there is no config. Accept only local files within
  that root, including after resolving symlinks.
- Merge reference maps by ID in existing rule order (global, then matching
  local rules). An explicit project mapping overrides the story parameter.
  Reload on run and rerun. Never overwrite a reference during a run.
- Unconfigured stories run normally. A missing or unreadable configured image
  is an error. Report unmatched IDs as errors on complete suite runs; a filtered
  run only checks selected stories. A skipped story stays skipped.

## Compare with previous runs

**Review on demand.** In Live or History, open a captured story and choose
**Compare against → Previous run**. Default to the most recent earlier capture.
Each local report includes up to 20 earlier renders, newest first, with
timestamp, run ID, outcome and dimensions. This bounds the number of
exploratory masks generated when opening the report.
Selecting an earlier run from History as the story under review lets users
compare two past runs. Always use the earlier story's actual render, even if
that run also had a design reference.

**Automated checks.** Set `parameters.testudo.compareToPrevious` to `true` or
use a project rule like this to enable regression checks without a design PNG:

```json
{
  "rules": [{
    "runner": "vitest",
    "storybook": {
      "compareToPrevious": { "components-button--primary": true }
    }
  }]
}
```

Apply the same per-ID precedence as `references`; explicit `false` disables
the history check. With no design, use the configured story viewport or the
runner's viewport at scale 1. With both sources enabled, capture once and
report two independent results. Either comparison can fail the run.

- Match project, suite, runner project, canonical story ID, browser, viewport
  and device scale. Freeze the baseline at run start across all retries.
  Use the final attempt of the latest matching story that passed in a completed
  run before this run started. Failed renders remain available for manual review.
- On first use, show **No baseline** and save the first successful recorded
  render for next time. No pixel verdict is issued. If recording is disabled
  and there is no baseline, report an error explaining how to seed one.
  An expired baseline is an error; never silently substitute another run.
- Store the selected baseline run ID and a snapshot of its pixels with the
  comparison. Print the source and run ID in CLI output. History must reopen
  the original pair even after later runs or removal of the source run.
  Older recordings with only JPEG frames are ineligible for exact comparison.

## Pixel tolerance

To allow small rendering differences against a design while keeping regression
checks exact, set this in `parameters.testudo` or a project's `rules[].storybook`:

```json
{
  "comparison": {
    "design": {
      "ignoreAntialiasing": true,
      "colourThreshold": 0.02,
      "maxDiffPercent": 0.1
    },
    "previous": {
      "ignoreAntialiasing": false,
      "colourThreshold": 0,
      "maxDiffPercent": 0
    }
  }
}
```

Both sources default to the strict `previous` settings above. The design values
illustrate a starting point for calibration. Resolve each field independently:
apply matching project defaults in rule order, then explicit story overrides,
including `false` and zero. Settings alone never enable a comparison.

| Setting | Valid values | Effect |
| --- | --- | --- |
| `ignoreAntialiasing` | Boolean | Exclude pixels classified as likely edge smoothing. |
| `colourThreshold` | 0–1 inclusive | Maximum perceptual distance allowed per pixel. Zero disables this filter. |
| `maxDiffPercent` | 0–100 inclusive | Percentage of the entire image allowed to differ after filtering. |

Reject non-finite numbers, out-of-range values and incorrect types. A colour
threshold of `0.02` describes colour distance; `maxDiffPercent: 0.1` allows one
counted pixel per thousand.

### Classify each changed pixel once

1. Compare decoded sRGB RGBA8 samples exactly. If the images are identical,
   pass immediately. Every differing coordinate contributes to the raw count.
2. When enabled, check for likely anti-aliasing using the
   [Pixelmatch intensity-slope detector](https://github.com/mapbox/pixelmatch/blob/main/index.js).
   Inspect the eight neighbours in both directions, looking for an intermediate
   brightness along an edge with nearby uniform regions in both images. Classify
   matches as **Ignored anti-aliasing**. This heuristic can mistake a thin stroke
   or a small shift for smoothing, so keep these pixels available for inspection.
3. For remaining differences with a positive `colourThreshold`, measure
   perceptual distance using OKLab HyAB (`|ΔL| + √(Δa² + Δb²)`, black to white
   = 1). For transparency, composite each pixel over black and white in linear
   sRGB and use the larger distance. Classify distances at or below the threshold
   as **Ignored colour variance**.
4. Mark everything else **Counted differences**. For equal dimensions, pass
   when `100 × counted ≤ maxDiffPercent × total`. Use decimal arithmetic for
   the percentage limit and round only for display. Never filter unmatched
   edges or relax the dimension or capture stability checks.

Show the breakdown in the viewer and CLI, including when every difference is
ignored. For example, **Pass (within tolerance)**:

| Measure | Pixels |
| --- | ---: |
| Total | 1,440,000 |
| Raw differences | 4,832 |
| Ignored anti-aliasing | 4,201 |
| Ignored colour variance | 512 |
| Counted differences | 119 (0.0083% of total; limit 0.1%) |

Save both resolved policies, the comparator version and category counts with
the attempt. History must reproduce the original classifications after settings
change. Retain the category map if its comparator version cannot be replayed.

## Capture and verdict

First target: Storybook addon-vitest with Chromium. Capture the isolated story
canvas without Storybook controls. Default to a viewport matching the reference
dimensions in CSS pixels at device scale 1. Allow an explicit viewport for
responsive layouts with `parameters.testudo.viewport: { width: 320, height: 80 }`.
The comparison canvas is limited to 32 megapixels. Never resize a captured
image to force a match.

Wait for render, decorators, loaders and `play` to finish, then wait for fonts
and images to load. Disable transitions, animations and the caret for capture.
Require two successive identical lossless captures on separate animation frames
within a bounded timeout. Report instability as an error. Document the browser,
font set and OS used, since even antialiasing differences fail an exact check.

| Condition | Comparison | What the user sees |
| --- | --- | --- |
| Same dimensions and identical RGBA8 values in sRGB | Pass | 0 pixels changed |
| Same size, raw differences present, counted percentage at or below limit | Pass (within tolerance) | Breakdown, limit and masks |
| Same size, counted percentage above limit | Fail | Breakdown, limit and masks |
| Different dimensions | Fail | Both sizes and mask including unmatched edges |
| Invalid reference, capture failure or timeout | Error | Story ID, cause and corrective action |

Compare decoded samples; PNG compression and unrelated metadata do not affect
the result. Count each changed coordinate once. For unequal sizes, align top
left and count coordinates present in only one image as changed. Divide by the
number of coordinates covered by either image. Show missing areas as checkerboard.

An assertion failure remains a failure even if the pixels match. Preserve the
runner's original diagnostics. A failed comparison or comparison error fails the Testudo
run and yields a nonzero CLI exit code, including with `--no-record`. Cancellation
stays interrupted. Show each attempt separately and use the final attempt for
the story verdict.

## Review a result

Click **Visual** on a story result in Live or History, or open a local HTML
file printed by `testudo-cli visuals <run-id>` in a browser. The page loads its
images from the recording directory. Keep the
story name, verdict, dimensions and changed count visible in all three modes.
Label the reference with its design filename or run ID and timestamp. Switching
sources recalculates the count, mask and pass/fail for that pair in every mode.
Keep exploratory results separate from the recorded verdict. Offer **Restore
original comparison** and preserve zoom, pan, slider position and mask settings.

| Mode | Interaction |
| --- | --- |
| Side by side (default) | Reference left, Story right. Zoom and pan together at the same scale. |
| Single | Switch between Reference and Story in place. Preserve the exact zoom and origin so edges stay aligned. |
| Slider | Stack both at the same origin. Drag a vertical divider horizontally, starting at 50%. Reveal Reference on the left and Story on the right. Arrow keys move it; Home and End reveal a full image. |

Use **Fit** and **1:1** in every mode. Scroll to zoom and drag to pan.
Preserve the viewed point when switching
modes. **Show differences** toggles a coloured overlay on changed coordinates
only. Apply it to both panes, the current single image, or once above the slider
composite. Keep the divider and labels legible above the mask.

**Show differences** starts on for failures. Provide three independent layers
in all modes, each with a visible count, visibility toggle, colour picker with
hex entry and 0–100% opacity control (default 50%).

| Layer | Initial visibility when overlay is on | Proposed colour |
| --- | --- | --- |
| Counted differences | Visible | Red `#FF0000` |
| Ignored anti-aliasing | Hidden | Yellow `#FFFF00` |
| Ignored colour variance | Hidden | Blue `#0080FF` |

Save preferences locally across modes and sources. The master toggle preserves
layer choices. With all layers visible the overlay covers every raw difference.
At 0% opacity the original pixels are visible; at 100% the chosen colour covers
them. Visibility and styling never change classification, counts or verdicts.

## Implementation sequence

1. **Prove capture and identity first.** Build an addon-vitest fixture with
   identical display names, concurrent stories, a delayed `play` and a retry.
   Verify a browser-side hook can obtain the resolved parameters and story ID,
   set the viewport before render, and await capture before teardown. Join by
   run, test ID and attempt. If injection cannot guarantee this, evaluate a
   minimal preview integration before committing to a setup flow.
2. **Configuration and comparison.** Extend `RawRule` in
   `crates/core/src/project_config.rs` and regenerate the config schema. Add a
   pure Rust comparator returning dimensions, category counts and a map of
   unchanged, counted, ignored anti-aliasing and ignored colour pixels. Calibrate
   with paired design and browser renders of text, curves and translucent icons.
3. **Results and storage.** Extend the JS transport and Rust protocol together.
   Send lossless PNGs separately from the scaled JPEG recording stream. Resolve
   the comparison before publishing the final result. Store both original images
   and versioned result metadata with the recorded attempt. Regenerate masks on demand
   off the UI thread. Apply recording retention and cleanup; if images expire,
   keep the verdict and label them unavailable. History must survive edits to
   the source PNG. Index lossless renders by story identity and capture settings
   for both the run picker and automatic baseline lookup.
4. **Viewer and CLI.** Add the three modes to the story result, independent of
   recording playback. Print the story ID and category breakdown or error in CLI
   output. Check keyboard operation and capture screenshots of each mode.

## Acceptance checks

- Two encodings of the same 320 × 80 pixels pass. Changing one red sample by
  one unit fails by default with exactly 1 of 25,600 pixels highlighted in every mode.
- At 0.1% design tolerance, 25 changed pixels out of 25,600 pass and 26 fail.
  Exactly 10 of 10,000 pass. With strict history settings, the same 10 differences fail
  against a previous run. Check the mask on both outcomes and reopen History
  after changing the project limit. Verify story overrides and invalid values.
- Compare a smoothed glyph edge with both filters enabled. A pixel qualifying
  for both counts only under anti-aliasing. Swap the images and expect the same
  classification. Include a shifted solid border and a changed fill as controls:
  anti-aliasing detection alone must leave counted differences for both.
- Check colour distances below, exactly at and above the limit. Cover transparent
  pixels and alpha-only changes. With both filters off, every changed RGBA8
  sample counts. With all changes ignored, show Pass (within tolerance).
- In each view, verify the three disjoint masks sum to the raw count, including
  after switching sources and reopening History with new project settings.
- A 321 × 80 capture against that reference, otherwise identical, fails with
  80 highlighted pixels along the right edge.
- Switching modes, moving the divider to either end, toggling the mask and
  changing its colour or opacity leave the verdict and source images intact.
- Run each configuration example, then use both with conflicting paths and
  verify the project choice. Delete its PNG and verify a visible error and
  nonzero exit. An unrelated story still runs.
- Run parallel stories and a retry, reopen History after replacing the reference,
  and verify each attempt shows the original pair. Repeat without recording and
  verify the same verdict with no persisted images.

- Record A without a design, then run identical B and one-pixel-changed C.
  Expect No baseline, Pass, Fail. Repeat C and verify B remains the automatic
  baseline. Compare the two changed renders manually: the pair passes and both
  recorded failures remain intact. Verify all three modes and the mask.
- Match the design while differing from the prior passing run. Verify separate
  results, a failed run and nonzero CLI exit. Exclude concurrent runs and other
  suites with the same story ID. Verify expired and JPEG-only captures are
  labelled unavailable.

## Scope to confirm

The MVP includes both pixel filters and the three mask layers. Future work
could add structural similarity (SSIM) and edge comparisons, then map design
layers to DOM elements to explain differences in geometry, spacing, typography
and computed styles. Keep those diagnostics separate from the pixel verdict
until their accuracy and matching rules have been validated.

The first version assumes local PNG exports or retained renders, a full frame and the final
story state. Decide whether component-only crops, multiple named states or a
Playwright-driven Storybook suite are needed at launch. Direct Figma or Doop
sync and automatic replacement of design files are outside this draft.
