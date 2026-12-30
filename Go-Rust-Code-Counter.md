# Building a faster code counter

> Build two command-line tools from one counting specification. Start with a bounded pool of workers that each read and scan a whole file in chunks. Compare the same design first, then let each implementation optimize independently.

### What the experiment should settle

Which implementation returns correct counts fastest on the repositories we actually scan, at an acceptable memory cost? Measure the default full scan first. Report repeat scans, cold storage and compatibility with cloc separately. A cache hit answers a different question from a faster parser.

### The three decisions to make first

|Decision|Recommended starting point|Reason|
|---|---|---|
|Unit of work|One file per job|Strings and nested comments carry state across lines. Files are independent.|
|Concurrency|One producer, W workers, one final merge|Overlap reads and CPU work without sharing mutable counters.|
|Comparison|One manifest, rule set and fixture suite|A tool can appear faster simply by skipping more files.|

### How to interpret speed estimates

Withdraw the earlier 20× release target. Published runs show large gains are possible, but they do not isolate language, file selection or duplicate policy. Budget no guaranteed Rust advantage over Go. Use the first matched run to replace estimates with measured ranges.

### Reading guide

Pages 2–4 cover evidence, counting rules and data flow. Pages 5–6 specify Go and Rust. Pages 7–8 define correctness and performance tests. Page 9 sets the decision rule and implementation sequence. Page 10 links the source material.

> Status   •   Engineering proposal for local repository scans. Both prototypes and all new benchmark results are pending. Defaults and thresholds below are proposed experiment settings.

## What existing counters teach us

> The strongest reason to build both versions is that performance varies with workload. The best starting architecture comes from the work each file requires.

### What to borrow

cloc is a Perl program. Its documented flow filters candidates, identifies duplicates by size and content, detects languages, then applies comment filters to file contents. Its optional process pool gives us a second baseline. Preserve its useful audit trail of excluded files. [1]

Go’s scc exposes separate worker settings for walking, preparing jobs and processing files. This is worth testing if discovery starves the scanner. Begin with fewer stages so a bottleneck is easier to locate. Rust’s tokei explicitly handles nested comments and comment markers in strings. Make both cases mandatory fixtures. [2, 3]

### Published timings from the tcount project [4]

|Repository|cloc|scc · Go|tokei · Rust|
|---|---|---|---|
|tcount|1,218 ms|13.0 ms|7.2 ms|
|Redis|1,331 ms|49.9 ms|79.9 ms|
|CPython|12,467 ms|256.7 ms|512.2 ms|

On Redis, the ratios to cloc are 26.7× for scc and 16.7× for tokei. On the smallest timed run, tokei finished 5.8 ms ahead of scc. The study reports tool runtimes. It does not establish identical per-file counts, cache state or feature settings for our proposed comparison.

### Estimate from the bottleneck

If 70% of elapsed time scales perfectly with workers, eight workers give 1 / (0.30 + 0.70 / 8) = 2.58× over one worker. If 90% scales, the same calculation gives 4.71×. These examples assume no new overhead or disk saturation. Neither estimates a gain over Perl.

Measure each binary at W=1 before introducing concurrency. Then report both the gain over its own serial version and the gain over each external baseline.

## Define a line before optimizing it

> Publish a versioned profile called core-v1. Every eligible physical line belongs to exactly one category. Track selection decisions separately from line counts.

### Input and selection

Use root-relative paths, slash separators and exact case. Accept regular files only. Skip symlinks, devices and .git directories. Do not follow directory links. Include generated and vendored files unless a named filter says otherwise. Count each eligible path once in core-v1. Offer Git-tracked selection explicitly with git ls-files -z, reading current working-tree bytes. [5]

Start with .go, .rs, .py and .c. Resolve extensionless scripts only for an agreed list of Python shebangs. Reject ambiguous extensions such as .h until a rule exists. Strip one UTF-8 BOM at byte zero. Treat a NUL in the first 8 KiB as binary. Skip UTF-16 BOMs with an encoding reason. Otherwise scan raw bytes, including invalid UTF-8.

### Classification in priority order

|Rule|Exact behavior|
|---|---|
|Physical line|LF ends a line. Remove one preceding CR. Count a final nonempty unterminated segment once. Empty input has zero lines.|
|Blank|Only space, tab, CR, vertical tab or form feed remains. This wins even within a multiline literal or comment.|
|Code|Any non-whitespace source outside a comment, including string content or delimiters. Inline comments do not add another line.|
|Comment|All other nonblank lines, including comment delimiters alone and comment-only shebangs in Python.|

### Boundaries of compatibility

For example, count Python docstrings as code. Support Go backticks, Rust raw strings and nested block comments, Python triple quotes and C quoted strings. Specify escapes per language. Flag unsupported constructs such as C line splicing and complex f-string expressions in the coverage report. Treat unterminated literals as extending to the language-defined boundary and emit a diagnostic.

A separate cloc comparison profile must pin its version, duplicate policy, language mappings and options. Record every intentional divergence. A complete drop-in replacement would also need archive, diff and reporting behavior beyond this first release.

## Follow one file through the system

> Move paths through the queue. Keep bytes and lexical state inside a worker. For a summary, merge a small set of counters once per worker.

|Stage|Contract|What to measure|
|---|---|---|
|1  Discover|Stream a manifest or walk one root. Assign a stable path identity. Record exclusion reasons.|Entries/s, time waiting for queue space|
|2  Dispatch|Queue at most 2W jobs. Each holds a path and optional metadata. Close after discovery.|Queue occupancy, idle time|
|3  Process|Open once, sniff the prefix, feed the same bytes to the scanner, then read 64 KiB chunks. Close promptly.|Bytes read, open failures, scan time|
|4  Reduce|Update a worker-local array indexed by language ID. Merge checked 64-bit totals after join.|Merge cost, row count|
|5  Report|Sort by language ID or normalized path. Keep timing outside canonical output.|Formatting time, output size|

### Keep the hot path small

Implement feed(bytes) and finish() with state for quote kind, escape, raw delimiter length, block depth, partial delimiters and current line flags. At each line ending classify and reset only line flags. Preserve lexical state where the grammar permits it. A single giant line must never require a giant allocation.

With 16 workers, read buffers consume 1 MiB. Runtime stacks, paths, output and maps add more. A bounded job count limits pending work. Per-file sorting and duplicate indexes can still grow with file count. For large reports, spill sorted runs and merge them or document the memory cost.

### Failure and cancellation

Use a private per-file result until the final read succeeds. Discard partial counts on failure. A changed size or timestamp during a verified scan triggers one retry, then an unstable-file error. Return 0 for success, 1 for incomplete results and 2 for invalid options. On cancellation stop discovery, unblock sends and join workers.

### Shared CLI and output

```sh
counter scan --manifest files.nul --profile core-v1 --workers 8 --json
```

Use --by-file for validation. Send diagnostics to stderr.

## Use goroutines with fixed ownership

> Start W long-lived goroutines. Give each a reusable byte slice, a scanner and a private totals array. The sender owns channel closure.

### Matched implementation

Use filepath.WalkDir for the first tree walker and a separate streaming manifest reader for controlled tests. Send small jobs through a buffered channel of capacity 2W. Start consumers before walking. Use a WaitGroup and one result slot per worker. Read those slots only after Wait returns. [6]

```go
jobs := make(chan Job, 2*w)
for i := 0; i < w; i++ {
    wg.Add(1)
    go func(id int) {
        defer wg.Done()
        totals[id] = consume(ctx, jobs, make([]byte, 64<<10))
    }(i)
}
err := produce(ctx, jobs)  // select on cancellation when sending
close(jobs)
wg.Wait()
return merge(totals, err)
```

### File reading and allocation

Use os.File.Read. Process n positive bytes before handling any accompanying error. Reset scanner state between files. Avoid converting each line into a string. The default bufio.Scanner token limit is 64 KiB, so an unchecked line scanner can lose data on minified sources. [7]

Pass a compact immutable rule table to each worker. Keep the totals in local variables until exit. A pool of reusable objects adds little when each worker already owns a fixed buffer. Reduce allocation rate before changing GC settings. [8]

### Go-specific experiments

Run go test -bench . -benchmem on the scanner and inspect CPU and allocation profiles with pprof. Try bytes.IndexByte to jump to LF inside line comments. Batch tiny paths only if channel operations appear in profiles. Vary worker count separately from GOMAXPROCS. Test shutdown and cancellation with go test -race outside timing runs.

## Start with threads, then test Rayon

> Use scoped threads and a bounded multi-consumer queue for the matched run. Give Rayon its own experiment so the comparison reveals what work stealing changes.

### Matched implementation

Use std::thread::scope and crossbeam_channel::bounded(2 * w). Clone the receiver for each worker. Move the only sender into the producer so every return path drops it. Drop the coordinator’s extra receiver after spawning. Each join returns local totals or a failure. [9]

```rust
let (tx, rx) = bounded(2 * w);
thread::scope(|scope| {
    let mut handles = Vec::new();
    for _ in 0..w {
        let jobs = rx.clone();
        handles.push(scope.spawn(move || consume(jobs, rules)));
    }
    drop(rx);
    let status = produce(tx, input);
    join_and_merge(handles, status)
})
```

Use a shared cancellation flag with timed sends or a selectable cancellation channel. Surface worker panics and read errors to the caller. In both language sketches, helpers own error reporting and cleanup. The snippets illustrate ownership rather than complete executables.

### Rust-specific experiments

Read into a reusable Vec<u8> and pass borrowed slices to feed. Retry interrupted reads. Use an enum for lexical states and a fixed array for language totals. Try memchr to skip to newline in line comments or memchr3 for quote, escape and newline in appropriate string states. Keep a scalar reference for differential tests. [10]

On an in-memory manifest, compare a fixed-size Rayon pool using par_iter, fold and reduce. Record manifest memory and parsing time separately. For many tiny files, compare small batches. Keep one CPU pool active at a time. [11]

### Where async fits

Tokio normally sends ordinary filesystem operations to blocking threads. Start with synchronous reads. Revisit async when network fetches dominate, and hand CPU-heavy scanning to a bounded worker pool. [12]

## Catch fast but incorrect results

> Keep one shared fixture directory. Each case contains input bytes, path, profile version, expected per-line labels and any expected diagnostic. Review the labels by hand before either scanner uses them.

### Minimum acceptance cases

|Input description|Physical|Code|Comment|Blank|
|---|---|---|---|---|
|Empty .go file|0|0|0|0|
|C block with opener, empty line, closer|3|0|2|1|
|Go URL string with trailing // note on one line|1|1|0|0|
|Rust /* outer /* inner */ tail */ then LF and x|2|1|1|0|
|Python triple-quoted docstring on two lines|2|2|0|0|
|Go tab then CRLF then // end without LF|2|0|1|1|

### Three checks before timing

1. Scan each fixture whole, byte by byte, and split at every possible byte boundary. Fuzz chunk sizes and contents with reproducible seeds. Include CRLF, escaped quotes, split comment delimiters, Rust lifetimes, a 16 MiB line and an EOF inside a comment.

2. Assert physical = blank + comment + code. Compare canonical per-file rows from Go and Rust at W=1 and W=8, with shuffled manifest order. Compare against hand labels too. Two implementations can share the same bug.

3. Inject permissions errors, short reads, duplicate paths, deletion, a full queue on cancellation and a failed producer. Verify exit codes, closure of descriptors and no partial totals. Explain all disagreements with cloc on a sampled real corpus.

### Two optional features that can change the winner

Deduplication requires a deterministic representative. Group by size, hash candidates during scanning, verify equal bytes on a digest match and keep the lexically first eligible path. Resolve before summing. Test identical bytes under different extensions. Report index memory and rereads.

For incremental mode, key cached counts by content identity, language and rule version. Track renames and deletions. A metadata-only hit can be stale. Label it as a fast mode. A strict content check rereads bytes unless an immutable blob ID is available. Never use an index ID as proof of clean working-tree bytes.

## Run a fair head-to-head test

> Freeze the corpus and the protocol before tuning. Keep separate results for parsing, file processing and the complete CLI.

### Three timed boundaries

|Test|Included work|Question|
|---|---|---|
|Scanner|Preloaded bytes, repeated feed and finish, consume checksum|Which scanner uses less CPU per byte?|
|Manifest|Same ordered NUL-delimited paths, open, read, count and summarize|How well do workers scale with identical input?|
|Full CLI|Startup, traversal, filtering, scanning, merge and stable JSON to a sink|Which tool finishes a user task sooner?|

### Freeze inputs and builds

Pin Go, Rust and CPython source snapshots by commit. Restrict the primary manifest to supported files. Add synthetic sets of 100,000 small files, 16 large multiline files and a skewed mix. Publish the generator seed, ordered path digest, total files and bytes, and per-language distribution. Hold one real repository back for final validation.

Use go build and cargo build --release. Record compiler versions, build flags, CPU model and quota, RAM, OS, filesystem, storage, power mode and source revisions. Disable application caching, deduplication and optional complexity analysis for both primary builds. Verify rows outside timed runs. Use identical input mounts and output sinks.

### Execution protocol

Fix the CPU allowance at P. Sweep W=1, 2, 4, 8, P and 2P, removing duplicates and recording any caps. Hold Go’s GOMAXPROCS at P. Match queue and chunk sizes. Use three warmups and 20 paired runs per final cell. Randomize Go-first or Rust-first within each pair. Keep the warm page cache separate from application cache hits.

Use hyperfine for quick sweeps and JSON exports. For final paired timing, use a small harness with a monotonic clock and freshly launched processes. For cold runs reset an isolated VM to an equivalent uncached state before each binary. Otherwise label the cache state uncontrolled. [13]

Run cloc default, cloc --processes=P where available, scc -c and tokei as context. Publish their actual file sets and flags. Only claim equivalent-work speedups when filtering and counts agree.

## Choose a winner without guessing

> Require zero unexplained differences on supported inputs. Disqualify missing files, silent failures and unstable counts. Publish ties when evidence is inconclusive.

### Round A and round B

A   •   Hold the worker count, CPU quota, manifest, rules, queue and buffer size fixed. Compare serial and parallel versions. If one loses, use stage timings to identify the cause. A CPU profile alone misses time waiting for disk.

B   •   Give each implementation the same tuning budget. Try one optimization at a time. Tune on development corpora and freeze a single default configuration per binary before the held-out test. Keep separate reports for warm full scans, cold scans and incremental runs.

### Score the default full scan

For each paired trial compute Go elapsed / Rust elapsed. Above 1 favors Rust. Take the median ratio per repository, then the equal-weight geometric mean across real repositories. Bootstrap paired trials within each repository 10,000 times for a 95% interval. This measures run variability for this corpus. Report individual repositories alongside the aggregate.

Under the proposed decision rule, choose Rust when the entire interval exceeds 1.10, or Go when it falls below 1/1.10. Require both to meet a memory budget agreed before testing. If the result is close, prefer lower peak memory and simpler maintenance. If the interval is wide, gather more data.

### Record enough to reproduce the result

|Record|Fields|
|---|---|
|Identity|Binary commit, toolchain, corpus digest, profile, host, round|
|Trial|Pair ID, run order, cache state, workers, queue, buffer, exit code|
|Outcome|Wall ms, CPU ms, peak RSS, files, bytes, errors, counts digest|
|Summary|Median, p95, files/s, MiB/s, T1 / TW, paired ratio and interval|

### Build sequence

First commit the specification, fixtures and manifest generator. Next ship both serial scanners and compare rows. Add the matched worker pools, then automate the run matrix. Profile, tune, validate on the held-out corpus and publish raw trials with the decision. Delay optional features until the baseline is reproducible.

## Sources and implementation notes

> Links below point to project documentation, author reports and published measurements. Pin exact revisions in the experiment record because online documentation changes.

### Existing tools and evidence

1. [cloc · algorithm, uniqueness and process options](https://github.com/AlDanial/cloc#how-it-works)

2. [scc · worker controls and author benchmarks](https://github.com/boyter/scc)

3. [tokei · language handling and accuracy claims](https://github.com/XAMPPRocky/tokei)

4. [tcount · external timing table for cloc, scc and tokei](https://github.com/RRethy/tcount#performance)

5. [Git · tracked paths and NUL-delimited output](https://git-scm.com/docs/git-ls-files)

### Go runtime and I/O

6. [Go · bounded parallelism and cancellation](https://go.dev/blog/pipelines)

7. [Go · buffered input and the scanner token limit](https://pkg.go.dev/bufio#MaxScanTokenSize)

8. [Go · garbage collection costs and allocation rate](https://go.dev/doc/gc-guide)

### Rust runtime and benchmarking

9. [Crossbeam · bounded multi-consumer channels](https://docs.rs/crossbeam-channel/latest/crossbeam_channel/)

10. [memchr · optimized byte searches](https://docs.rs/memchr/latest/memchr/)

11. [Rayon · parallel iterators and thread pools](https://docs.rs/rayon/latest/rayon/)

12. [Tokio · filesystem implementation and blocking work](https://docs.rs/tokio/latest/tokio/fs/)

13. [Hyperfine · warmups, preparation and exported results](https://github.com/sharkdp/hyperfine)
