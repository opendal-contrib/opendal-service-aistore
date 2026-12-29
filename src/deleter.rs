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
use super::core::parse_error;
use super::core::validate_object_path;
use opendal_core::raw::*;
use opendal_core::*;

pub struct AistoreDeleter {
    core: Arc<AistoreCore>,
    ctx: OperationContext,
}

impl AistoreDeleter {
    pub(super) fn new(core: Arc<AistoreCore>, ctx: OperationContext) -> Self {
        Self { core, ctx }
    }
}

impl oio::OneShotDelete for AistoreDeleter {
    async fn delete_once(&self, path: String, _args: OpDelete) -> Result<()> {
        validate_object_path(&path)?;

        // AIStore has no directory objects and rejects trailing '/' names.
        if path.ends_with('/') {
            return Ok(());
        }

        let resp = self.core.delete(&self.ctx, &path).await?;
        match resp.status() {
            status if status.is_success() || status == StatusCode::NOT_FOUND => Ok(()),
            _ => Err(parse_error(ServiceOperation("DeleteObject"), resp)),
        }
    }
}
