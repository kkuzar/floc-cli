## Run `floc .`

The executable is now `floc`. Replace `floc-rust scan .` in scripts with `floc .`. Use `floc --version` to check the installed version.

This release also fixes escaped backticks in JavaScript, TypeScript and JSX, Ruby block comment boundaries, and malformed command-line options.

[Website](https://kkuzar.github.io/floc-cli/) · [Homebrew installation](https://github.com/kkuzar/floc-cli#install)

Floc counts code, comments and blank lines in Git-tracked working-tree files. The Rust binary includes 400 language and format entries. It checks the candidate count before reading source files and defaults to at most four workers.

Choose the macOS arm64 archive for Apple silicon or the Linux x86-64 archive for Intel and AMD Linux systems. The macOS executable is signed with Developer ID and notarized by Apple.

Download the archive and `SHA256SUMS` to the same directory. To verify and run the macOS build, use these commands. On Linux, replace `macos-arm64` with `linux-x86_64`.

```sh
grep 'macos-arm64.tar.gz$' SHA256SUMS | shasum -a 256 -c -
tar -xzf "$(awk '/macos-arm64.tar.gz$/ {print $2}' SHA256SUMS)"
./floc --show-lang
./floc --precheck /path/to/repository
./floc /path/to/repository
```

See the [README](https://github.com/kkuzar/floc-cli#readme) for scan options, resource limits and counting rules. Ambiguous extensions and embedded languages can lead to different results from cloc.
