# opendal-service-aistore

[![CI](https://github.com/opendal-contrib/opendal-service-aistore/actions/workflows/ci.yml/badge.svg)](https://github.com/opendal-contrib/opendal-service-aistore/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://github.com/opendal-contrib/opendal-service-aistore/blob/main/LICENSE)

`opendal-service-aistore` provides access to [NVIDIA AIStore](https://github.com/NVIDIA/aistore) clusters through the native HTTP REST API v1 for applications built with [Apache OpenDAL™](https://opendal.apache.org/).

> **Note:** This project is an independent, community-maintained project developed and released by the `opendal-contrib` community outside the Apache Software Foundation (ASF). It is not an Apache Software Foundation release, and it does not include source files copied from Apache OpenDAL; it uses Apache OpenDAL crates as external dependencies. The Apache OpenDAL PMC does not maintain, audit, endorse, provide user support, or handle security/CVE reports for this project. Apache OpenDAL, OpenDAL, and Apache are trademarks of the Apache Software Foundation.

## Compatibility

`opendal-service-aistore` 0.1.0 has not been published to crates.io yet. The
current source tree targets the published `opendal-core` 0.60 API and requires
Rust 1.95 or later.

| `opendal-service-aistore` | `opendal-core` | Minimum Rust |
| --- | --- | --- |
| `0.1.0` (unreleased) | 0.60 | 1.95 |

## Supported Operations

- `stat`
- `read` (full and ranged reads)
- `write` (single-request writes, including empty objects, `Content-Type`, and `user_metadata` via `Ais-Custom-Md`)
- `delete`
- `copy`
- `list` (non-recursive, recursive, prefix filtering, and pagination)

### Behavior and Limitations

- `write` is a single HTTP `PUT`; multipart and resumable writes are not
  implemented. `Content-Type` is sent in the HTTP header and stored in
  `Ais-Custom-Md`; a `Content-Type` containing `=` is rejected with
  `Unsupported`. `user_metadata` keys and values containing `=` are rejected
  for the same reason.
- AIStore stores flat object keys and rejects names ending in `/`. There are no
  standalone directory objects: `create_dir` is unsupported, virtual folders
  exist while they contain objects, and `delete` on a folder path succeeds
  without sending a request. The backend itself reports a directory only for
  `/` and returns `NotFound` when `stat` is called on any valid non-root path
  ending in `/`. With `opendal-core`'s default `auto-simulate` feature (or an explicit
  `SimulateLayer`), OpenDAL synthesizes directory `stat` from a one-entry
  listing, returning `DIR` when the virtual folder contains an object and
  `NotFound` otherwise.
- `list` supports non-recursive, recursive, literal prefix filtering and
  pagination (page sizes are clamped to 1–1000). `list_with_start_after` is not
  advertised because AIStore only supports `start_after` for `ais`, `aws` and
  `gcp` providers and rejects it for other providers. Entries returned by
  `list` only include size and version metadata; `last_modified` is not
  reported from list responses.
- `copy` is a single-object server-side copy; directory sources or destinations
  and copying a path to itself are rejected.
- `delete` sends one request per object deletion and is idempotent: missing
  objects and directory paths are treated as success.
- `rename`, `presign`, conditional operations and `create_dir` are unsupported.
  The service path validator rejects `.` and `..` segments with `Unsupported`.
  `Operator` 0.60 path normalization runs before the service: it removes `.`
  segments, so `delete("a/./b")` addresses `a/b`, and preserves `..` segments,
  which the service rejects to prevent HTTP URL normalization from targeting
  another object. Ranged reads require HTTP `206 Partial Content`; a `200 OK`
  response is rejected rather than returning the whole object.
- AIStore gateways redirect single-object datapath requests to storage target
  nodes. Clients must be able to reach both the configured gateway endpoint and
  the advertised target node addresses.

## Use with `opendal-core`

Add `opendal-core`, `opendal-service-aistore`, and an HTTP transport crate such as
`opendal-http-transport-reqwest`. Until the first release is published, depend
on `opendal-service-aistore` from Git:

```toml
[dependencies]
opendal-core = "0.60"
opendal-http-transport-reqwest = "0.60"
opendal-service-aistore = { git = "https://github.com/opendal-contrib/opendal-service-aistore" }
```

Pass a configured `Aistore` builder to `Operator::new` and attach an HTTP transport in `OperationContext`:

```rust,no_run
use opendal_core::{HttpTransporter, OperationContext, Operator, Result};
use opendal_http_transport_reqwest::ReqwestTransport;
use opendal_service_aistore::Aistore;

fn build_operator() -> Result<Operator> {
    let builder = Aistore::default()
        .endpoint("http://127.0.0.1:8080")
        .bucket("datasets")
        .provider("ais")
        .root("/train/");

    let context = OperationContext::new()
        .with_http_transport(HttpTransporter::new(ReqwestTransport::default()));

    Ok(Operator::new(builder)?.with_context(context))
}
```

### URI registration

`Operator::new` does not require registration. To build an operator from a URI
with `Operator::from_uri` or `Operator::via_iter`, register the `aistore` scheme
with the process-wide `OperatorRegistry` first:

```rust,no_run
use opendal_core::{HttpTransporter, OperationContext, Operator, OperatorRegistry, Result};
use opendal_http_transport_reqwest::ReqwestTransport;
use opendal_service_aistore::register_aistore_service;

fn build_from_uri() -> Result<Operator> {
    register_aistore_service(OperatorRegistry::get());

    let context = OperationContext::new()
        .with_http_transport(HttpTransporter::new(ReqwestTransport::default()));

    Ok(
        Operator::from_uri("aistore://127.0.0.1:8080/datasets/train?provider=ais")?
            .with_context(context),
    )
}
```

The URI `aistore://<host>:<port>/<bucket>/<root>` configures the endpoint
`http://<host>:<port>`, bucket, and root; the root path is optional and
defaults to `/`. The same configuration options are accepted as query
parameters, for example `provider=ais` or `namespace=%23ml`.

See the [`opendal-core` composition example](https://crates.io/crates/opendal-core/0.60.0) for attaching layers such as `RetryLayer` or custom executors.

## Configuration

| Option | Required | Default | Description |
| --- | --- | --- | --- |
| `endpoint` | Yes | - | Base URL of the AIStore proxy/gateway node (e.g. `http://127.0.0.1:8080`) |
| `bucket` | Yes | - | Bucket name in AIStore |
| `provider` | No | `ais` | Bucket provider (`ais`, `aws`, `gcp`, `azure`, `oci`) |
| `root` | No | `/` | Root directory within the bucket |
| `namespace` | No | - | Optional AIStore bucket namespace (e.g. `#ns` or `@uuid#ns`) |
| `token` | No | - | Optional JWT bearer token for AIStore AuthN |

## Documentation

- [`opendal-core` on crates.io](https://crates.io/crates/opendal-core/0.60.0)
- [`opendal-core` API documentation](https://docs.rs/opendal-core/0.60.0)
- [`opendal-http-transport-reqwest` on crates.io](https://crates.io/crates/opendal-http-transport-reqwest/0.60.0)
- [`opendal-http-transport-reqwest` API documentation](https://docs.rs/opendal-http-transport-reqwest/0.60.0)

## Testing

Run unit tests and doc tests:

```shell
cargo test
```

Run live behavior tests against a local AIStore cluster via Docker Compose:

```shell
docker compose -f fixtures/aistore/docker-compose.yml up -d
curl -fsS -X POST "http://127.0.0.1:51080/v1/buckets/test?provider=ais" \
  -H "Content-Type: application/json" \
  -d '{"action":"create-bck"}'

OPENDAL_AISTORE_ENDPOINT=http://127.0.0.1:51080 \
OPENDAL_AISTORE_BUCKET=test \
OPENDAL_AISTORE_PROVIDER=ais \
cargo test --test behavior -- --ignored --nocapture

docker compose -f fixtures/aistore/docker-compose.yml down -v
```

## Releasing

The first release (`v0.1.0`) is a manual, separately approved release and is
never uploaded by the tag workflow. Automatic publishing remains disabled until
crates.io Trusted Publishing is configured for this repository,
`.github/workflows/release.yml` and the `release` environment, and the
repository variable `AISTORE_RELEASE_PUBLISH_ENABLED` is set to `true`. Leave
that variable unset before then. The workflow always excludes `v0.1.0`,
including reruns.

For later stable tags, `.github/workflows/release.yml` verifies the signed
`vX.Y.Z` tag, `main` reachability, successful `ci.yml` push CI on that commit
and the matching crate version. It publishes through OIDC only when crates.io
returns HTTP 404 for the exact version, and creates a GitHub release only after
a successful publish.

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](https://github.com/opendal-contrib/opendal-service-aistore/blob/main/LICENSE) and [NOTICE](https://github.com/opendal-contrib/opendal-service-aistore/blob/main/NOTICE).
