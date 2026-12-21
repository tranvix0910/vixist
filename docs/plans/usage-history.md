# Plan: disk usage history on the Overview

Status: done in M8 (#61 to #68). Feature #4 from the feature list ("Biểu đồ lịch sử dung lượng").

## Goal

Show how the space used by dev tools changes over time, right on the Overview, in a pixel
(dot-matrix) style. A user should see at a glance:

- how much space their tools use now, and whether it is growing,
- which tools take the space,
- how much Vixist has freed, and when.

## What the user sees

The Overview keeps its header and the Largest items list. The hero card and the four stat
cards are replaced by one slim summary row and two pixel panels:

```
┌ Overview ─────────────────────────────────────────────────────── [Scan] ┐
│ 295 GB used · 3,781 items · 8 tools        Reclaimable 240 GB [Clean…]  │  summary row
├──────────────────────────────────────────┬──────────────────────────────┤
│ Disk usage over time   [7d 30d 90d 1y]   │ Space by tool                │
│ ▁▂▂▃▃▄▄▅▅▆▆▆▅▃▃▄▅▆▇▇█   pixel columns    │   ▞▀▀▚   Python  101 GB 34%  │
│ ■ freed markers under the axis           │  ▌295 ▐  npm      53 GB 18%  │
│ Now · Peak · Change · Freed · Scans      │   ▚▄▄▞   ...                 │
│                                          │ Projects · Caches · Global   │
├──────────────────────────────────────────┴──────────────────────────────┤
│ Largest items                                                           │
└─────────────────────────────────────────────────────────────────────────┘
```

- **Disk usage over time** (left, about 3/5 of the width): one pixel column per time bucket.
  A range picker switches between 7 days, 30 days, 90 days and 1 year. A mode toggle switches
  between two views:
  - **Usage:** column height is the total size, stacked by type (Projects, Caches, Global).
    Columns start at zero.
  - **Change:** how much each bucket grew (accent, above the axis) or shrank (success color,
    below the axis). This is the spiky view from the reference, and it makes build bursts and
    cleans stand out even when the total barely moves.
  Hovering a column shows a tooltip with the date, total and per-type sizes, or the change. Small green
  pixel markers under the axis show when Vixist cleaned, and the tooltip on a marker says how
  much it freed. The footer row shows Now, Peak, Change in range, Freed by Vixist and Scans.
- **Space by tool** (right, about 2/5): a pixel donut of the top 7 tools plus Other, with the
  total in the center. The legend lists name, size and percent in a monospace font. Hovering a
  slice highlights its legend row and the other way round. Clicking a slice or row opens
  Global and caches (or Projects) filtered to that tool. The footer row shows Projects, Caches
  and Global sizes, so the three old stat cards are no longer needed.
- The **Reclaimable** action moves into the summary row and keeps its behavior: one click
  selects every Safe item and opens the clean dialog.

## Visual language

The look is taken from the reference: square cells on a fixed grid, brighter at the top,
dithered toward the base, with monospace labels. It is built on the app's own tokens so it
fits the rest of the UI in light and dark mode.

| Element | Spec |
| --- | --- |
| Cell | 3 × 3 CSS px with a 1 px gap, snapped to device pixels so it stays sharp on Retina and on 125 % / 150 % Windows scaling. |
| Shade | Four steps of the series color mixed with the panel background: 100 %, 72 %, 48 %, 28 %. The top 2 cells of a column are always 100 %. |
| Dither | 4 × 4 Bayer matrix. Density goes from 100 % at the top of a column to about 45 % at the base, so columns look solid at the top and dotted lower down, like the reference. |
| Hover | The hovered column switches to full density and a brighter shade. A 1 px dashed crosshair runs to the axis. |
| Grid | Dashed horizontal guides at nice byte values (0, 100 GB, 200 GB…), in the separator color. No vertical gridlines. |
| Average | Dashed reference line in the secondary ink color, labelled `avg 281 GB` at the right end. |
| Freed marker | A 3 × 3 cell in the success color, one row below the axis. |
| Donut | The same cell grid inside a ring (inner radius 62 %). Slices take provider colors from `providers.ts`. Shade goes from 100 % on the outer edge to 48 % on the inner edge, and the Bayer dither thins the inner edge. A one-cell gap separates slices. |
| Type | Axis ticks, legend, tooltip and footer labels use the monospace font (`ui-monospace`, `SF Mono`, `Cascadia Mono`) at 11–12 px. Large numbers use the existing tabular `.num` style. |
| Color | Usage mode: Projects `--accent`, Caches the amber used by pnpm, Global the Python blue, with a 1-cell gap between stacked parts. Change mode: growth `--accent`, shrink `--success`, with the axis as the zero line. Text stays in the text tokens, never in series colors. |
| Motion | On first render, columns fill from the bottom, left to right, in 400 ms. The donut fills clockwise. Both are off when `prefers-reduced-motion` is set. |

## Data model

A history needs data that survives rescans, so two new tables are added to the cache database.
They are created with `CREATE TABLE IF NOT EXISTS` after the schema migration, like
`operations`, so a schema rebuild (which drops `dirs` and `artifacts`) never deletes history.

```sql
CREATE TABLE IF NOT EXISTS usage_snapshots (
  taken_at INTEGER NOT NULL,      -- unix seconds, rounded down to the hour
  provider TEXT NOT NULL,
  scope    TEXT NOT NULL,         -- project | cache | global
  bytes    INTEGER NOT NULL,
  items    INTEGER NOT NULL,
  PRIMARY KEY (taken_at, provider, scope)
);
CREATE TABLE IF NOT EXISTS clean_log (
  at          INTEGER NOT NULL,   -- unix seconds
  items       INTEGER NOT NULL,
  files       INTEGER NOT NULL,
  freed_bytes INTEGER NOT NULL,
  permanent   INTEGER NOT NULL
);
```

Rules:

- **When to record:** after a project scan finishes, after the global listing finishes and
  after a clean. Each time, the totals are computed from what is in the cache (`load` plus
  `load_global`), grouped by provider and scope.
- **One snapshot per hour:** a new snapshot in the same hour replaces the old one.
- **Retention:** hourly rows are kept for 14 days. Older rows are reduced to the last snapshot
  of each day. Rows older than 2 years are deleted. This runs when a snapshot is written, so
  the table stays under about 1,000 rows × providers.
- **Buckets:** the query returns about 150–180 columns per range: 7d → 1 h, 30d → 4 h,
  90d → 12 h, 1y → 2 days. A bucket without a snapshot repeats the last known value
  (disk usage is a level, not a rate) and is drawn with half density so gaps are visible.
- **No backfill:** history starts on the first scan after the update. The empty state says so.

## Steps

Each step is one GitHub issue and one commit, as in TASK.md: #1 is [#61](https://github.com/tranvix0910/vixist/issues/61), and so on to #8, [#68](https://github.com/tranvix0910/vixist/issues/68).

### #1 Core: history tables and queries

- **Files:** `crates/core/src/cache.rs` (or a new `crates/core/src/history.rs` used by it).
- **Work:**
  - Create both tables after the migration.
  - `record_snapshot(now)`: compute the totals and upsert into the hour bucket.
  - `record_clean(report, now)`.
  - `usage_history(range, now) -> History`: buckets with carry-forward, plus the clean events
    in range and the stats (now, peak, change, freed, scans).
  - Retention runs inside `record_snapshot`.
- **Tests:** same-hour snapshots replace each other; retention keeps one row per day after 14
  days; carry-forward fills gaps; history survives a schema version bump; totals match
  `load()` + `load_global()`.
- **Estimate:** 1 h.

### #2 Record snapshots from the app and the CLI

- **Files:** `crates/app/src-tauri/src/commands.rs`, `crates/cli/src/main.rs`.
- **Work:**
  - Call `record_snapshot` after `store` in `start_scan`, after `store_global` in
    `list_global`, and after `execute_clean` (with `record_clean`).
  - Add the Tauri command `usage_history(range)` and emit `history://updated` after each
    record, so the chart refreshes without polling.
  - `vx scan`, `vx list --global` and `vx clean` record too, so CLI users build history as
    well.
- **Tests:** an app command test that a scan followed by `usage_history` returns one column
  with the right total.
- **Estimate:** 30 min.

### #3 Frontend data and mock

- **Files:** `crates/app/src/lib/api.ts`, `lib/store.svelte.ts`, `lib/mock.ts`.
- **Work:**
  - Add the `History` types and `usageHistory(range)`.
  - `store.history` loads on start and on `history://updated`.
  - The mock generates a deterministic year of history (slow growth, weekly build spikes, a few
    cleans with sudden drops), so the browser preview and README screenshots show a real
    looking chart. The mock data is marked as sample data.
- **Estimate:** 30 min.

### #4 Pixel renderer

- **Files:** new `crates/app/src/lib/pixel.ts` and `lib/pixel.test.ts`.
- **Work:** a small Canvas 2D module with no new dependency:
  - device-pixel grid setup with `ResizeObserver` and `devicePixelRatio`,
  - Bayer 4 × 4 dither and the four-step shade mix (colors read once from CSS variables),
  - `columns(ctx, data, opts)` for single and stacked columns,
  - `ring(ctx, slices, opts)` for the donut,
  - hit testing: column index from x, slice index from angle and radius.
- **Tests:** pure functions only (cell layout, dither mask, value → cell count, hit testing),
  run with the existing `node` test script.
- **Estimate:** 1 h.

### #5 `PixelHistory` component

- **Files:** new `crates/app/src/components/PixelHistory.svelte`.
- **Work:**
  - Header with title, one-line description and two segmented controls (range, Usage /
    Change), reusing the existing `.segmented` style. The chosen mode and range are saved in
    settings.
  - The canvas, y-axis ticks in bytes, x-axis dates in the user's locale, the average line,
    freed markers and the hover tooltip.
  - Footer stats: Now, Peak, Change (with + or −), Freed by Vixist, Scans.
  - Empty state for fewer than 2 snapshots: "History starts with your first scan. Check back
    tomorrow." with one column drawn.
  - Accessibility: the canvas has `role="img"` and an `aria-label` summary (for example "Disk
    usage over 30 days: from 251 GB to 295 GB, peak 301 GB"). A visually hidden table lists
    the values. Left and right arrow keys move the hover column when the chart has focus.
- **Estimate:** 1.5 h.

### #6 `PixelDonut` component

- **Files:** new `crates/app/src/components/PixelDonut.svelte`.
- **Work:**
  - Ring with the total in the center and a monospace legend (name, size, percent).
  - Two-way hover between slices and legend rows.
  - Click opens the right view filtered to that provider, using the existing filters.
  - Footer: Projects, Caches and Global sizes.
  - `role="img"` summary and a list for screen readers.
- **Estimate:** 1 h.

### #7 Overview layout

- **Files:** `crates/app/src/views/Overview.svelte`.
- **Work:**
  - Replace the hero card and the four stat cards with the summary row (total, items, tools,
    Reclaimable with its Clean button) and the two panels side by side.
  - Below 900 px window width, the panels stack.
  - Keep the scanning ring, the first-run Scan now call to action and the loading skeletons.
  - The stacked provider bar is removed, because the donut shows the same thing.
- **Estimate:** 45 min.

### #8 Polish and verification

- Check both color schemes in the browser preview and in the real app on macOS and Windows,
  including Windows display scaling at 125 % and 150 %.
- Check performance with a full year of history: first paint under 16 ms, smooth hover.
- Retake the README screenshots and add the new panels to the Features section.
- Tick the issues in TASK.md.
- **Estimate:** 45 min.

**Total:** about 7 hours of work, or 3 to 4 hours with steps #4 to #6 built in parallel
after #1 to #3.

## Out of scope

- Per-project history and exporting history. Export is covered by feature #9.
- History older than the first scan after the update.

## Risks and open questions

- **Flat Usage view:** total usage often changes little from day to day, so Usage columns can
  look like a wall. Columns still start at zero, because a cut baseline would exaggerate the
  change. The Change view and the Change stat in the footer show the movement instead.
- **Snapshots only reflect what was scanned:** if a user scans fewer folders one day, the
  total drops without anything being deleted. The tooltip shows the scan roots count, and a
  change of roots is marked on the axis.
- **Docker sizes** come from `docker system df` and are missing when Docker is not running.
  A missing provider in a snapshot is carried forward from the previous snapshot instead of
  being counted as 0.
