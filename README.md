# SP-404SX Plus

Extensions to Roland's own firmware for the SP-404SX and SP-404A samplers, plus a Rust emulator of the
whole machine that every build must pass before it touches hardware. The first planned feature is an
on-device sample browser.

Not affiliated with, endorsed by or supported by Roland Corporation. This repository contains no Roland
code. You supply Roland's update file yourself.

## Layout

| Path | What |
|---|---|
| `crates/` | Rust workspace: update-file tools (`sp404-image`), SH-2A CPU (`sh2a`), machine (`sp404-machine`), emulator binary (`sp404-emu`) |
| `firmware/` | Hard fork of SP-404SX/A EXTRAfirmware (C, patcher); see `firmware/FORK.md` |
| `scripts/` | Release reproduction and CI helpers |
| `docs/` | ADRs (`docs/adr/`), plans (`docs/plans/`), hardware notes |
| `CONTEXT.md` | Glossary of the project's terms |
| `official/` | Roland's update file, gitignored, never committed |

## Roland's update file

Download "SP-404SX System Update Version 1.07" from Roland's SP-404SX support page, which requires accepting
Roland's licence agreement. Extract it into `official/` so that `official/sp404sx_sys_v107/sp404sx_up.bin`
exists (MD5 `96a4e2622738acd48cbbbfc667ebcfe5`).

## Checks

```sh
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
sh firmware/src/tests/run_tests.sh          # firmware host tests (any C compiler)
scripts/reproduce-release.sh                # needs official/ and the SH cross toolchain (GCC 13.3.0 + binutils 2.42)
```

## Licence

MIT (`LICENSE`). `firmware/` keeps its upstream MIT licence.
