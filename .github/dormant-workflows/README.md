# Dormant workflows

GitHub Actions only loads workflows from `.github/workflows/`. The files here are kept for
reference and **cannot run**: not on a tag push, not on a pull request, not by manual dispatch.

| Workflow | What it did | Why it is dormant |
| --- | --- | --- |
| `release.yml` | On a `v*` tag: built `pergamon` CLI binaries for several targets and created a GitHub release | The CLI is an unreleased developer tool during the alpha |
| `docker.yml` | On Docker-related pull requests and `v*` tags: built the web server and sync relay images, and pushed them to GHCR on tags | The web UI and the self-hosted relay are dormant |

This is the containment step in [`docs/release-alpha.md`](../../docs/release-alpha.md)
("Existing out-of-scope code"), decided in
[ADR-034](../../docs/adr/034-iphone-mac-first-product-direction.md). Consequences:

- Pushing a `v*` tag no longer publishes CLI binaries or container images. Alpha builds
  reach the owner through TestFlight.
- Neither workflow was a required check, so moving them needs no change in
  `kafkade/github-infra`.
- [`docs/docker.md`](../../docs/docker.md) and the Dockerfiles stay as they are; images can
  still be built locally.

To revive a workflow, move it back to `.github/workflows/` in a PR that records the scope
decision in an ADR.
