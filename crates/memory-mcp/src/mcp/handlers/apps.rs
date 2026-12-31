#![cfg_attr(not(feature = "mcp-apps"), allow(dead_code, unused_imports))]

use chrono::Utc;
use rmcp::ErrorData;
use rmcp::model::ResourceContents;
use rmcp::model::{
    ListResourceTemplatesResult, ListResourcesResult, ReadResourceRequestParams, ReadResourceResult,
};
use serde_json::{Value, json};

use super::super::error::ToolFailure;
use super::super::params::OpenAppParams;
use super::super::parsers::parse_datetime;
use super::super::resources::{
    APPS_INDEX_URI, app_root_payload, app_session_html_document, apps_index_payload,
    parse_app_root_uri, parse_app_session_uri,
};
use super::super::resources::{app_catalog_resources, app_resource_templates};
use super::super::response::OpenAppResult;
use super::super::session;
use super::MemoryMcp;
#[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
use crate::bootstrap::integration::provisioning_app_sessions::SessionSnapshot;
#[cfg(feature = "mcp-apps")]
use crate::service::apps::session::{AppSessionState, SessionLifetime, with_session_metadata};

pub(super) fn resource_not_found(uri: &str) -> ErrorData {
    ErrorData::resource_not_found("Resource not found", Some(json!({"uri": uri})))
}

#[cfg(feature = "mcp-apps")]
impl OpenAppParams {
    fn lifetime(&self) -> Result<SessionLifetime, ToolFailure> {
        SessionLifetime::new(Utc::now(), self.ttl_seconds).map_err(ToolFailure::from)
    }
}

#[cfg(test)]
pub(super) fn shallow_merge_object(
    target: &mut serde_json::Map<String, Value>,
    patch: &serde_json::Map<String, Value>,
) {
    for (key, value) in patch {
        target.insert(key.clone(), value.clone());
    }
}

#[cfg(test)]
pub(super) fn summarize_ingestion_review_items(items: &[Value]) -> Value {
    let mut pending = 0;
    let mut approved = 0;
    let mut rejected = 0;
    let mut edited = 0;

    for item in items {
        match item
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("pending")
        {
            "approved" => approved += 1,
            "rejected" => rejected += 1,
            "edited" => edited += 1,
            _ => pending += 1,
        }
    }

    json!({
        "total": items.len(),
        "pending": pending,
        "approved": approved,
        "rejected": rejected,
        "edited": edited,
        "committable": approved + edited,
    })
}

impl MemoryMcp {
    #[cfg(feature = "mcp-apps")]
    pub(super) fn list_resources_result() -> ListResourcesResult {
        ListResourcesResult::with_all_items(app_catalog_resources())
    }

    #[cfg(feature = "mcp-apps")]
    pub(super) fn list_resource_templates_result() -> ListResourceTemplatesResult {
        ListResourceTemplatesResult::with_all_items(app_resource_templates())
    }

    pub(super) fn normalize_public_app_name(app: &str) -> Option<&'static str> {
        match app {
            "inspector" | "memory_inspector" => Some("inspector"),
            "diff" | "temporal_diff" => Some("diff"),
            "ingestion_review" | "ingestion" => Some("ingestion_review"),
            "lifecycle" | "lifecycle_console" => Some("lifecycle"),
            "graph" | "graph_path" => Some("graph"),
            _ => None,
        }
    }

    #[cfg(feature = "mcp-apps")]
    pub(super) async fn session(&self, session_id: &str) -> Result<AppSessionState, ErrorData> {
        #[cfg(feature = "streamable-http")]
        if let Some(store) = self.durable_app_sessions.as_ref() {
            let tenant_id = self
                .tenant_id()
                .ok_or_else(|| Self::internal_error("durable app session has no tenant binding"))?;
            let view =
                crate::bootstrap::integration::provisioning_app_sessions::read_tenant_app_session(
                    store,
                    tenant_id,
                    session_id,
                    Utc::now(),
                )
                .await
                .map_err(crate::mcp::mcp_error)?
                .ok_or_else(|| Self::invalid_params("unknown or expired app session"))?;
            return Ok(AppSessionState {
                app: view.app,
                expires_at: Some(view.expires_at),
                payload: view.payload,
            });
        }
        self.session_manager.purge_expired().await;
        self.session_manager
            .get_valid(session_id)
            .await
            .map_err(crate::mcp::mcp_error)
    }

    #[cfg(feature = "mcp-apps")]
    pub(super) async fn create_session(
        &self,
        app: &str,
        lifetime: SessionLifetime,
        payload: Value,
    ) -> Result<OpenAppResult, ToolFailure> {
        #[cfg(feature = "streamable-http")]
        if let Some(store) = self.durable_app_sessions.as_ref() {
            let tenant = self
                .tenant
                .as_ref()
                .ok_or_else(|| Self::internal_error("durable app session has no tenant binding"))?;
            let tenant_id = tenant.id.as_str();
            let max_open_per_tenant = tenant.max_open_app_sessions;
            let record =
                crate::bootstrap::integration::provisioning_app_sessions::open_tenant_app_session(
                    store,
                    tenant_id,
                    crate::provisioning::api::OpenAppSessionCommand {
                        app: app.to_owned(),
                        payload: payload.clone(),
                        max_open_per_tenant,
                    },
                )
                .await
                .map_err(ToolFailure::from)?;
            return Ok(session::open_app_result(app, record.handle, payload));
        }
        let (session_id, fallback) = self.session_manager.create(app, lifetime, payload).await;
        Ok(session::open_app_result(app, session_id, fallback))
    }

    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    pub(super) async fn execute_durable_app_command(
        &self,
        session_id: &str,
        input: crate::service::AppCommandInput,
    ) -> Result<crate::mcp::response::AppCommandResult, ToolFailure> {
        let store = self
            .durable_app_sessions
            .as_ref()
            .ok_or_else(|| Self::internal_error("durable app session store is missing"))?;
        let tenant_id = self
            .tenant_id()
            .ok_or_else(|| Self::internal_error("durable app session has no tenant binding"))?;
        let record =
            crate::bootstrap::integration::provisioning_app_sessions::read_tenant_app_session(
                store,
                tenant_id,
                session_id,
                Utc::now(),
            )
            .await
            .map_err(ToolFailure::from)?
            .ok_or_else(|| Self::invalid_params("unknown or expired app session"))?;
        let snapshot = SessionSnapshot::new(store, tenant_id, session_id, record.version);
        let (outcome, update) = crate::service::apps::session_lifecycle::dispatch_command(
            crate::service::apps::dispatch::AppContext {
                service: &self.service,
                session_id,
                app: &record.app,
                payload: record.payload,
                review_claim: Some(&snapshot),
            },
            input,
        )
        .await?;
        if outcome.resource_uri.is_none() {
            snapshot.close(&record.app).await?;
        } else if let Some(payload) = update {
            crate::bootstrap::integration::provisioning_app_sessions::write_tenant_app_session(
                store,
                tenant_id,
                session_id,
                record.version,
                payload,
            )
            .await?;
        }
        Ok(outcome)
    }

    #[cfg(feature = "mcp-apps")]
    pub(super) async fn read_app_resource_payload(
        &self,
        app: &str,
        session_id: &str,
    ) -> Result<Value, ErrorData> {
        let session = self.session(session_id).await?;
        if session.app != app {
            return Err(Self::invalid_params(format!(
                "Session {session_id} belongs to {} but resource requested for {app}",
                session.app
            )));
        }

        if app == "lifecycle" {
            let view = self
                .lifecycle_payload()
                .await
                .map_err(|err| err.error_data().clone())?;
            return Ok(with_session_metadata(view, &session.payload));
        }
        if app == "graph" {
            let state = crate::knowledge::graph_traversal::GraphSessionState::from_payload(
                &session.payload,
            )
            .map_err(|_| resource_not_found(session_id))?;
            self.service
                .visible_graph()
                .check_session(&state, None)
                .await
                .map_err(|err| ToolFailure::from(err).error_data().clone())?;
        }
        if app == "ingestion_review" {
            let bundle: crate::memory::lifecycle_types::IngestionReviewBundle =
                serde::Deserialize::deserialize(&session.payload)
                    .map_err(|_| resource_not_found(session_id))?;
            crate::memory::ingestion_review::IngestionReviewDeps::from(self.service.as_ref())
                .ensure_visible(
                    bundle
                        .source
                        .draft_episode_id
                        .as_deref()
                        .into_iter()
                        .chain(bundle.items.iter().map(|item| item.source_episode.as_str())),
                )
                .await
                .map_err(|err| ToolFailure::from(err).error_data().clone())?;
        }
        if app == "inspector" {
            let target = &session.payload["target"];
            let unavailable = || resource_not_found(session_id);
            let payload = self
                .inspector_payload(
                    target["target_type"].as_str().ok_or_else(unavailable)?,
                    target["target_id"].as_str().ok_or_else(unavailable)?,
                    target["as_of"].as_str(),
                )
                .await
                .map_err(|err| err.error_data().clone())?;
            return Ok(with_session_metadata(payload, &session.payload));
        }
        if app == "diff" {
            return self.diff_payload(session.payload).await;
        }
        Ok(session.payload)
    }

    async fn inspector_payload(
        &self,
        target_type: &str,
        target_id: &str,
        as_of: Option<&str>,
    ) -> Result<Value, ToolFailure> {
        if as_of.is_some() {
            return Err(Self::invalid_params("Inspector shows current records. Omit as_of or use diff for historical comparisons.").into());
        }
        let namespace = self.service.namespace_for_port();
        let (record, record_namespace) = match target_type {
            "entity" => {
                let record = self
                    .service
                    .knowledge_graph_store()
                    .select_entity(target_id)
                    .await
                    .map_err(ToolFailure::from)?;
                (record, Some(namespace.clone()))
            }
            "fact" | "episode" => {
                let record = if target_type == "fact" {
                    self.service.find_fact_record(target_id).await?
                } else {
                    self.service.find_episode_record(target_id).await?
                };
                let sources = crate::memory::EpisodeContextStore::new(
                    self.service.db_client_for_port(),
                    namespace.clone(),
                );
                let visible = crate::memory::api::inspect_source_record(&sources, record).await?;
                (visible, Some(namespace.clone()))
            }
            other => {
                return Err(Self::invalid_params(format!(
                    "Unsupported inspector target_type: {other}"
                ))
                .into());
            }
        };

        let record = record.ok_or_else(|| {
            Self::invalid_params(format!(
                "Inspector target not found: {target_type} {target_id}"
            ))
        })?;

        Ok(json!({
            "target": {
                "target_type": target_type,
                "target_id": target_id,
                "as_of": as_of,
                "active_namespace": record_namespace.unwrap_or(namespace),
            },
            "record": record,
            "summary": {
                "found": true,
                "record_type": target_type,
                "field_count": record.as_object().map_or(0, serde_json::Map::len),
            }
        }))
    }

    pub(super) async fn lifecycle_payload(&self) -> Result<Value, ToolFailure> {
        serde_json::to_value(
            &crate::platform::lifecycle_runtime::handles_from(self.service.as_ref())
                .build_lifecycle_view()
                .await
                .map_err(ToolFailure::from)?,
        )
        .map_err(|error| ToolFailure::from(Self::internal_error(error.to_string())))
    }

    async fn graph_payload(
        &self,
        from_entity_id: &str,
        to_entity_id: &str,
        as_of: Option<&str>,
        max_depth: i32,
    ) -> Result<Value, ToolFailure> {
        let cutoff = match as_of {
            Some(raw) => parse_datetime(raw).ok_or_else(|| {
                Self::invalid_params("as_of must be an ISO 8601 timestamp with an offset.")
            })?,
            None => Utc::now(),
        };
        let store = self.service.visible_graph();
        crate::service::graph_payload(&store, from_entity_id, to_entity_id, cutoff, max_depth)
            .await
            .map_err(ToolFailure::from)
    }

    #[cfg(feature = "mcp-apps")]
    pub(super) async fn open_inspector_app(
        &self,
        params: &OpenAppParams,
    ) -> Result<OpenAppResult, ToolFailure> {
        let target_type = params
            .target_type
            .as_deref()
            .ok_or_else(|| Self::missing_app_field("inspector", "target_type"))?;
        let target_id = params
            .target_id
            .as_deref()
            .ok_or_else(|| Self::missing_app_field("inspector", "target_id"))?;
        let payload = self
            .inspector_payload(target_type, target_id, params.as_of.as_deref())
            .await?;
        let mut opened = self
            .create_session(
                "inspector",
                params.lifetime()?,
                json!({"target":payload["target"]}),
            )
            .await?;
        opened.fallback = with_session_metadata(payload, &opened.fallback);
        Ok(opened)
    }

    #[cfg(feature = "mcp-apps")]
    pub(super) async fn open_diff_app(
        &self,
        params: &OpenAppParams,
    ) -> Result<OpenAppResult, ToolFailure> {
        let as_of_left = params
            .as_of_left
            .as_deref()
            .ok_or_else(|| Self::missing_app_field("diff", "as_of_left"))?;
        let as_of_right = params
            .as_of_right
            .as_deref()
            .ok_or_else(|| Self::missing_app_field("diff", "as_of_right"))?;
        let target = crate::service::DiffTarget {
            target_type: params.target_type.clone().unwrap_or_else(|| {
                if params.target_id.is_some() {
                    "entity"
                } else {
                    "all"
                }
                .into()
            }),
            target_id: params.target_id.clone(),
        };
        match (target.target_type.as_str(), target.target_id.as_deref()) {
            ("all", None) => {}
            ("all", Some(_)) => {
                return Err(Self::invalid_params("Omit target_id for an all-record diff.").into());
            }
            (kind @ ("entity" | "episode" | "fact"), Some(id)) => {
                crate::storage::require_record_kind(id, kind)?
            }
            ("entity" | "episode" | "fact", None) => {
                return Err(Self::missing_app_field("diff", "target_id").into());
            }
            _ => {
                return Err(Self::invalid_params(
                    "Use all, entity, fact or episode for target_type.",
                )
                .into());
            }
        }
        let time_axis = params.time_axis.as_deref().unwrap_or("valid");
        if !matches!(time_axis, "valid" | "ingested") {
            return Err(Self::invalid_params("Use valid or ingested for time_axis.").into());
        }
        let range = crate::service::DiffViewRange {
            as_of_left: parse_datetime(as_of_left).ok_or_else(|| {
                Self::invalid_params("`as_of_left` must be a valid ISO 8601 timestamp")
            })?,
            as_of_right: parse_datetime(as_of_right).ok_or_else(|| {
                Self::invalid_params("`as_of_right` must be a valid ISO 8601 timestamp")
            })?,
            time_axis: time_axis.to_owned(),
        };
        let state = json!({"target":target,"range":range,"exports":[]});
        let payload = self.diff_payload(state.clone()).await?;
        let mut opened = self
            .create_session("diff", params.lifetime()?, state)
            .await?;
        opened.fallback = with_session_metadata(payload, &opened.fallback);
        Ok(opened)
    }

    #[cfg(feature = "mcp-apps")]
    async fn diff_payload(&self, mut state: Value) -> Result<Value, ErrorData> {
        let invalid = |_| Self::internal_error("invalid diff session");
        let target: crate::service::DiffTarget =
            serde_json::from_value(state["target"].clone()).map_err(invalid)?;
        let range: crate::service::DiffViewRange =
            serde_json::from_value(state["range"].clone()).map_err(invalid)?;
        let db = self.service.db_client_for_port();
        let ns = self.service.namespace_for_port();
        let diff = crate::memory::api::visible_diff(
            crate::storage::BoundDbClient::new(db, ns),
            crate::service::DiffRequest {
                target_type: target.target_type,
                target_id: target.target_id,
                as_of_left: range.as_of_left,
                as_of_right: range.as_of_right,
                time_axis: range.time_axis,
            },
        )
        .await
        .map_err(crate::mcp::mcp_error)?;
        state["changes"] = json!(diff.changes);
        state["summary"] = json!(diff.summary);
        Ok(state)
    }

    #[cfg(feature = "mcp-apps")]
    pub(super) async fn open_ingestion_review_app(
        &self,
        params: &OpenAppParams,
    ) -> Result<OpenAppResult, ToolFailure> {
        let lifetime = params.lifetime()?;
        let bundle = crate::memory::ingestion_review::prepare_ingestion_review(
            &crate::memory::ingestion_review::IngestionReviewDeps::from(self.service.as_ref()),
            crate::service::PrepareIngestionReviewRequest {
                source_text: params.source_text.clone(),
                draft_episode_id: params.draft_episode_id.clone(),
            },
        )
        .await
        .map_err(ToolFailure::from)?;
        let payload = serde_json::to_value(&bundle)
            .map_err(|error| Self::internal_error(error.to_string()))?;
        self.create_session("ingestion_review", lifetime, payload)
            .await
    }

    #[cfg(feature = "mcp-apps")]
    pub(super) async fn open_lifecycle_app(
        &self,
        params: &OpenAppParams,
    ) -> Result<OpenAppResult, ToolFailure> {
        let payload = self.lifecycle_payload().await?;
        self.create_session("lifecycle", params.lifetime()?, payload)
            .await
    }

    #[cfg(feature = "mcp-apps")]
    pub(super) async fn open_graph_app(
        &self,
        params: &OpenAppParams,
    ) -> Result<OpenAppResult, ToolFailure> {
        let from_entity_id = params
            .from_entity_id
            .as_deref()
            .ok_or_else(|| Self::missing_app_field("graph", "from_entity_id"))?;
        let to_entity_id = params
            .to_entity_id
            .as_deref()
            .ok_or_else(|| Self::missing_app_field("graph", "to_entity_id"))?;
        let payload = self
            .graph_payload(
                from_entity_id,
                to_entity_id,
                params.as_of.as_deref(),
                params.max_depth.unwrap_or(4).max(1),
            )
            .await?;
        self.create_session("graph", params.lifetime()?, payload)
            .await
    }

    pub(super) async fn read_resource_result(
        &self,
        request: ReadResourceRequestParams,
    ) -> Result<ReadResourceResult, ErrorData> {
        #[cfg(not(feature = "mcp-apps"))]
        {
            Err(resource_not_found(&request.uri))
        }

        #[cfg(feature = "mcp-apps")]
        {
            if request.uri == APPS_INDEX_URI {
                let body = serde_json::to_string_pretty(&apps_index_payload())
                    .map_err(|error| Self::internal_error(error.to_string()))?;

                return Ok(ReadResourceResult::new(vec![
                    ResourceContents::text(body, request.uri).with_mime_type("application/json"),
                ]));
            }

            if let Some(app) = parse_app_root_uri(&request.uri) {
                let payload =
                    app_root_payload(&app).ok_or_else(|| resource_not_found(&request.uri))?;
                let body = serde_json::to_string_pretty(&payload)
                    .map_err(|error| Self::internal_error(error.to_string()))?;

                return Ok(ReadResourceResult::new(vec![
                    ResourceContents::text(body, request.uri).with_mime_type("application/json"),
                ]));
            }

            if let Some((app, session_id)) = parse_app_session_uri(&request.uri) {
                let payload = self
                    .read_app_resource_payload(&app, &session_id)
                    .await
                    .map_err(|error| {
                        if error.code == rmcp::model::ErrorCode::INVALID_PARAMS {
                            resource_not_found(&request.uri)
                        } else {
                            error
                        }
                    })?;
                let body = app_session_html_document(&app, &payload);

                return Ok(ReadResourceResult::new(vec![
                    ResourceContents::text(body, request.uri).with_mime_type("text/html"),
                ]));
            }

            Err(resource_not_found(&request.uri))
        }
    }
}
