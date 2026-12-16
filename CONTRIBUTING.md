# Contributing to Vaachak OS

Thank you for helping. Vaachak OS runs on real e-ink hardware with very little memory, so changes are judged on stability on the device first.

## Branches and pull requests

- Work on a feature branch and open a pull request against `main`. One coherent change per pull request.
- `main` is protected: squash merge, no force pushes, required checks must pass and review comments must be resolved.
- Fill in the [pull request template](.github/pull_request_template.md): scope, commands you ran, the boards you tested on, and photos for any screen you changed.
- Do not weaken a quality gate, skip a test or add a lint `allow` without explaining why in the pull request.

## Coding standards

- `cargo fmt --all` before every commit. CI rejects unformatted code.
- Keep Clippy clean for the code you touch: `cargo clippy -p target-xteink-x4 --target riscv32imc-unknown-none-elf --release`. Correctness lints fail CI; other findings are tracked in SonarCloud.
- New product code goes under `target-xteink-x4/src/vaachak_x4/**`, `core/**`, `hal-xteink-x4/**` or `support/**`. `vendor/` is reference material only.
- Firmware code is `no_std`: no unbounded allocation on hot paths, fixed-size buffers for SD and network reads, and an explicit error state instead of `unwrap()` on anything read from the SD card or network.
- Board differences go through `ui_metrics::by_board` and the `board-x4` / `board-sticky` features, never through copied screens.
- UI follows the [UI design system](docs/UI_DESIGN.md): shared header, boxed tabs, two-line rows and the shared footer. Do not hand-draw chrome in an app.
- User-facing text is plain language. Error messages say what happened and what to do next.
- Put pure logic (parsing, titles, layout maths) where host tests can reach it, and add tests in `target-xteink-x4/tests` or `core`.

## Before you push

```bash
cargo fmt --all --check
scripts/check_repo_hygiene.sh
cargo test -p vaachak-core -p target-xteink-x4 --target "$(rustc -vV | sed -n 's/host: //p')" --tests
cargo build -p target-xteink-x4 --release --target riscv32imc-unknown-none-elf
```

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) for the Sticky build and flashing, and [docs/QUALITY_GATES.md](docs/QUALITY_GATES.md) for what CI checks.

## Commits and files

- Use clear, semantic commit messages and file names.
- Never commit secrets, Wi-Fi passwords, private books, SD-card dumps, generated archives or build output.
- Report security issues privately as described in [SECURITY.md](SECURITY.md).
