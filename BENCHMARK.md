# Floc benchmarks

Floc now ships only the Rust implementation. The default profile recognizes 400 language and format entries. Run `bin/floc --show-lang` to see the catalog. The [coverage check](tests/languages.py) found all 388 names and 998 distinct suffixes or filenames advertised by cloc 2.08. All 400 entries were detected in synthetic fixtures. This checks recognition, not exact agreement on comment syntax.

## Full catalog measured before v0.1.1

One four-worker Git scan of each working tree on the M4 Max. These are validation runs with uncontrolled filesystem caches. Use the raw reports for per-language totals.

| Repository | Tracked paths | Counted files | Languages and formats seen | Code lines | Seconds | Peak MiB |
|---|---:|---:|---:|---:|---:|---:|
| [Unreal Engine](benchmarks/UnrealEngine-all.json) | 228,131 | 224,108 | 54 | 50,573,676 | 46.271 | 92.03 |
| [Linux](benchmarks/linux-all.json) | 98,139 | 92,433 | 50 | 33,877,938 | 8.989 | 33.17 |

Neither scan reported read errors. Unreal Engine included 108,195 C/C++ headers and 53,676 C++ files. Linux included 7,300 device tree files. The lexer emitted 153 diagnostic lines on Unreal Engine and 147 on Linux. Complex literals and comments can affect classifications. The `core-v1` per-file hashes still matched the original measurements on both repositories.

The stripped macOS arm64 executable used for these measurements is 617,664 bytes. The single-binary archive is 272,638 bytes. The executable SHA-256 is `732324759d25847a830ac92b886423d1982465db30945b9586b0851f719564f3`.

**All remaining results below are historical.** The [Rust versus cloc comparison](#rust-versus-cloc-208) uses the original four-language `core-v1` inputs. Those timings do not measure the new default.

## Historical implementation selection

The original Go implementation took about 3.4% less time across two Git workloads. The gap was below the 10% decision threshold. Rust had the smaller archive and used less memory in manifest probes. The Go source and build were retired. Historical data is retained for comparison.

## Full Git scans

Each time is the median of 20 measured runs. The p95 is the 19th sorted value. CPU is median user plus system time across threads. RSS is the largest reported peak among the 20 runs.

| Repository | Build | Wall ms ↓ | p95 ms | CPU ms | Peak RSS MiB | Files/s | MiB/s |
|---|---|---:|---:|---:|---:|---:|---:|
| Unreal Engine | Go | 950.7 | 973.3 | 3,540.7 | 92.1 | 11,120 | 260.0 |
| Unreal Engine | Rust | 959.4 | 975.8 | 3,655.1 | 92.2 | 11,018 | 257.6 |
| Linux | Go | 1,838.6 | 1,961.8 | 7,243.1 | 33.3 | 21,298 | 401.1 |
| Linux | Rust | 1,958.3 | 1,987.1 | 7,917.0 | 33.3 | 19,996 | 376.6 |

```mermaid
xychart-beta
    title "Median full scan in milliseconds — lower is faster"
    x-axis ["Unreal Go", "Unreal Rust", "Linux Go", "Linux Rust"]
    y-axis "ms" 0 --> 2100
    bar [951, 959, 1839, 1958]
```

For each trial, divide Go wall time by Rust wall time. The median paired ratios were 0.9952 for Unreal Engine and 0.9374 for Linux. Their equal-weight geometric mean was **0.9659**. Resampling pairs within each repository 10,000 times gave a 95% interval of **0.9550–0.9857**. The interval favors Go but stays inside the decision band of 0.9091–1.1000. This measures trial variation on this host. It cannot predict another machine or workload.

## Scope and correctness

| Working tree | Tracked paths | Counted files | Source bytes | Code | Comment | Blank |
|---|---:|---:|---:|---:|---:|---:|
| Unreal Engine | 228,131 | 10,571 | 259,164,781 | 4,413,466 | 550,304 | 762,816 |
| Linux | 98,139 | 39,160 | 773,345,654 | 20,652,126 | 3,120,335 | 3,985,670 |

The Unreal result covers 5,206 C and 5,365 Python files. It excludes C++, headers and other unsupported paths. Linux includes 38,072 C, 485 Python and 603 Rust files. Neither tree contributed Go files. Go syntax is covered by fixtures. Do not extrapolate these timings to a Go-heavy repository.

- Unreal Engine skipped 217,554 unsupported paths and 6 binary files. Linux skipped 58,957 unsupported paths, 21 nonregular files and 1 binary file. There were no file errors.
- Both counters agreed on every sorted per-file row with one and eight workers. Each timed summary matched its reference. Agreement cannot rule out common lexer errors. Some C sources use line splicing, which can trigger unterminated-string diagnostics.
- The [shared fixtures](tests/contract.py) check independently labelled lines, Git selection, duplicate paths, unsafe manifests and skipped files. The language tests also check chunk boundaries and long lines.

### Wider validation

The workspace check preflighted **56 direct Git repositories** under the requested Github directory. Both binaries produced matching summaries in all 56 repositories, including Unreal Engine. They selected 525,773 tracked paths and counted 75,322 files. Two plain directories and one standalone file were outside Git selection. These checks are excluded from the timing score.

An initial discrepancy in rt-thread involved 14 binary dotfiles such as `.rtmenus`. Both versions now classify those paths as unsupported before binary detection. The shared regression fixture covers that distinction.

A separate spot check used cloc 2.08 with `--by-file --skip-uniqueness --json` on Unreal's CMakeCCompilerABI.c and `_pyrepl/__init__.py`, plus Linux's arch/alpha/kernel/asm-offsets.c, drivers/gpu/drm/nova/gem.rs and Documentation/networking/device_drivers/atm/cxacru-cf.py. All 181 physical lines matched. The first four files also matched by category. The Python script starts with a shebang. cloc counts that line as code and core-v1 counts it as a comment. A single-line shebang fixture reproduced this difference.

## Rust versus cloc 2.08

### Same nonempty source files

The primary comparison uses exactly the same paths and physical line counts. Both commands produced per-file JSON. Rust used four worker threads and cloc used four processes. Each time is the median of three sequential pairs, alternating which tool ran first. The ratio divides the cloc median by the Rust median.

| Repository | Files | Rust s | cloc s | cloc / Rust | Rust peak MiB | cloc peak MiB |
|---|---:|---:|---:|---:|---:|---:|
| Unreal Engine | 10,488 | 0.938 | 4.658 | 4.97× | 5.97 | 291.81 |
| Linux | 39,152 | 1.946 | 14.986 | 7.70× | 14.12 | 112.16 |

RSS is the largest OS-reported high-water mark among the three runs for each tool. It does not sum the memory of four concurrent cloc processes. Trials used native macOS with an uncontrolled warm cache. No container limit applied to cloc.

```mermaid
xychart-beta
    title "Median time for matching files in milliseconds"
    x-axis ["Unreal Rust", "Unreal cloc", "Linux Rust", "Linux cloc"]
    y-axis "ms" 0 --> 16000
    bar [938, 4658, 1946, 14986]
```

The same files can yield different category totals. Counting Python docstrings as code reduced the number of files with different categories from 4,382 to 863 on Unreal Engine and from 651 to 504 on Linux. On Unreal Engine, 800 Python and 63 C files still differed. Linux had 295 Python, 207 C and 2 Rust files with differences. The exact causes of all remaining differences have not been established.

| Repository | Physical lines, both | Rust code | cloc code | Rust minus cloc |
|---|---:|---:|---:|---:|
| Unreal Engine | 5,726,586 | 4,413,466 | 4,409,972 | +3,494 |
| Linux | 27,758,131 | 20,652,126 | 20,651,884 | +242 |

### What the default Git commands cover

Single observations on the same working trees. These measure different workloads. Rust selected the core-v1 languages. cloc included many more languages, such as C++ and headers, and applied its default duplicate checks. The Unreal Engine worktree was on external ExFAT. The Linux worktree was on external APFS. The Git runs do not establish an equivalent-work speedup.

| Repository | Rust files | Rust seconds | Rust peak MiB | cloc files | cloc seconds | cloc peak MiB |
|---|---:|---:|---:|---:|---:|---:|
| Unreal Engine | 10,571 | 0.917 | 91.97 | 190,134 | 585.722 | 839.19 |
| Linux | 39,160 | 5.302 | 33.23 | 84,776 | 81.695 | 438.58 |

### Reproduce the comparison

Run from the Floc checkout after building. The [comparison script](benchmarks/cloc_compare.py) checks the tracked paths and Rust counts against the recorded snapshots. The first command includes the full Git scans and can take several minutes.

```sh
python3 benchmarks/cloc_compare.py /path/to/UnrealEngine /path/to/linux
python3 benchmarks/cloc_compare.py --aligned /path/to/UnrealEngine /path/to/linux
```

- Git runs use `floc --profile core-v1 --workers 4 --json` and `cloc --vcs=git --json .` inside each repository.
- The script writes the same ordered paths with NUL separators for Rust and newline separators for cloc. List generation and output validation are outside the timer. Both tools use `--by-file --json`. cloc uses `--skip-uniqueness` so identical files at separate paths count independently.
- In the first list pass, cloc omitted 83 empty files on Unreal Engine and 8 on Linux. With cloc's standard docstring rules, Unreal Engine took 13.434 s with one process and 5.655 s with four, versus 0.960 s for Rust. Linux took 37.666 s and 14.921 s respectively, versus 1.906 s for Rust. Each is a single observation.
- The three-pair comparison excludes empty files on both sides and adds `--docstring-as-code` to cloc. The script rejects any missing path, extra path or difference in physical line totals per file.

| Raw measurements | Git and initial lists | Three paired runs |
|---|---|---|
| Unreal Engine | [JSON](benchmarks/UnrealEngine-cloc.json) | [JSON](benchmarks/UnrealEngine-cloc-aligned.json) |
| Linux | [JSON](benchmarks/linux-cloc.json) | [JSON](benchmarks/linux-cloc-aligned.json) |

## Distribution size

Stripped arm64 binaries and single-binary tar.gz packages, measured before signing or notarization.

| Build | Executable bytes | Package bytes | Package KiB |
|---|---:|---:|---:|
| Go | 2,164,962 | 903,597 | 882.4 |
| Rust | 567,712 | 253,268 | 247.3 |
| Both together | 2,732,674 | 1,157,111 | 1,130.0 |

The combined archive was used during evaluation. Releases now contain only the Rust binary. Package metadata and toolchain versions can change compressed sizes.

## Worker count and memory

These are **single diagnostic runs** except for the four-worker Git medians. Each cell gives Go / Rust. A load spike affected the Linux sweep, particularly the two-worker runs. Do not rank implementations from these samples.

| Repository | Git 1 worker ms | Git 2 ms | Git 4 ms | Git 8 ms | Manifest 4 ms | Manifest peak MiB |
|---|---:|---:|---:|---:|---:|---:|
| Unreal Engine | 2,123 / 2,094 | 1,242 / 1,240 | 951 / 959 | 826 / 811 | 3,107 / 963 | 10.6 / 4.2 |
| Linux | 5,857 / 5,629 | 6,364 / 5,152 | 1,839 / 1,958 | 1,678 / 1,586 | 3,531 / 1,968 | 15.4 / 7.2 |

Four workers took about half the serial time on Unreal Engine and about a third on Linux. Eight workers reduced elapsed time further, but consumed roughly 12–13 CPU seconds on Linux, up from 7–8. Four is the default compromise.

The full command launches Git. The OS high-water mark collected with `wait4` can reflect a child process. It is not a sum of simultaneous RSS. The manifest probe passes the same sorted, NUL-delimited list of counted paths to both binaries, including extensionless scripts. It avoids Git in the measured command. Both validate parent directories, read files and report identical language totals.

### Why Rust was faster with a manifest

[Raw diagnostic trials](benchmarks/manifest-diagnosis.csv) show that the gap came primarily from the serial **parent directory check**. Default Git discovery skips this manifest-only check. The original four-worker Git result above still stands.

| Workload | Go ms | Rust ms | Go control ms |
|---|---:|---:|---:|
| Unreal Engine precheck | 2,414 | 157 | 194 |
| Unreal Engine full manifest | 3,379 | 1,129 | 1,117 |
| Linux precheck | 1,653 | 224 | 260 |
| Linux full manifest | 3,947 | 2,833 | 2,795 |

The former Go implementation called `root.Lstat` for every prefix. In Go 1.24.4, each call opens intermediate directories again from the root. For a path with d directories this adds d(d−1)/2 intermediate opens on ordinary paths. The path lists imply about 335,164 such opens on Unreal Engine and 212,115 on Linux. These are estimates from path depths. [Rust](rust/src/input.rs) extends one path buffer and queries metadata once per prefix without that extra user-space traversal.

The temporary control replaced only `root.Lstat(parent)` with `os.Lstat(filepath.Join(root.Name(), parent))` in a copy of Go. The file reader still opened each component with `O_NOFOLLOW`. This isolated the cost but changed precheck confinement under concurrent directory changes. For production, walk each path once using directory descriptors and preserve root confinement.

All three builds used the same sorted manifest from the validated file rows. Run `scan --workers 4 --json --manifest PATH ROOT` with and without `--precheck`. The table shows medians after one warmup and three measured rounds with rotating order. All candidate counts and language totals agreed. Linux had a 6.34 s Rust outlier during background load. The small residual differences cannot establish a scanner winner.

**Memory and package size.** Changing the lookup alone left full manifest RSS higher in Go. In a separate three-run control precheck, lowering `GOGC` from 100 to 25 reduced median peak RSS from 10.05 to 9.23 MiB on Unreal Engine and 14.78 to 11.70 MiB on Linux. Linux collection counts rose from 15 to 53 with `GODEBUG=gctrace=1`. Garbage collection headroom explains part of the gap. The remaining allocations have not been attributed. On arm64, `otool -l` shows 668,096 bytes of Go runtime function and line metadata (`__gopclntab`) and 913,428 bytes of executable code (`__text`) versus Rust's 372,456 bytes of code. These sizes refer to uncompressed binaries.

### Hard resource limits

The Compose service was checked separately on Docker Desktop. Linux cgroup v2 reported a CPU quota of 400,000 µs per 100,000 µs, a memory limit of 536,870,912 bytes and zero swap. Both Linux binaries ran in that service and agreed on a six-file Go source smoke test. These limits include Git. The native macOS measurements above used bounded workers and a sampled memory watchdog, without the container quota.

## Host and historical protocol

Apple M4 Max, 14 CPU cores, 36 GiB memory, macOS 26.7.2 arm64, low power mode off. Unreal Engine was on external ExFAT and Linux on external APFS. Go 1.24.4 used `-trimpath -ldflags="-s -w"`. Rust 1.100.1 used the locked release profile with stripping. These were local uncommitted builds based on `37418bac46c48fe53c0070c302ff4cd79db4559f`. The metadata records binary hashes, source repository revisions, ordered path hashes and per-file result hashes. Working-tree bytes were read directly.

To benchmark the current full catalog, run `python3 benchmarks/run.py /path/to/UnrealEngine /path/to/linux`. Results use separate filenames. To reproduce the four-language cloc workload, see the commands above. The diagram describes the retired paired Go/Rust experiment.

```mermaid
flowchart LR
    A["Git index and path limits"] --> B["Compare file rows at 1 and 8 workers"]
    B --> C["3 warmup pairs"]
    C --> D["20 randomized pairs per repo"]
    D --> E["Verify summaries and compute paired ratios"]
    E --> F["Bootstrap 95% interval"]
```

The historical harness launched one process at a time with four workers, an eight-job queue, 64 KiB buffers and no application cache. Timings use a monotonic clock from process creation through exit, including precheck, JSON to a temporary file and diagnostics. Validation runs outside the timer. Negative pair numbers denote warmups. Random seed 42 controls execution order. The cache was warmed but uncontrolled. There was no OS CPU reservation or isolated cold boot. This report covers native end-to-end scans. The Go versus Rust trials do not measure cold-cache or scanner-only performance.

| Input | Timed trials | Build and count metadata | Worker and manifest probes |
|---|---|---|---|
| Unreal Engine | [CSV](benchmarks/UnrealEngine-git-4.csv) | [JSON](benchmarks/UnrealEngine-git-4.json) | [CSV](benchmarks/UnrealEngine-probe.csv) |
| Linux | [CSV](benchmarks/linux-git-4.csv) | [JSON](benchmarks/linux-git-4.json) | [CSV](benchmarks/linux-probe.csv) |
