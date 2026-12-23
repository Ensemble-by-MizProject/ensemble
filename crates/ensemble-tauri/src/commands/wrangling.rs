use crate::error::{AppError, AppResult};
use crate::state::AppState;
use chrono::Utc;
use ensemble_net::wrangling::{
    fetch_wrangling_manifest_for_tag, probe_latest_wrangling_release_tag_optional,
    LoadedWranglingIndex, WranglingCacheStore, WranglingSuggestion, WranglingTagKind,
    WranglingTotals, DEFAULT_WRANGLING_REPO_NAME, DEFAULT_WRANGLING_REPO_OWNER,
    WRANGLING_ISSUE_URL,
};
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WranglingCacheStatusDto {
    pub source: String,
    pub installed_tag: Option<String>,
    pub latest_available_tag: Option<String>,
    pub update_available: bool,
    pub last_checked_at: Option<String>,
    pub last_synced_at: Option<String>,
    pub cache_bytes: u64,
    pub shard_count: usize,
    pub totals: WranglingTotals,
    pub issue_request_url: String,
    pub repository: String,
}

fn build_status_dto(index: &LoadedWranglingIndex) -> WranglingCacheStatusDto {
    let update_available = match (
        index.installed_tag.as_deref(),
        index.latest_available_tag.as_deref(),
    ) {
        (Some(inst), Some(latest)) => inst != latest,
        (None, Some(_)) => true,
        _ => false,
    };
    WranglingCacheStatusDto {
        source: index.source.clone(),
        installed_tag: index.installed_tag.clone(),
        latest_available_tag: index.latest_available_tag.clone(),
        update_available,
        last_checked_at: index.last_checked_at.clone(),
        last_synced_at: index.last_synced_at.clone(),
        cache_bytes: index.cache_bytes,
        shard_count: index.shard_count,
        totals: index.totals(),
        issue_request_url: WRANGLING_ISSUE_URL.to_string(),
        repository: format!(
            "{}/{}",
            DEFAULT_WRANGLING_REPO_OWNER, DEFAULT_WRANGLING_REPO_NAME
        ),
    }
}

#[tauri::command]
pub fn get_wrangling_cache_status(state: State<'_, AppState>) -> AppResult<WranglingCacheStatusDto> {
    let idx = state.wrangling_index.lock();
    Ok(build_status_dto(&idx))
}

#[tauri::command]
pub async fn check_wrangling_updates(
    state: State<'_, AppState>,
) -> AppResult<WranglingCacheStatusDto> {
    let discovered_opt = probe_latest_wrangling_release_tag_optional(
        DEFAULT_WRANGLING_REPO_OWNER,
        DEFAULT_WRANGLING_REPO_NAME,
    )
    .await
    .map_err(AppError::Network)?;

    let resolved_tag = match discovered_opt {
        None => None,
        Some(discovered) => match fetch_wrangling_manifest_for_tag(
            DEFAULT_WRANGLING_REPO_OWNER,
            DEFAULT_WRANGLING_REPO_NAME,
            &discovered.tag,
        )
        .await
        {
            Ok(_) => Some(discovered.tag),
            Err(err) if err.contains("HTTP 404") => None,
            Err(err) => return Err(AppError::Network(err)),
        },
    };

    let now = Utc::now().to_rfc3339();
    let store = WranglingCacheStore::open_default();
    let mut meta = store.load_meta();
    meta.latest_available_tag = resolved_tag.clone();
    meta.last_checked_at = Some(now.clone());
    meta.last_error = None;
    store.save_meta(&meta).map_err(AppError::Project)?;

    let mut idx = state.wrangling_index.lock();
    idx.latest_available_tag = resolved_tag;
    idx.last_checked_at = Some(now);
    Ok(build_status_dto(&idx))
}

#[tauri::command]
pub async fn sync_wrangling_cache(
    state: State<'_, AppState>,
) -> AppResult<WranglingCacheStatusDto> {
    let discovered_opt = probe_latest_wrangling_release_tag_optional(
        DEFAULT_WRANGLING_REPO_OWNER,
        DEFAULT_WRANGLING_REPO_NAME,
    )
    .await
    .map_err(AppError::Network)?;
    if discovered_opt.is_none() {
        return Err(AppError::Validation(
            "No public wrangling release tag (vX.Y.Z) has been published yet. Ensemble will continue using the built-in starter dataset."
                .to_string(),
        ));
    }

    let store = WranglingCacheStore::open_default();
    let fresh = store
        .sync_from_github_release(DEFAULT_WRANGLING_REPO_OWNER, DEFAULT_WRANGLING_REPO_NAME)
        .await
        .map_err(AppError::Network)?;

    let dto = build_status_dto(&fresh);
    *state.wrangling_index.lock() = fresh;
    Ok(dto)
}

#[tauri::command]
pub fn clear_wrangling_cache(state: State<'_, AppState>) -> AppResult<WranglingCacheStatusDto> {
    let store = WranglingCacheStore::open_default();
    store.clear().map_err(AppError::Project)?;
    let starter = LoadedWranglingIndex::load_bundled_starter();
    let dto = build_status_dto(&starter);
    *state.wrangling_index.lock() = starter;
    Ok(dto)
}

#[tauri::command]
pub fn search_wrangling_tags(
    kind: String,
    query: String,
    fandoms: Option<Vec<String>>,
    limit: Option<usize>,
    characters: Option<Vec<String>>,
    state: State<'_, AppState>,
) -> AppResult<Vec<WranglingSuggestion>> {
    let parsed_kind = WranglingTagKind::from_category(&kind)
        .ok_or_else(|| AppError::Validation(format!("Invalid wrangling tag kind '{}'.", kind)))?;
    let ctx = fandoms.unwrap_or_default();
    let char_ctx = characters.unwrap_or_default();
    let max_items = limit.unwrap_or(15).clamp(1, 40);
    let idx = state.wrangling_index.lock();
    Ok(idx.search_with_context(parsed_kind, &query, &ctx, &char_ctx, max_items))
}
