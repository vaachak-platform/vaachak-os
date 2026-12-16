## Summary
<!-- What changes and why. Link the issue if there is one. -->

## Scope and non-goals

## Boards and testing
- [ ] Xteink X4 tested on device (photos attached for changed screens)
- [ ] reTerminal Sticky build checked (device test if available)
- Commands run:
  ```
  cargo fmt --all --check
  scripts/check_repo_hygiene.sh
  cargo test -p vaachak-core -p target-xteink-x4 --target "$(rustc -vV | sed -n 's/host: //p')" --tests
  cargo build -p target-xteink-x4 --release --target riscv32imc-unknown-none-elf
  ```

## UI design
- [ ] Follows docs/UI_DESIGN.md (shared header, tabs, rows, footer), or N/A
- [ ] User-facing text and error messages are plain language

## Security, storage and power
- [ ] No secrets, Wi-Fi passwords, private books or SD dumps committed
- [ ] SD and network input is bounded and errors are handled without panics
- [ ] Wi-Fi stays off unless the feature needs it
- [ ] SD-card layout or partition changes are described with a migration note, or N/A

## Quality gates
- [ ] CI, Lint, SonarCloud, CodeQL and dependency scan pass
- [ ] No quality gate weakened, no test skipped
- [ ] Documentation updated
