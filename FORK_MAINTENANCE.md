# Maintaining the GlazeWM fork

The fork is `Lantzer/glazewm`. Its upstream is `glzr-io/glazewm`. See [Ticket workspaces](TICKET_WORKSPACES.md) for the fork's commands and example configuration.

## Develop and validate changes

Start a topic branch from the fork's `main` and open a pull request into `main`.

```powershell
cargo test --locked --workspace
cargo build --locked --release --workspace --target x86_64-pc-windows-msvc
```

**Fork Windows CI** runs these checks on pull requests to `main`, pushes to `main`, and manual runs. Download `glazewm-fork-windows-x64` from a successful Actions run. The artifact contains unsigned development binaries. Keep the executables together. To smoke-test the ticket layout, stop the running GlazeWM instance and launch the downloaded build with a separate test config containing the ticket bindings.

## Sync upstream

Use a clean checkout. Add the upstream remote once per checkout.

```powershell
git remote add upstream https://github.com/glzr-io/glazewm.git
git fetch origin main
git fetch upstream main
git switch -c sync/upstream-YYYY-MM-DD origin/main
git merge upstream/main
```

Resolve conflicts on the sync branch and rerun the Windows checks. Review changes to workflows, packaging, and ticket workspace behavior before pushing the sync branch and opening a pull request into the fork's `main`. Use a merge commit to land the sync so Git retains upstream ancestry for the next sync.

The inherited release workflow uses upstream signing credentials, and the inherited Winget workflow targets the upstream package ID. Use CI artifacts for fork builds. Configure fork-owned signing and a fork-specific package identity before using the publishing workflows.