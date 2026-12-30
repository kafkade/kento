# ADR-008: Licensing — Apache-2.0 + AGPL-3.0

**Status**: Superseded 2026-12-29 by [kafkade's licensing decision](https://github.com/kafkade/kafkade-core/blob/main/docs/licensing.md):
all of kento is AGPL-3.0-only (#289)  
**Date**: 2026-05-22  
**Deciders**: kafkade

## Update (2026-12-29)

kafkade decided on 2026-12-25 that every kafkade app, shared package and server is licensed
under AGPL-3.0, with a [names policy](../../TRADEMARKS.md) for the names and logos. kento
applied it in #289:

- Every crate, the Apple app, and the dormant Obsidian plugin are `AGPL-3.0-only`. There is
  one [`LICENSE`](../../LICENSE), and the per-crate copies in the server crates are gone.
- The Apache/AGPL boundary below no longer applies. Server code still stays out of the client
  crates, for the reasons in ADR-007 and ADR-022 (a blind relay, and a client that never links
  it), not for licensing. Duplications made only to respect the boundary, such as the OPAQUE
  cipher suite and the token binding bytes, can be merged when the dormant server is revived.
- Dependencies the app ships must pass `deny.toml`, which allows `AGPL-3.0-only` and the
  licences that combine with it. Material from elsewhere is listed in
  [`THIRD_PARTY.md`](../../THIRD_PARTY.md).
- Releases and source published before the change stay available under their earlier terms.
- kento must be relicensed before it ships a shared kafkade-core package (ADR-036).

The original decision follows, kept as history.

## Context

kento has two different distribution models inside one project family. The client-side software—CLI, TUI, storage, import/export, core logic, Obsidian integration, and future mobile bindings—is intended to be broadly reusable, embeddable, and contributor-friendly. The sync server, however, creates a different risk: a third party could offer kento as a hosted service without contributing improvements back to the project. Because kento is being built as open source by a solo developer, the licensing strategy must protect both collaboration and sustainability.

MIT would be permissive enough for the client side, but Apache-2.0 offers a stronger patent grant and is already consistent with other kafkade projects such as ldgr and tock. That consistency matters for contributor expectations and project hygiene. On the server side, a normal copyleft license would not fully address the hosted-service case. AGPL-3.0 is designed specifically to require source availability when software is offered over a network.

The architecture also includes strict crate boundaries. Mixing server-only code into client crates would create confusion about which license applies and increase the risk of accidental contamination or weakened enforcement. The licensing decision therefore depends on clean separation as much as on license texts themselves.

## Decision

kento will adopt a split licensing model:

- Apache-2.0 for all client-side crates and applications, including `kento-core`, `kento-cli`, `kento-storage`, `kento-feed`, `kento-extract`, `kento-import`, `kento-export`, and the Obsidian plugin
- AGPL-3.0 for `kento-server`, the Axum-based sync server

Apache-2.0 is chosen over MIT because it includes an explicit patent grant and aligns with the kafkade project family. AGPL-3.0 is chosen for the server to discourage proprietary hosted kento sync offerings that do not contribute changes back.

A structural rule accompanies the licensing decision: server code must not be moved into client crates, and client code must not be moved into server-only crates in ways that blur the licensing boundary. Shared logic belongs in Apache-licensed client/shared crates; server-specific sync and network service code belongs in the AGPL server.

## Consequences

### Positive

- Encourages broad reuse of client libraries and tools.
- Provides a patent grant and consistency with related kafkade projects.
- Protects the sync server from closed hosted-service appropriation.
- Keeps licensing understandable when crate boundaries are respected.
- Supports future community contributions without forcing all clients under copyleft.

### Negative

- Dual licensing across a monorepo requires clear documentation and discipline.
- Some potential adopters may avoid AGPL components entirely.
- Contributors must understand which crate falls under which license.
- Accidental code movement across boundaries could create legal and maintenance issues.

## Rejected Alternatives

- **MIT for everything**: rejected because it lacks Apache’s patent protections and does not align as well with existing kafkade projects.
- **Apache-2.0 for everything, including the server**: rejected because it would permit proprietary hosted sync offerings without reciprocity.
- **AGPL-3.0 for the entire project**: rejected because it would unnecessarily restrict client reuse and integrations.
- **Single-license monorepo without boundary rules**: rejected because kento’s client/server goals differ and need explicit separation.
