# Development rules for skeen-sub

These rules apply to the entire repository, including experiments, local
analysis tools and one-off scripts. Keep proposed features separate from
implemented behavior.

## Scope and ownership

- Work only in this repository. A different agent owns SKeen, including its
  CLI, API, Dashboard, configuration and deployment. Treat SKeen as read-only.
  Describe integration needs as an external contract and hand off changes.
- Keep skeen-sub a standalone, one-shot Rust CLI. It must build, run and pass
  CI without SKeen, a running daemon, live providers or sibling checkouts.
  Leave runtime outbound selection and connection management to sing-box.
- Use Sub-Store as a behavioral reference only. Write an independent MIT
  implementation. Do not copy or translate AGPL code, templates or tests.
- Ask before resolving ambiguous product requirements or expanding scope.
  Do not access routers, change running services or fetch real subscriptions
  without explicit authorization for that operation.

## Mandatory test-driven development

For each behavior change, including bug fixes and local tooling, complete
one small Red → Green → Refactor cycle at a time.

1. **Red.** Write the smallest test expressing an observable requirement.
   Run it before implementation. Verify that it fails for the intended
   reason. Fix fixture or environment errors first. Reproduce each bug with
   a failing regression test.
2. **Green.** Implement the minimum change that makes that test pass.
   Rerun it and the affected suite. Never weaken a test to hide a failure.
3. **Refactor.** Improve clarity while tests stay green. Rerun the suite
   after refactoring. Keep regression tests.

Report the failing assertion or missing behavior, the passing retest and
any verification gaps. If a failure was never observed, say so. For pure
refactors establish passing coverage first. For documentation-only changes
verify accuracy, links and commands without inventing a failing test.

- Use unit tests for parsing, validation, grouping and rendering. Cover CLI
  and filesystem behavior with integration tests in isolated directories.
  Use synthetic responses and a local fake transport for network scenarios.
- Test repeated runs, reordered nodes, collisions, missing defaults, partial
  failures, first run without cache, concurrent writers, interrupted writes,
  failed validation and recovery when touching these paths.
- Verify compatibility with a real, identified sing-box build using synthetic
  configurations. Record version and platform. Distinguish local checks from
  target-device results. Test timeout bugs beyond the original timeout.

## Data and reliability

- Treat provider content as untrusted. Bound time, input size, decoded size
  and node count. Import only explicitly supported connection fields.
  Never let a feed supply local policy, commands or filesystem paths.
- Preserve the user template, DNS, routes, local outbounds and effective
  defaults. Manage only explicitly designated groups and generated nodes.
  Keep tags stable and output deterministic. Validate references and group
  defaults before publishing. Never silently fall back to direct traffic.
- Preserve the last accepted data per source on failure. Keep the last known
  working configuration recoverable. Serialize writers, stage and validate
  candidates before publication, and test recovery across interruptions.
  A successful parse or `sing-box check` alone cannot establish runtime health.
- Avoid rewriting unchanged configurations and restarting unchanged services.
  Make stale data and failures visible without exposing subscription details.

## Secrets and security

- Use synthetic URLs, credentials, nodes and headers in tests, examples,
  issues and CI. Keep private development inputs under ignored `local/`.
  Never stage private files. Treat caches, generated configs and backups as
  secrets too. Restrict access to the owner.
- Never ask for secrets in chat or inspect raw private files through agent
  tools. Keep secrets out of arguments, history, logs, diagnostics, diffs
  and reports. For authorized local research expose only allowlisted summary
  fields. Test redaction on success and failure, including subprocess errors.
- State the threat model before security work. Before declaring any code
  complete, review it against OWASP Top 10:2025. Fix findings using regression
  tests. Include an **OWASP Top 10** section with applicable categories,
  evidence, residual risks and unverified assumptions in the report.

## Engineering and verification

- Prefer simple, explicit Rust. Before adding a dependency, explain the need,
  standard-library alternatives, license, adoption, maintenance, transitive
  cost and impact on router binary size and memory.
- Verify version-sensitive behavior against the actual tool or official
  documentation. Keep English, Russian and Simplified Chinese READMEs aligned
  when changing public behavior.
- Run the repository CI checks from the root for Rust changes. Also run
  relevant tool-specific checks. Report failures and skipped checks honestly.

  ```sh
  cargo fmt --check
  cargo clippy --locked --all-targets -- -D warnings
  cargo test --locked
  cargo build --locked --release
  ./target/release/skeen-sub --version
  ```

- Review the final diff and untracked paths for unrelated changes and secrets.
- Communicate with the project owner in Russian. Use English for code,
  identifiers, filenames, APIs and comments. Use English Conventional
  Commits without co-author trailers, assistant attribution or generated-by
  signatures.
