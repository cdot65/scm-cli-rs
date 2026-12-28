# Licence texts that no package in Cargo.lock has

A release of `scm` has more in it than the crates in `Cargo.lock`: the standard library of Rust, and on Linux musl.
Their licence texts are here, as their sources have them.

| Folder | Source | SHA-256 of the source |
|---|---|---|
| `musl-1.2.5` | `https://musl.libc.org/releases/musl-1.2.5.tar.gz` | `a9a118bbe84d8764da0ea0d28b3ab3fae8477fc7e4085d90102b8596fc7c75e4` |
| `rust-1.99.0` | `https://static.rust-lang.org/dist/rust-src-1.99.0.tar.xz` | `3f1f9b7ed48f4596fc87889b7b3c61747336a55c9c22db1ab0c697e0aadb77aa` |

`musl-1.2.5/LICENSE` is the file `COPYRIGHT` of musl, which has its licence.

In `rust-1.99.0`:

- `rust` has the files at the top of the archive. `LICENSE-UNICODE` is `share/doc/rust/licenses/Unicode-3.0.txt` of the
  toolchain. `COPYRIGHT-LIBRARY` is ours: it has three entries of `share/doc/rust/COPYRIGHT-library.html`, which itself
  is too large, because it also has every crate that only builds or tests Rust.
- `libunwind` is from `src/llvm-project`, and only in a program for Linux.
- `compiler-builtins`, `backtrace`, `stdarch` and `portable-simd` are from `library`.
- The folders with a version are from `library/vendor`. They are the crates that the standard library links for our
  three targets. The files `lib*.rlib` in `lib/rustlib/<target>/lib` of the toolchain show which these are.

## A new version of Rust

A test fails until these texts are those of the Rust version in `.forgejo/workflows/ci.yml`.

1. Get the `rust-src` archive of that version, and compare it with its `.sha256` file.
2. Replace the folder, and change the versions in `KEPT` in [`src/main.rs`](../src/main.rs) and in the table above.
3. See which musl Rust brings: `strings lib/rustlib/x86_64-unknown-linux-musl/lib/self-contained/libc.a | grep '^1\.2\.'`
   in the folder that `rustc --print sysroot` names. If it is another one, replace that folder too.
4. Run `cargo run --package scm-cli-licences`.
