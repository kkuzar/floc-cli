# Floc

[![CI](https://github.com/kkuzar/floc-cli/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/kkuzar/floc-cli/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/kkuzar/floc-cli)](https://github.com/kkuzar/floc-cli/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/kkuzar/floc-cli/total)](https://github.com/kkuzar/floc-cli/releases)
[![Pages](https://github.com/kkuzar/floc-cli/actions/workflows/pages.yml/badge.svg?branch=main)](https://kkuzar.github.io/floc-cli/)

Count code, comments and blank lines in your Git working tree.

```sh
floc .
```

Floc reads the files Git tracks, including your local edits. Untracked files stay out. Tracked dependencies count.

[Website](https://kkuzar.github.io/floc-cli/) · [Benchmarks](BENCHMARK.md) · [Architecture](Go-Rust-Code-Counter.md) · [Releases](https://github.com/kkuzar/floc-cli/releases) · [Report an issue](https://github.com/kkuzar/floc-cli/issues)

## Install

Use Homebrew on Apple silicon Macs or x86-64 Linux.

```sh
brew tap kkuzar/floc https://github.com/kkuzar/floc-cli
brew install --cask kkuzar/floc/floc
floc --version
```

Prefer a binary? Download your platform archive and `SHA256SUMS` from the [latest release](https://github.com/kkuzar/floc-cli/releases/latest). Follow the verification steps there, then put `floc` in a directory on your `PATH`. You can also [build from source](#native-builds).

## Quick start

Run these commands in your project. If you used v0.1.0, replace `floc-rust scan .` with `floc .`.

```sh
floc .                           # Count tracked files
floc --precheck .                # Check the file count first
floc --json --by-file .          # Get totals and per-file rows for CI
floc --tree ./src                # Include untracked files under src
floc --show-lang                 # List supported languages and formats
floc --help                      # Show all options
```

Jump to [options](#options), [counting rules](#counting-rules) or [resource limits](#resource-limits).

## Language coverage

Floc is written in Rust. The default `all` profile embeds **400 language and format entries**, including all 388 entries and 998 distinct suffixes or filenames listed by `cloc --show-lang` in cloc 2.08. This includes C++, headers, Go source, JavaScript, TypeScript, SQL and HTML. Additional rules cover Unreal shaders, Unreal project descriptors, ISPC and Linux device trees. Scanning needs neither Perl nor cloc.

```sh
git ls-files -z -- '*.m' > matlab.nul
floc --language MATLAB --manifest matlab.nul .
```

The [catalog](rust/src/languages.tsv) uses three tab-separated fields. The first is the report name. The second lists suffixes, exact names prefixed with `!` and shebang interpreters prefixed with `@`. The third lists line markers and block pairs separated by `~`. A dash means plain text. The inventory and delimiter conventions were checked against cloc 2.08 using `--show-lang` and `--write-lang-def`.

Floc uses native streaming scanners and groups related syntaxes by comment delimiters. Some extensions are ambiguous. A prefix check can distinguish Objective-C from MATLAB and Qt translation XML from TypeScript. Use `--language` when you know the intended language. Formats with embedded languages, notebooks, unusual quoting and ambiguous extensions can give different classifications from cloc. A catalog entry does not guarantee identical per-line counts.

## Run with hard limits

Start Docker and run these commands from the Floc checkout. Set REPO to a Git working tree. The container shares a four-CPU and 512 MiB budget across the counter and Git.

```sh
docker compose build scan
REPO=/absolute/path/to/repo docker compose run --rm scan floc --precheck .
REPO=/absolute/path/to/repo docker compose run --rm scan floc .
```

## Native builds

Build on macOS or Linux with stable Rust, Git and Make. Tests also use Python 3.

```sh
git clone https://github.com/kkuzar/floc-cli.git
cd floc-cli
make all
bin/floc --precheck .
bin/floc .
bin/floc --workers 2 --json --by-file --verify .
```

## Options

Put flags before the directory. The directory defaults to `.`. A scan outside Git fails unless you explicitly select another source.

| Option | Effect |
|---|---|
| `--precheck` | Count unique candidate paths and stop before reading source files. Every scan performs this step. |
| `--max-files N` | Stop at the first path beyond N. Default 250,000, maximum 500,000. |
| `--workers N` | Use 1–8 scanning workers. The default uses up to four available CPUs. |
| `--tree` | Walk a plain directory. Prune `.git`, `node_modules` and `target`. This mode ignores Git ignore rules. |
| `--manifest PATH` | Read a NUL-terminated path list from PATH relative to the calling directory. Entries are relative to the scan root. Repeated paths count once. |
| `--verify` | Check identity, size and modification time after reading. Retry a changed file once. |
| `--json`, `--by-file` | Emit machine-readable totals, add sorted file rows, or combine both. |
| `--profile all` | Use the full catalog (default). |
| `--profile core-v1` | Reproduce the original four-language benchmark. |
| `--language NAME` | Apply one rule to all selected files in the full profile. |

Exit codes are 0 for success, 1 for an incomplete scan or failed precheck and 2 for invalid options. Check the exit code before consuming totals. Diagnostics go to stderr.

## Counting rules

The original `--profile core-v1` recognizes only case-sensitive `.go`, `.rs`, `.py` and `.c`. An extensionless Python script must start with `#!/usr/bin/python`, `#!/usr/bin/python3`, `#!/usr/bin/env python` or `#!/usr/bin/env python3`. This legacy profile excludes headers and C++. The candidate count includes unsupported paths.

- Count physical lines once. Blank wins even inside a block comment. Source with an inline comment counts as code. Python docstrings count as code.
- Handle CRLF, a final line without LF, UTF-8 BOM, Go backticks, nested Rust comments, raw strings and Python triple quotes. C line splicing and complex f-string expressions have limited support.
- Skip nonregular files, UTF-16 BOMs and NUL bytes within the first 8 KiB. Read remaining bytes without requiring UTF-8 contents. Paths must be valid UTF-8 with slash separators.
- Use Git selection like `cloc --vcs=git .`. Counting and duplicate rules differ from cloc. Distinct paths with identical contents each count once.

## Resource limits

Native scans reject Git indexes above 96 MiB, individual paths above 4,096 bytes and combined path data above 32 MiB. Tree scans stop beyond 128 directory levels or 500,000 directories. Each worker reads 64 KiB chunks. The queue holds at most twice the worker count. Discovery retains paths and `--by-file` retains rows.

The native 512 MiB RSS watchdog checks the counter every 10 ms. Git runs separately. The watchdog can overshoot and the worker limit excludes auxiliary threads. **For a hard limit on the entire process group**, use the Compose service with Docker. It mounts one repository read-only and limits the container to four CPUs and 512 MiB including swap. The build runs outside those limits.

For a directory of sibling repositories, `python3 benchmarks/workspace.py /path/to/Github` prechecks direct Git roots with the Rust binary. Add `--run` to scan them sequentially. The script stops above 10,000 directory entries or two million tracked paths across repositories.

## Development and delivery

`make all` builds `bin/floc`. `make test` runs Rust tests and CLI fixtures. With cloc 2.08 installed, `python3 tests/languages.py --cloc` compares every catalog entry and scans a file for each listed suffix. See the [benchmark procedure](BENCHMARK.md) for reproduction commands and raw results.

Pull requests and pushes to `main` run CI on Linux x86-64 and macOS arm64. The release workflow packages the Rust binary on a `v*` tag with SHA-256 checksums. The macOS build uses Developer ID signing with `fi.kuzar.cli.floc`. Publication requires Apple notarization and successful smoke tests of both archives. The Pages workflow deploys `site/` from `main` when site files change. Use GitHub Actions as the repository's Pages source.
