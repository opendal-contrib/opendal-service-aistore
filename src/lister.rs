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

use std::sync::Arc;

use http::StatusCode;

use super::core::AistoreCore;
use super::core::ENTRY_IS_DIR;
use super::core::ListObjectEntry;
use super::core::ListObjectsMsg;
use super::core::ListObjectsResponse;
use super::core::parse_error;
use opendal_core::raw::oio::Entry;
use opendal_core::raw::*;
use opendal_core::*;

pub struct AistoreLister {
    core: Arc<AistoreCore>,
    ctx: OperationContext,
    path: String,
    limit: Option<usize>,
    recursive: bool,
}

impl AistoreLister {
    pub(super) fn new(
        core: Arc<AistoreCore>,
        ctx: OperationContext,
        path: &str,
        limit: Option<usize>,
        recursive: bool,
    ) -> Self {
        Self {
            core,
            ctx,
            path: path.to_string(),
            limit: limit.map(|n| n.clamp(1, 1000)),
            recursive,
        }
    }
}

impl oio::PageList for AistoreLister {
    async fn next_page(&self, ctx: &mut oio::PageContext) -> Result<()> {
        let (uuid, continuation_token) = decode_page_token(&ctx.token);

        let (query_path, filter_prefix) = plan_list_query(&self.path);

        let abs_prefix = if query_path == "/" || query_path.is_empty() {
            build_absolute_path(&self.core.root, "")
        } else {
            build_absolute_path(&self.core.root, query_path)
        };

        let msg = ListObjectsMsg::new(
            abs_prefix,
            uuid,
            continuation_token,
            self.limit,
            self.recursive,
        );

        let resp = self.core.list_page(&self.ctx, &msg).await?;
        if !resp.status().is_success() {
            // When an object exists at `foo` and a caller lists or stats `foo/`,
            // AIStore's POSIX mountpath walker fails with 500 `cannot Walk non-directory`.
            // Treat that as an absent directory (zero entries).
            if is_walk_non_directory_error(resp.status(), query_path, &resp.body().to_bytes()) {
                ctx.done = true;
                ctx.token.clear();
                return Ok(());
            }
            return Err(parse_error(ServiceOperation("ListObjects"), resp));
        }

        let page: ListObjectsResponse = serde_json::from_slice(&resp.into_body().to_bytes())
            .map_err(new_json_deserialize_error)?;

        if page.continuation_token.is_empty() {
            ctx.done = true;
            ctx.token.clear();
        } else {
            ctx.token = encode_page_token(&page.uuid, &page.continuation_token);
        }

        for item in page.entries {
            let Some((mut rel_path, meta)) = entry_into_parts(&self.core.root, item) else {
                continue;
            };
            if rel_path.is_empty() {
                rel_path = "/".to_string();
            }
            if filter_prefix && !rel_path.starts_with(&self.path) {
                continue;
            }
            ctx.entries.push_back(Entry::new(&rel_path, meta));
        }

        Ok(())
    }
}

/// Compute the AIStore query path and whether entries must be filtered locally
/// against `path`.
///
/// AIStore's mountpath walker can narrow a partial prefix (without trailing
/// `/`) to an existing directory (omitting sibling keys like `ab.txt` when
/// `a/1.txt` exists) and strips a trailing `*` from prefixes (matching
/// `report.csv` for `report*`). Querying the parent directory for partial
/// prefixes and filtering relative paths locally enforces literal prefix
/// semantics in both recursive and non-recursive listings.
fn plan_list_query(path: &str) -> (&str, bool) {
    if path.is_empty() || path == "/" {
        (path, false)
    } else if !path.ends_with('/') {
        (get_parent(path), true)
    } else {
        (path, true)
    }
}

fn is_walk_non_directory_error(status: StatusCode, query_path: &str, body: &[u8]) -> bool {
    status == StatusCode::INTERNAL_SERVER_ERROR
        && query_path.ends_with('/')
        && String::from_utf8_lossy(body)
            .to_ascii_lowercase()
            .contains("cannot walk non-directory")
}

fn entry_into_parts(root: &str, item: ListObjectEntry) -> Option<(String, Metadata)> {
    let is_dir = (item.flags & ENTRY_IS_DIR) != 0 || item.name.ends_with('/');
    let root_prefix = &root[1..];
    let normalized_name = item.name.trim_start_matches('/');
    if !normalized_name.starts_with(root_prefix) {
        return None;
    }

    let mut rel_path = build_relative_path(root, &item.name);

    let mut meta = if is_dir {
        if !rel_path.is_empty() && !rel_path.ends_with('/') {
            rel_path.push('/');
        }
        MetadataBuilder::dir()
    } else {
        MetadataBuilder::file(item.size)
    };

    if let Some(version) = item.version
        && !version.is_empty()
    {
        meta.version(version);
    }

    Some((rel_path, meta.build()))
}

fn encode_page_token(uuid: &str, continuation_token: &str) -> String {
    format!("{uuid}\n{continuation_token}")
}

fn decode_page_token(token: &str) -> (String, String) {
    if token.is_empty() {
        return (String::new(), String::new());
    }
    match token.split_once('\n') {
        Some((uuid, cont)) => (uuid.to_string(), cont.to_string()),
        None => (String::new(), token.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_list_query_uses_parent_for_partial_and_wildcard_prefixes() {
        assert_eq!(plan_list_query(""), ("", false));
        assert_eq!(plan_list_query("/"), ("/", false));
        assert_eq!(plan_list_query("dir/"), ("dir/", true));
        assert_eq!(plan_list_query("a"), ("/", true));
        assert_eq!(plan_list_query("dir/a"), ("dir/", true));
        assert_eq!(plan_list_query("report*"), ("/", true));
        assert_eq!(plan_list_query("dir/report*"), ("dir/", true));
    }

    #[test]
    fn detects_aistore_v52_walk_non_directory_error_case_insensitively() {
        let body = br#"{"status":500,"message":"cannot Walk non-directory: /ais/disk0/@ais/test/%ob/b.txt"}"#;
        assert!(is_walk_non_directory_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "b.txt/",
            body
        ));
        assert!(!is_walk_non_directory_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "b.txt",
            body
        ));
        assert!(!is_walk_non_directory_error(
            StatusCode::BAD_REQUEST,
            "b.txt/",
            body
        ));
    }

    #[test]
    fn entry_into_parts_omits_atime_as_last_modified() {
        let item: ListObjectEntry = serde_json::from_str(
            r#"{"name":"root/a/1.txt","size":"42","atime":"2026-12-28T13:00:00Z","version":"1","flags":64}"#,
        )
        .unwrap();

        let (rel, meta) = entry_into_parts("/root/", item).unwrap();
        assert_eq!(rel, "a/1.txt");
        assert_eq!(meta.content_length(), 42);
        assert_eq!(meta.version(), Some("1"));
        assert_eq!(meta.last_modified(), None);
    }
}
