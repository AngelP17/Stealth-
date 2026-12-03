# Public repository readiness

This checklist is an owner-controlled gate, not a statement that the audit has passed. Making a repository public exposes historical commits, branches, issues, PRs, releases, and Actions history. Existing binaries remain unsigned. Public source is not the same as a hosted beta or stable release.

## Before changing visibility

- [ ] Confirm ownership and MIT licensing of original source, including prior contributions. Verify exact dependency and fixture terms; preserve required notices in distributed binaries and web archives.
- [ ] On an authenticated local mirror, inspect every reachable ref, including tags and pull request refs available from GitHub. Run a full-history secret scan using a trusted current Gitleaks installation:
  ```sh
  git clone --mirror https://github.com/AngelP17/Stealth-.git stealth-audit.git
  cd stealth-audit.git
  git fetch origin '+refs/pull/*/head:refs/pull/*/head'
  git for-each-ref
  gitleaks git --redact --log-opts="--all" .
  git log --all --name-only --format= | sort -u
  ```
  Review unexpected binaries, archives, personal information, credential-bearing config and commit author email metadata. Review historical PR/issue text, comments, attachments, Actions logs, artifacts and existing release assets separately. Scanner success alone does not establish safety. Do not publish scan reports containing secrets. Revoke exposed credentials before any cleanup; rewriting history alone is insufficient.
- [ ] Verify GitHub Actions settings: read-only default token, no write tokens or secrets for fork PRs, approval required for outside contributors, no untrusted self-hosted runner use. Review installed apps, deployment integrations, environment secrets and branch protection. Pin external actions to reviewed immutable commit SHAs as a supply-chain hardening measure.
- [ ] Review all remaining branches, including the beta release candidate and open PRs, for private content. Keep experimental lossy WebP separate from the integrated beta.
- [ ] Review the proposed MIT license and this change on main before publishing. Confirm existing releases and artifacts are appropriate for public access. A preliminary review found non-GitHub-noreply commit identity metadata; obtain consent or sanitize as needed before disclosure. Future release archives include the project MIT notice; third-party notices still require review.

## Public transition status

The owner changed visibility on 2026-12-03 before the audit was complete. Treat unchecked items above as post-publication remediation; do not assume exposure can be reversed by changing visibility again. A preliminary pattern screen found no common credential matches in the 58 files on main at 15fdab01; this was not a full history or artifact scan.

## Once public

Use standard hosted Linux/macOS/Windows runners; review separate storage and other service costs. Require CI checks on main and rerun the integrated native/browser matrix on the exact candidate revision. Do not grant external contributors deployment authorization just to run tests. Enable private vulnerability reporting where available.

## Before distributing a new beta

- [ ] Check native and WASM lockfiles with cargo-audit and generate SBOMs using the release evidence workflow.
- [ ] Review transitive license metadata (for example, cargo metadata --locked --format-version 1 and the corresponding web/wasm manifest) and package required notices, including tool-generated code where applicable.
- [ ] Complete the gates in [BETA.md](BETA.md). Record actual device results separately from browser emulation.
- [ ] Verify archive hashes, evidence and candidate tag; explicitly review and publish the draft release. No automatic public deployment is configured by this change.

The retired v0.1.0 main-branch release trigger is removed. Explicit version tags create draft releases, including beta tags gated on native and browser evidence. Rust CI runs on pull requests and pushes to main, not both on every feature-branch commit; superseded pull request workflow runs are cancelled.
