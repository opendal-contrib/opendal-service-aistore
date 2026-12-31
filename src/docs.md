## Capabilities

Depending on its configuration and the backing system, this service can expose:

- [ ] ~~create_dir~~
- [x] stat
- [x] read
- [x] write
- [x] delete
- [x] list
- [x] copy
- [ ] ~~rename~~
- [ ] ~~presign~~

Inspect the effective capability set with [`opendal_core::Operator::info`] and
[`opendal_core::OperatorInfo::capability`] after building an operator.

## Notes

- **Gateway redirects.** AIStore gateways redirect single-object datapath requests (`GET`, `HEAD`, `PUT`, `DELETE`, `COPY`) to storage target nodes via HTTP `301` or `307` redirects. Clients must be able to reach both the configured gateway `endpoint` and the advertised public addresses of storage targets in the AIStore cluster.
- **Endpoint and authentication.** `endpoint` must be an `http` or `https` base URL without userinfo, query, fragment, whitespace, control characters or backslashes. An optional `token` is sent as an `Authorization: Bearer` header. Configuration `Debug` output omits the token and redacts endpoint secrets.
- **Bucket providers and namespaces.** By default `provider` targets native `ais` buckets. Set `provider` (`aws`, `gcp`, `azure`, `oci`) and optional `namespace` (`#ns` or `@uuid#ns`) to address remote or namespaced buckets cached by AIStore.
- **Writes.** `write` is a single HTTP `PUT`, supports empty objects, and does not support multipart or resumable writes. When `Content-Type` is configured, it is sent in the `Content-Type` header and stored in `Ais-Custom-Md` as `Content-Type=<value>`; because `Ais-Custom-Md` uses `=` as an unescaped separator, a `Content-Type` containing `=` is rejected with `ErrorKind::Unsupported`.
- **Metadata.** Use `Operator::stat` to retrieve object metadata such as content type, ETag, last-modified, `Ais-Version`, and custom metadata when AIStore returns it. `Operator::read` returns only a `Buffer`, not metadata. A `Reader` from `Operator::reader` caches complete object metadata observed during a successful read; `Reader::metadata()` returns `None` until that read has observed the complete object size (`Content-Length` on a full response or the total size in `Content-Range` on a `206 Partial Content` response), and stream `metadata()` returns `ErrorKind::Unsupported` when the response cannot provide complete metadata.
- **Custom metadata.** OpenDAL `user_metadata` entries are persisted in AIStore's `Ais-Custom-Md` header under the `opendal-user-meta-` key prefix. Keys and values containing `=` are rejected with `ErrorKind::Unsupported`.
- **Folders and paths.** AIStore stores flat object keys and rejects object names ending in `/`. There are no standalone directory objects: `create_dir` is unsupported, virtual folders exist while they contain at least one object, and deleting a folder path succeeds without sending a request. The backend's own `stat` reports a directory only for `/` and returns `NotFound` for every valid non-root path ending in `/`. With the default `auto-simulate` feature of `opendal-core` 0.60 (or an explicit `SimulateLayer`), OpenDAL simulates directory `stat` with a one-entry listing: `stat` returns `DIR` when the virtual folder contains an object and `NotFound` otherwise. Read, write and copy reject directory paths with `ErrorKind::IsADirectory`. The service path validator rejects `.` and `..` segments with `ErrorKind::Unsupported` to prevent HTTP URL normalization from targeting another object. `Operator` 0.60 path normalization runs before the service: it removes `.` segments, so `delete("a/./b")` addresses `a/b`, and preserves `..` segments, which the service rejects.
- **Reads.** Full and ranged reads are supported. A ranged read requires AIStore to respond with HTTP `206 Partial Content`; a `200 OK` response is rejected with `ErrorKind::Unexpected` instead of returning the whole object.
- **Listing.** Recursive and non-recursive listings support literal prefix filtering and pagination; page sizes are clamped to 1–1000. `list_with_start_after` is not advertised because AIStore only supports `start_after` for native `ais`, `aws`, and `gcp` providers and rejects it for other remote bucket providers. Listing entries include size and optional version metadata; `last_modified` is not mapped from list responses.
- **Copy and delete.** `copy` is a single-object server-side copy; directory paths and copying a path to itself are rejected. `delete` sends one request per object deletion, treats missing objects as already deleted, and treats directory paths as a no-op.
- **Unsupported operations.** `create_dir`, `rename`, `presign`, `list_with_start_after`, multipart writes, and conditional operations are not supported.

## Configuration

Use [`crate::AistoreConfig`] for serializable configuration and this builder's methods for direct construction.

## Example

### Via Builder

```rust,no_run
use opendal_core::HttpTransporter;
use opendal_core::OperationContext;
use opendal_core::Operator;
use opendal_core::Result;
use opendal_http_transport_reqwest::ReqwestTransport;
use opendal_service_aistore::Aistore;

#[tokio::main]
async fn main() -> Result<()> {
    let builder = Aistore::default()
        .endpoint("http://127.0.0.1:8080")
        .bucket("datasets")
        .provider("ais")
        .root("/train/");

    let context = OperationContext::new()
        .with_http_transport(HttpTransporter::new(ReqwestTransport::default()));

    let op: Operator = Operator::new(builder)?.with_context(context);
    let _ = op;
    Ok(())
}
```

### Via URI

`Operator::new` does not require registration. To build an operator from a URI
with `Operator::from_uri` or `Operator::via_iter`, register the `aistore` scheme
with the process-wide [`opendal_core::OperatorRegistry`] first:

```rust,no_run
use opendal_core::HttpTransporter;
use opendal_core::OperationContext;
use opendal_core::Operator;
use opendal_core::OperatorRegistry;
use opendal_core::Result;
use opendal_http_transport_reqwest::ReqwestTransport;
use opendal_service_aistore::register_aistore_service;

fn main() -> Result<()> {
    register_aistore_service(OperatorRegistry::get());

    let context = OperationContext::new()
        .with_http_transport(HttpTransporter::new(ReqwestTransport::default()));

    let op = Operator::from_uri("aistore://127.0.0.1:8080/datasets/train?provider=ais")?
        .with_context(context);
    let _ = op;
    Ok(())
}
```
