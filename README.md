# SigmaOS-r

> R package management — DESCRIPTION parsing, library layout, dependency queries

Manages R packages for SigmaOS: parses `DESCRIPTION` files, lays out the R
library tree (`.libPaths()` equivalent), and answers dependency/install
queries.

## Details

- **Kind:** binary + library (`SigmaOS-r`)
- **Language:** Rust
- **Maturity:** implemented — see `COMPONENT.toml`
- **License:** GPL-3.0-or-later

## Build & Test

```sh
cargo build --release
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Usage

```sh
sigmaos-r <check|deps|describe|imports|installed|satisfies|version|linkingto> [pkg]
sigmaos-r --lib <path> --yes
sigmaos-r --help
```

Covers the Debian `r-cran-*`-style workflows: dependency resolution,
`Depends`/`Imports`/`LinkingTo` field evaluation, installed-package
listing, and version satisfaction checks.

## See Also

- [SigmaOS-python](https://github.com/AaryanSinghChauhan09/SigmaOS-python)
- [SigmaOS-runtimes](https://github.com/AaryanSinghChauhan09/SigmaOS-runtimes)
