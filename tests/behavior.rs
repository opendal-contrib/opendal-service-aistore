// Copyright 2026 opendal-contrib authors
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use std::collections::BTreeSet;
use std::env;

use opendal_core::{
    EntryMode, ErrorKind, Executor, HttpTransporter, OperationContext, Operator, OperatorRegistry,
    Result,
};
use opendal_executor_tokio::TokioExecutor;
use opendal_http_transport_reqwest::ReqwestTransport;
use opendal_layer_retry::RetryLayer;
use opendal_service_aistore::{Aistore, register_aistore_service};
use uuid::Uuid;

fn test_operator() -> Result<(Operator, String)> {
    let endpoint = env::var("OPENDAL_AISTORE_ENDPOINT")
        .expect("OPENDAL_AISTORE_ENDPOINT must be set to run behavior tests");
    let bucket = env::var("OPENDAL_AISTORE_BUCKET")
        .expect("OPENDAL_AISTORE_BUCKET must be set to run behavior tests");
    let provider = env::var("OPENDAL_AISTORE_PROVIDER").unwrap_or_else(|_| "ais".to_string());
    let base_root = env::var("OPENDAL_AISTORE_ROOT").unwrap_or_else(|_| "/".to_string());
    let run_root = format!("{}/{}/", base_root.trim_end_matches('/'), Uuid::new_v4());

    let mut builder = Aistore::default()
        .endpoint(&endpoint)
        .bucket(&bucket)
        .provider(&provider)
        .root(&run_root);

    if let Ok(ns) = env::var("OPENDAL_AISTORE_NAMESPACE")
        && !ns.is_empty()
    {
        builder = builder.namespace(&ns);
    }
    if let Ok(token) = env::var("OPENDAL_AISTORE_TOKEN")
        && !token.is_empty()
    {
        builder = builder.token(&token);
    }

    let context = OperationContext::new()
        .with_http_transport(HttpTransporter::new(ReqwestTransport::default()))
        .with_executor(Executor::with(TokioExecutor::default()));

    let op = Operator::new(builder)?
        .with_context(context)
        .layer(RetryLayer::default());

    Ok((op, run_root))
}

#[tokio::test]
#[ignore = "requires a running AIStore cluster (set OPENDAL_AISTORE_ENDPOINT and OPENDAL_AISTORE_BUCKET)"]
async fn stat_read_write_and_metadata() -> Result<()> {
    let (op, _root) = test_operator()?;

    // Root stat always succeeds as a directory.
    let root_meta = op.stat("/").await?;
    assert_eq!(root_meta.mode(), EntryMode::DIR);

    // Missing object returns NotFound.
    let err = op.stat("missing.txt").await.unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotFound);

    // Write with content_type and user_metadata.
    let path = "dir/a b?#+.txt";
    let payload = b"hello nvidia aistore";
    op.write_with(path, payload.as_slice())
        .content_type("text/plain")
        .user_metadata([
            ("owner".to_string(), "opendal".to_string()),
            ("env".to_string(), "ci".to_string()),
        ])
        .await?;

    let meta = op.stat(path).await?;
    assert_eq!(meta.mode(), EntryMode::FILE);
    assert_eq!(meta.content_length(), payload.len() as u64);
    assert_eq!(meta.content_type(), Some("text/plain"));
    let user_meta = meta
        .user_metadata()
        .expect("user_metadata should roundtrip");
    assert_eq!(user_meta.get("owner"), Some("opendal"));
    assert_eq!(user_meta.get("env"), Some("ci"));

    // Virtual directory stat (via SimulateLayer) and missing directory stat.
    let dir_meta = op.stat("dir/").await?;
    assert_eq!(dir_meta.mode(), EntryMode::DIR);
    assert_eq!(
        op.stat("missing-dir/").await.unwrap_err().kind(),
        ErrorKind::NotFound
    );

    // Full read and ranged read.
    let full = op.read(path).await?;
    assert_eq!(full.to_bytes().as_ref(), payload);

    let slice = op.read_with(path).range(6..12).await?;
    assert_eq!(slice.to_bytes().as_ref(), b"nvidia");

    // Empty file write and overwrite.
    op.write("empty.bin", Vec::<u8>::new()).await?;
    let empty_meta = op.stat("empty.bin").await?;
    assert_eq!(empty_meta.content_length(), 0);
    assert!(op.read("empty.bin").await?.is_empty());

    op.write("empty.bin", b"updated".as_slice()).await?;
    assert_eq!(op.read("empty.bin").await?.to_bytes().as_ref(), b"updated");

    // Directory path guards.
    assert_eq!(
        op.read("dir/").await.unwrap_err().kind(),
        ErrorKind::IsADirectory
    );
    assert_eq!(
        op.write("dir/", b"x".as_slice()).await.unwrap_err().kind(),
        ErrorKind::IsADirectory
    );

    op.delete(path).await?;
    op.delete("empty.bin").await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires a running AIStore cluster (set OPENDAL_AISTORE_ENDPOINT and OPENDAL_AISTORE_BUCKET)"]
async fn delete_is_idempotent_and_handles_dir_paths() -> Result<()> {
    let (op, _root) = test_operator()?;

    op.write("to-delete.txt", b"temp".as_slice()).await?;
    op.delete("to-delete.txt").await?;
    assert_eq!(
        op.stat("to-delete.txt").await.unwrap_err().kind(),
        ErrorKind::NotFound
    );

    // Deleting a non-existent object and a trailing-slash directory path both succeed.
    op.delete("to-delete.txt").await?;
    op.delete("virtual-dir/").await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires a running AIStore cluster (set OPENDAL_AISTORE_ENDPOINT and OPENDAL_AISTORE_BUCKET)"]
async fn copy_roundtrip_and_error_cases() -> Result<()> {
    let (op, _root) = test_operator()?;

    op.write("src.txt", b"copy-me".as_slice()).await?;
    op.copy("src.txt", "dst.txt").await?;
    assert_eq!(op.read("dst.txt").await?.to_bytes().as_ref(), b"copy-me");

    // Overwrite existing destination.
    op.write("src.txt", b"copy-me-v2".as_slice()).await?;
    op.copy("src.txt", "dst.txt").await?;
    assert_eq!(op.read("dst.txt").await?.to_bytes().as_ref(), b"copy-me-v2");

    // Error contracts.
    assert_eq!(
        op.copy("missing.txt", "dst.txt").await.unwrap_err().kind(),
        ErrorKind::NotFound
    );
    assert_eq!(
        op.copy("src.txt", "src.txt").await.unwrap_err().kind(),
        ErrorKind::IsSameFile
    );
    assert_eq!(
        op.copy("dir/", "dst.txt").await.unwrap_err().kind(),
        ErrorKind::IsADirectory
    );

    op.delete("src.txt").await?;
    op.delete("dst.txt").await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires a running AIStore cluster (set OPENDAL_AISTORE_ENDPOINT and OPENDAL_AISTORE_BUCKET)"]
async fn list_non_recursive_recursive_prefix_and_paginated() -> Result<()> {
    let (op, _root) = test_operator()?;

    let files = ["a/1.txt", "a/2.txt", "a/sub/3.txt", "ab.txt", "b.txt"];
    for f in files {
        op.write(f, f.as_bytes()).await?;
    }

    // Non-recursive root listing.
    let top: BTreeSet<String> = op
        .list("")
        .await?
        .into_iter()
        .map(|e| e.path().to_string())
        .filter(|p| p != "/")
        .collect();
    assert_eq!(
        top,
        BTreeSet::from(["a/".to_string(), "ab.txt".to_string(), "b.txt".to_string()])
    );

    // Non-recursive partial prefix listing.
    let prefix_a: BTreeSet<String> = op
        .list("a")
        .await?
        .into_iter()
        .map(|e| e.path().to_string())
        .collect();
    assert_eq!(
        prefix_a,
        BTreeSet::from(["a/".to_string(), "ab.txt".to_string()])
    );

    // Recursive listing with partial prefix must include both `a/...` and `ab.txt`.
    let recursive_prefix_a: BTreeSet<String> = op
        .list_with("a")
        .recursive(true)
        .await?
        .into_iter()
        .filter(|e| e.metadata().is_file())
        .map(|e| e.path().to_string())
        .collect();
    assert_eq!(
        recursive_prefix_a,
        BTreeSet::from([
            "a/1.txt".to_string(),
            "a/2.txt".to_string(),
            "a/sub/3.txt".to_string(),
            "ab.txt".to_string(),
        ])
    );

    // Trailing `*` prefix must be matched literally, not treated as a wildcard.
    op.write("report.csv", b"csv".as_slice()).await?;
    op.write("report*1.txt", b"star".as_slice()).await?;
    let literal_star: BTreeSet<String> = op
        .list_with("report*")
        .recursive(true)
        .await?
        .into_iter()
        .map(|e| e.path().to_string())
        .collect();
    assert_eq!(literal_star, BTreeSet::from(["report*1.txt".to_string()]));
    op.delete("report.csv").await?;
    op.delete("report*1.txt").await?;

    // Recursive listing with pagination (limit=2) and no `atime` mapped to `last_modified`.
    let recursive_entries = op.list_with("").recursive(true).limit(2).await?;
    for entry in &recursive_entries {
        assert_eq!(entry.metadata().last_modified(), None);
    }
    let recursive: BTreeSet<String> = recursive_entries
        .into_iter()
        .filter(|e| e.metadata().is_file())
        .map(|e| e.path().to_string())
        .collect();
    assert_eq!(
        recursive,
        files
            .iter()
            .map(|s| (*s).to_string())
            .collect::<BTreeSet<_>>()
    );

    // Parent directory segments must be rejected rather than resolved by HTTP URL parsing.
    assert_eq!(
        op.read("a/../b.txt").await.unwrap_err().kind(),
        ErrorKind::Unsupported
    );
    assert_eq!(
        op.delete("a/../b.txt").await.unwrap_err().kind(),
        ErrorKind::Unsupported
    );
    assert_eq!(op.read("b.txt").await?.to_bytes().as_ref(), b"b.txt");

    // Listing a file path with a trailing slash should return empty, not a 500 error.
    let file_as_dir = op.list("b.txt/").await?;
    assert!(file_as_dir.is_empty());

    for f in files {
        op.delete(f).await?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires a running AIStore cluster (set OPENDAL_AISTORE_ENDPOINT and OPENDAL_AISTORE_BUCKET)"]
async fn uri_registration_roundtrip() -> Result<()> {
    let endpoint = env::var("OPENDAL_AISTORE_ENDPOINT")
        .expect("OPENDAL_AISTORE_ENDPOINT must be set to run behavior tests");
    let bucket = env::var("OPENDAL_AISTORE_BUCKET")
        .expect("OPENDAL_AISTORE_BUCKET must be set to run behavior tests");
    let provider = env::var("OPENDAL_AISTORE_PROVIDER").unwrap_or_else(|_| "ais".to_string());

    let authority = endpoint
        .strip_prefix("http://")
        .or_else(|| endpoint.strip_prefix("https://"))
        .expect("endpoint must start with http:// or https://")
        .trim_end_matches('/');

    register_aistore_service(OperatorRegistry::get());
    let run_id = Uuid::new_v4();
    let uri = format!("aistore://{authority}/{bucket}/{run_id}?provider={provider}");

    let context = OperationContext::new()
        .with_http_transport(HttpTransporter::new(ReqwestTransport::default()))
        .with_executor(Executor::with(TokioExecutor::default()));

    let op = Operator::from_uri(uri)?.with_context(context);
    op.write("hello.txt", b"via-uri".as_slice()).await?;
    assert_eq!(op.read("hello.txt").await?.to_bytes().as_ref(), b"via-uri");
    op.delete("hello.txt").await?;
    Ok(())
}
