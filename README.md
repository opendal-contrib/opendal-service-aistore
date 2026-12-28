# opendal-service-aistore

[![CI](https://github.com/opendal-contrib/opendal-service-aistore/actions/workflows/ci.yml/badge.svg)](https://github.com/opendal-contrib/opendal-service-aistore/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://github.com/opendal-contrib/opendal-service-aistore/blob/main/LICENSE)

`opendal-service-aistore` provides access to [NVIDIA AIStore](https://github.com/NVIDIA/aistore) clusters via the native HTTP REST API v1 for applications built with [Apache OpenDAL™](https://opendal.apache.org/).

> **Note:** This project is maintained by members of the Apache OpenDAL™ community as a community-supported out-of-tree service under `opendal-contrib`. It is developed and released independently outside the Apache Software Foundation (ASF) release process. Apache OpenDAL, OpenDAL, and Apache are trademarks of the Apache Software Foundation.

## Supported Operations

- `stat`
- `read` (full and ranged reads)
- `write` (including empty objects, `Content-Type`, and `user_metadata` via `Ais-Custom-Md`)
- `delete`
- `copy`
- `list` (non-recursive, recursive, prefix filtering, and pagination)

## Use with `opendal-core`

Add `opendal-core`, `opendal-service-aistore`, and an HTTP transport crate such as `opendal-http-transport-reqwest`:

```toml
[dependencies]
opendal-core = "0.60"
opendal-http-transport-reqwest = "0.60"
opendal-service-aistore = { git = "https://github.com/opendal-contrib/opendal-service-aistore" }
```

Pass a configured `Aistore` builder to `Operator::new` and attach an HTTP transport in `OperationContext`:

```rust,no_run
use opendal_core::{HttpTransporter, OperationContext, Operator, OperatorRegistry, Result};
use opendal_http_transport_reqwest::ReqwestTransport;
use opendal_service_aistore::{Aistore, register_aistore_service};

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

fn register_for_uri() {
    register_aistore_service(OperatorRegistry::get());
}
```

`register_aistore_service` is only needed for scheme-driven construction through `Operator::from_uri` or `Operator::via_iter` (for example `aistore://127.0.0.1:8080/datasets/train?provider=ais`).

See the [`opendal-core` composition example](https://crates.io/crates/opendal-core) for attaching layers such as `RetryLayer` or custom executors.

## Configuration

| Option | Required | Default | Description |
| --- | --- | --- | --- |
| `endpoint` | Yes | - | Base URL of the AIStore proxy/gateway node (e.g. `http://127.0.0.1:8080`) |
| `bucket` | Yes | - | Bucket name in AIStore |
| `provider` | No | `ais` | Bucket provider (`ais`, `aws`, `gcp`, `azure`, `oci`) |
| `root` | No | `/` | Root directory within the bucket |
| `namespace` | No | - | Optional AIStore bucket namespace (e.g. `#ns` or `@uuid#ns`) |
| `token` | No | - | Optional JWT bearer token for AIStore AuthN |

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

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](https://github.com/opendal-contrib/opendal-service-aistore/blob/main/LICENSE).
