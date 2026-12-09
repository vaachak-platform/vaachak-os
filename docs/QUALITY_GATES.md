# Quality gates

Every pull request to `main` must pass these checks. Do not weaken a gate to make a change pass; explain any residual finding in the pull request instead.

| Workflow | What it checks | Fails on |
|---|---|---|
| [CI](../.github/workflows/ci.yml) | Repository hygiene, partition policy, rustfmt, host tests, X4 check and release build, Sticky release build | Any failure |
| [Lint & Static Analysis](../.github/workflows/lint.yml) | Hygiene, rustfmt, Clippy for the X4 firmware and host crates | Formatting, Clippy correctness lints |
| [SonarCloud](../.github/workflows/sonar.yml) | Code smells, bugs, security hotspots, duplication; imports the Clippy JSON report and host-test LCOV coverage | Scan errors; the quality gate is shown on the badge and the pull request |
| [CodeQL](../.github/workflows/codeql.yml) | Security queries (`security-extended`) for Rust and for the GitHub Actions workflows | New high-severity alerts (reviewed in the Security tab) |
| [Dependency Security Scan](../.github/workflows/security-scan.yml) | cargo-deny: RustSec advisories, licenses, sources, bans; GitHub dependency review on pull requests | New advisories, unapproved licenses or sources, high-severity dependency changes |

## Coverage

Firmware screens and drivers run only on the device, so SonarCloud coverage comes from host tests of pure logic (`vaachak-core`, titles, reading state, input). Move logic out of drawing code into testable functions when you touch it, and add a host test.

## Clippy

Clippy correctness lints fail CI. Style and complexity findings are tracked in SonarCloud and fixed when the surrounding code changes. Do not add `#[allow]` without a comment saying why.

## Advisories

Ignored RustSec advisories are listed in [`deny.toml`](../deny.toml) with a reason. Remove an ignore as soon as the dependency that forces it is upgraded.

## Device acceptance

CI cannot see the e-ink panel. Any change to a screen needs photos from an X4 (and a Sticky when available) in the pull request, and a check that Wi-Fi stays off when the feature does not need it.

## SonarCloud setup

The project key is `vaachak-platform_vaachak-os` in the `vaachak-platform` organization. Analysis runs from CI, so **Automatic Analysis must be turned off** in SonarCloud (Administration → Analysis Method). The workflow reads the `SONAR_TOKEN` repository secret.
