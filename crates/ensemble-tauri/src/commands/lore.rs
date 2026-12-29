use crate::error::{AppError, AppResult};
use crate::state::AppState;
use ensemble_core::{
    Ao3Project, LoreEntity, LoreGraph, LoreGraphNode, LoreHistoryEvent, LoreManager,
};
use serde::Serialize;
use tauri::State;
use uuid::Uuid;

const MAX_NOTE_PREVIEW_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoreEntityDto {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub tags: Vec<String>,
    pub associated_characters: Vec<String>,
    pub chapters_referenced: Vec<i32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoreHistoryEventDto {
    pub id: String,
    pub title: String,
    pub era_or_date: String,
    pub summary: String,
    pub impact: String,
    pub involved_entities: Vec<String>,
    pub story_chapter: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoreConflictDto {
    pub id: String,
    pub title: String,
    pub description: String,
    pub severity: String,
    pub status: String,
    pub chapter_a: i32,
    pub chapter_b: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoreGraphNodeDto {
    pub id: String,
    pub label: String,
    pub node_type: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub shape: String,
    pub color: String,
    pub lore_id: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoreGraphConnectorDto {
    pub id: String,
    pub from_id: String,
    pub to_id: String,
    pub label: String,
    pub style: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoreGraphDto {
    pub title: String,
    pub nodes: Vec<LoreGraphNodeDto>,
    pub connectors: Vec<LoreGraphConnectorDto>,
    pub raw_dsl: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoreGraphEntryDto {
    pub key: String,
    pub file_name: String,
    pub title: String,
    pub node_count: usize,
    pub connector_count: usize,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgenticNoteFileDto {
    pub scope: String,
    pub agent_name: Option<String>,
    pub path: String,
    pub content: String,
    pub size_bytes: usize,
    pub is_binary: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgenticHistoryItemDto {
    pub id: String,
    pub timestamp: String,
    pub agent_name: String,
    pub model: String,
    pub role: String,
    pub action: String,
    pub summary: String,
    pub chapter_index: i32,
    pub word_count_delta: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoreWorkspaceDto {
    pub entities: Vec<LoreEntityDto>,
    pub history_events: Vec<LoreHistoryEventDto>,
    pub conflicts: Vec<LoreConflictDto>,
    pub graph: LoreGraphDto,
    pub graphs: Vec<LoreGraphEntryDto>,
    pub active_graph_key: String,
    pub agentic_notes: Vec<AgenticNoteFileDto>,
    pub agentic_history: Vec<AgenticHistoryItemDto>,
}

fn sanitize_graph_key(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_ext = if trimmed.len() >= 5 && trimmed[trimmed.len() - 5..].eq_ignore_ascii_case(".grph") {
        &trimmed[..trimmed.len() - 5]
    } else {
        trimmed
    };
    let mut cleaned = String::new();
    let mut prev_sep = false;
    for ch in without_ext.to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            cleaned.push(ch);
            prev_sep = false;
        } else if (ch == '_' || ch == '-' || ch.is_whitespace()) && !cleaned.is_empty() && !prev_sep {
            cleaned.push(if ch == '-' { '-' } else { '_' });
            prev_sep = true;
        }
    }
    let final_key = cleaned.trim_matches(['_', '-']);
    if final_key.is_empty() || final_key == "data" {
        "data".to_string()
    } else {
        final_key.to_string()
    }
}

fn resolve_graph_mut<'a>(lore: &'a mut LoreManager, key: &str) -> AppResult<&'a mut LoreGraph> {
    if key == "data" {
        Ok(&mut lore.default_graph)
    } else {
        lore.named_graphs
            .get_mut(key)
            .ok_or_else(|| AppError::Validation(format!("Lore graph '{key}' not found.")))
    }
}

fn decode_note_bytes(bytes: &[u8]) -> (String, bool) {
    if bytes.contains(&0) {
        return (String::new(), true);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => {
            if text.len() <= MAX_NOTE_PREVIEW_BYTES {
                (text.to_string(), false)
            } else {
                let mut end = MAX_NOTE_PREVIEW_BYTES;
                while end > 0 && !text.is_char_boundary(end) {
                    end -= 1;
                }
                (
                    format!("{}\n\n[Truncated at 512 KiB for preview]", &text[..end]),
                    false,
                )
            }
        }
        Err(_) => (String::new(), true),
    }
}

fn build_agentic_notes(proj: &Ao3Project) -> Vec<AgenticNoteFileDto> {
    let mut notes = Vec::new();
    for (path, bytes) in proj.agentic_data.shared_files() {
        let (content, is_binary) = decode_note_bytes(bytes);
        notes.push(AgenticNoteFileDto {
            scope: "shared".to_string(),
            agent_name: None,
            path: path.clone(),
            content,
            size_bytes: bytes.len(),
            is_binary,
        });
    }
    for agent in proj.agentic_data.agent_names() {
        for path in proj.agentic_data.agent_file_list(&agent) {
            if let Some(bytes) = proj.agentic_data.agent_file(&agent, &path) {
                let (content, is_binary) = decode_note_bytes(bytes);
                notes.push(AgenticNoteFileDto {
                    scope: "agent".to_string(),
                    agent_name: Some(agent.clone()),
                    path,
                    content,
                    size_bytes: bytes.len(),
                    is_binary,
                });
            }
        }
    }
    notes
}

fn build_agentic_history(proj: &Ao3Project) -> Vec<AgenticHistoryItemDto> {
    proj.agentic_data
        .history_entries()
        .iter()
        .rev()
        .take(100)
        .map(|entry| AgenticHistoryItemDto {
            id: entry.id.clone(),
            timestamp: entry.timestamp.to_rfc3339(),
            agent_name: entry.agent_name.clone(),
            model: entry.model.clone(),
            role: entry.role.clone(),
            action: entry.action.clone(),
            summary: entry.summary.clone(),
            chapter_index: entry.chapter_index,
            word_count_delta: entry.word_count_delta,
        })
        .collect()
}

fn map_lore_workspace(proj: &Ao3Project, requested_graph_key: Option<&str>) -> LoreWorkspaceDto {
    let lore = &proj.lore;
    let entities = lore
        .entities
        .iter()
        .map(|e| LoreEntityDto {
            id: e.id.clone(),
            name: e.name.clone(),
            category: e.category.clone(),
            description: e.description.clone(),
            tags: e.tags.clone(),
            associated_characters: e.associated_characters.clone(),
            chapters_referenced: e.chapters_referenced.clone(),
        })
        .collect();

    let history_events = lore
        .history_events
        .iter()
        .map(|h| LoreHistoryEventDto {
            id: h.id.clone(),
            title: h.title.clone(),
            era_or_date: h.era_or_date.clone(),
            summary: h.summary.clone(),
            impact: h.impact.clone(),
            involved_entities: h.involved_entities.clone(),
            story_chapter: h.story_chapter,
        })
        .collect();

    let conflicts = lore
        .conflicts
        .iter()
        .map(|c| LoreConflictDto {
            id: c.id.clone(),
            title: c.title.clone(),
            description: c.description.clone(),
            severity: c.severity.clone(),
            status: c.status.clone(),
            chapter_a: c.chapter_a,
            chapter_b: c.chapter_b,
        })
        .collect();

    let mut graphs = vec![LoreGraphEntryDto {
        key: "data".to_string(),
        file_name: "data.grph".to_string(),
        title: lore.default_graph.title.clone(),
        node_count: lore.default_graph.nodes.len(),
        connector_count: lore.default_graph.connectors.len(),
        is_default: true,
    }];
    for (key, named) in &lore.named_graphs {
        graphs.push(LoreGraphEntryDto {
            key: key.clone(),
            file_name: format!("{key}.grph"),
            title: named.title.clone(),
            node_count: named.nodes.len(),
            connector_count: named.connectors.len(),
            is_default: false,
        });
    }

    let candidate_key = requested_graph_key
        .map(sanitize_graph_key)
        .unwrap_or_else(|| "data".to_string());
    let (active_graph_key, g) = if let Some(found) = lore.graph(&candidate_key) {
        (candidate_key, found)
    } else {
        ("data".to_string(), &lore.default_graph)
    };

    let nodes = g
        .nodes
        .iter()
        .map(|n| LoreGraphNodeDto {
            id: n.id.clone(),
            label: n.label.clone(),
            node_type: n.node_type.clone(),
            x: n.x,
            y: n.y,
            width: n.width,
            height: n.height,
            shape: n.shape.clone(),
            color: n.color.clone(),
            lore_id: n.lore_id.clone(),
            notes: n.notes.clone(),
        })
        .collect();

    let connectors = g
        .connectors
        .iter()
        .map(|c| LoreGraphConnectorDto {
            id: c.id.clone(),
            from_id: c.from_node_id.clone(),
            to_id: c.to_node_id.clone(),
            label: c.label.clone(),
            style: c.arrow_type.clone(),
        })
        .collect();

    LoreWorkspaceDto {
        entities,
        history_events,
        conflicts,
        graph: LoreGraphDto {
            title: g.title.clone(),
            nodes,
            connectors,
            raw_dsl: g.to_dsl(),
        },
        graphs,
        active_graph_key,
        agentic_notes: build_agentic_notes(proj),
        agentic_history: build_agentic_history(proj),
    }
}

#[tauri::command]
pub fn get_lore_workspace(
    graph_key: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    state
        .handler
        .with_project(|proj| map_lore_workspace(proj, graph_key.as_deref()))
        .ok_or(AppError::NoActiveProject)
}

#[tauri::command]
pub fn add_lore_entity(
    name: String,
    category: String,
    description: String,
    tags: Vec<String>,
    graph_key: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err(AppError::Validation(
            "Lore entity name cannot be empty".to_string(),
        ));
    }

    let clean_category = if category.trim().is_empty() {
        "Concept".to_string()
    } else {
        category.trim().to_string()
    };

    let clean_tags: Vec<String> = tags
        .into_iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();

    let entity = LoreEntity {
        id: format!("ent-{}", &Uuid::new_v4().simple().to_string()[..12]),
        name: trimmed_name.to_string(),
        category: clean_category,
        description: description.trim().to_string(),
        tags: clean_tags,
        ..Default::default()
    };

    state
        .handler
        .with_project_mut(|proj| {
            proj.lore.add_or_update_entity(entity);
            proj.mark_dirty_by("user");
            map_lore_workspace(proj, graph_key.as_deref())
        })
        .ok_or(AppError::NoActiveProject)
}

#[tauri::command]
pub fn delete_lore_entity(
    id: String,
    graph_key: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    state
        .handler
        .with_project_mut(|proj| {
            if proj.lore.remove_entity(&id) {
                proj.mark_dirty_by("user");
            }
            map_lore_workspace(proj, graph_key.as_deref())
        })
        .ok_or(AppError::NoActiveProject)
}

#[tauri::command]
pub fn add_lore_history_event(
    title: String,
    era_or_date: String,
    summary: String,
    impact: String,
    graph_key: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    let trimmed_title = title.trim();
    if trimmed_title.is_empty() {
        return Err(AppError::Validation(
            "History event title cannot be empty".to_string(),
        ));
    }

    state
        .handler
        .with_project_mut(|proj| {
            let event = LoreHistoryEvent {
                id: format!("hist-{}", &Uuid::new_v4().simple().to_string()[..12]),
                title: trimmed_title.to_string(),
                era_or_date: era_or_date.trim().to_string(),
                summary: summary.trim().to_string(),
                impact: impact.trim().to_string(),
                story_chapter: (proj.active_chapter_index + 1) as i32,
                ..Default::default()
            };
            proj.lore.add_or_update_history_event(event);
            proj.mark_dirty_by("user");
            map_lore_workspace(proj, graph_key.as_deref())
        })
        .ok_or(AppError::NoActiveProject)
}

#[tauri::command]
pub fn create_lore_graph(
    name: String,
    title: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    let raw_trimmed = name.trim();
    if raw_trimmed.is_empty() {
        return Err(AppError::Validation(
            "Graph file name cannot be empty.".to_string(),
        ));
    }
    let key = sanitize_graph_key(raw_trimmed);
    if key == "data" {
        return Err(AppError::Validation(
            "Choose a name other than 'data' (reserved for the default graph).".to_string(),
        ));
    }

    let clean_title = title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| {
            key.split(['_', '-'])
                .filter(|s| !s.is_empty())
                .map(|word| {
                    let mut chars = word.chars();
                    match chars.next() {
                        Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                        None => String::new(),
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        });

    let result = state
        .handler
        .with_project_mut(|proj| {
            if proj.lore.named_graphs.contains_key(&key) {
                return Err(AppError::Validation(format!(
                    "Lore graph '{key}.grph' already exists."
                )));
            }
            let mut graph = LoreGraph::new();
            graph.title = clean_title;
            proj.lore.named_graphs.insert(key.clone(), graph);
            proj.mark_dirty_by("user");
            Ok(map_lore_workspace(proj, Some(&key)))
        })
        .ok_or(AppError::NoActiveProject)?;

    result
}

#[tauri::command]
pub fn delete_lore_graph(
    graph_key: String,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    let key = sanitize_graph_key(&graph_key);
    if key == "data" {
        return Err(AppError::Validation(
            "The default graph (data.grph) cannot be deleted.".to_string(),
        ));
    }
    let result = state
        .handler
        .with_project_mut(|proj| {
            if proj.lore.named_graphs.remove(&key).is_none() {
                return Err(AppError::Validation(format!(
                    "Lore graph '{key}.grph' does not exist."
                )));
            }
            proj.mark_dirty_by("user");
            Ok(map_lore_workspace(proj, Some("data")))
        })
        .ok_or(AppError::NoActiveProject)?;

    result
}

#[tauri::command]
pub fn delete_agentic_note(
    scope: String,
    path: String,
    agent_name: Option<String>,
    graph_key: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    let clean_path = path.trim();
    if clean_path.is_empty() {
        return Err(AppError::Validation(
            "Note path cannot be empty.".to_string(),
        ));
    }

    let result = state
        .handler
        .with_project_mut(|proj| {
            let removed = match scope.trim().to_ascii_lowercase().as_str() {
                "shared" => proj.agentic_data.remove_shared_file(clean_path),
                "agent" => {
                    let Some(agent) = agent_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    else {
                        return Err(AppError::Validation(
                            "Agent name is required when deleting an agent-scoped note.".to_string(),
                        ));
                    };
                    proj.agentic_data.remove_agent_file(agent, clean_path)
                }
                other => {
                    return Err(AppError::Validation(format!(
                        "Unsupported agentic note scope '{other}'."
                    )));
                }
            };
            if removed {
                proj.mark_dirty_by("user");
            }
            Ok(map_lore_workspace(proj, graph_key.as_deref()))
        })
        .ok_or(AppError::NoActiveProject)?;

    result
}

#[tauri::command]
pub fn update_lore_graph_dsl(
    dsl: String,
    graph_key: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    let mut parsed_graph = LoreGraph::new();
    parsed_graph
        .from_dsl(&dsl)
        .map_err(AppError::Validation)?;
    let key = graph_key
        .as_deref()
        .map(sanitize_graph_key)
        .unwrap_or_else(|| "data".to_string());

    state
        .handler
        .with_project_mut(|proj| {
            if key == "data" {
                proj.lore.default_graph = parsed_graph;
            } else {
                proj.lore.named_graphs.insert(key.clone(), parsed_graph);
            }
            proj.mark_dirty_by("user");
            map_lore_workspace(proj, Some(&key))
        })
        .ok_or(AppError::NoActiveProject)
}

fn sanitize_dsl_string(raw: &str) -> String {
    raw.trim().replace('"', "'")
}

fn sanitize_node_id(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' {
                c
            } else if c.is_whitespace() {
                '_'
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '_' || c == '-' || c == '.');
    if trimmed.is_empty() {
        format!("node_{}", &Uuid::new_v4().simple().to_string()[..8])
    } else {
        trimmed.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn upsert_lore_graph_node(
    id: Option<String>,
    label: String,
    node_type: String,
    x: f64,
    y: f64,
    color: Option<String>,
    notes: Option<String>,
    lore_id: Option<String>,
    graph_key: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    let clean_label = sanitize_dsl_string(&label);
    if clean_label.is_empty() {
        return Err(AppError::Validation("Node label cannot be empty".to_string()));
    }

    let clean_type = node_type.trim().to_ascii_lowercase();
    let final_type = if LoreGraph::is_valid_node_type(&clean_type) {
        clean_type
    } else {
        "concept".to_string()
    };

    let clean_color = color
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty() && LoreGraph::is_valid_hex_or_named_color(c))
        .unwrap_or_else(|| "#3b82f6".to_string());

    let clean_notes = notes.map(|n| sanitize_dsl_string(&n)).unwrap_or_default();
    let clean_lore_id = lore_id.map(|l| sanitize_dsl_string(&l)).unwrap_or_default();

    let requested_id = id
        .map(|raw| raw.trim().to_string())
        .filter(|raw| !raw.is_empty());
    let key = graph_key
        .as_deref()
        .map(sanitize_graph_key)
        .unwrap_or_else(|| "data".to_string());

    let result = state
        .handler
        .with_project_mut(|proj| {
            let graph = resolve_graph_mut(&mut proj.lore, &key)?;
            let node_id = match requested_id {
                Some(existing_or_custom) => sanitize_node_id(&existing_or_custom),
                None => {
                    let base = sanitize_node_id(&clean_label.to_ascii_lowercase());
                    let mut candidate = base.clone();
                    let mut suffix = 2;
                    while graph.find_node(&candidate).is_some() {
                        candidate = format!("{}_{}", base, suffix);
                        suffix += 1;
                    }
                    candidate
                }
            };

            let existing = graph.find_node(&node_id).cloned();
            let mut node = existing.unwrap_or_else(LoreGraphNode::default);
            node.id = node_id;
            node.label = clean_label;
            node.node_type = final_type;
            node.x = if x.is_finite() { (x * 10.0).round() / 10.0 } else { node.x };
            node.y = if y.is_finite() { (y * 10.0).round() / 10.0 } else { node.y };
            node.color = clean_color;
            node.notes = clean_notes;
            node.lore_id = clean_lore_id;

            graph.add_or_update_node(node);
            proj.mark_dirty_by("user");
            Ok(map_lore_workspace(proj, Some(&key)))
        })
        .ok_or(AppError::NoActiveProject)?;

    result
}

#[tauri::command]
pub fn move_lore_graph_node(
    id: String,
    x: f64,
    y: f64,
    graph_key: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    if !x.is_finite() || !y.is_finite() {
        return Err(AppError::Validation("Node coordinates must be finite numbers".to_string()));
    }
    let rx = (x * 10.0).round() / 10.0;
    let ry = (y * 10.0).round() / 10.0;
    let key = graph_key
        .as_deref()
        .map(sanitize_graph_key)
        .unwrap_or_else(|| "data".to_string());

    let result = state
        .handler
        .with_project_mut(|proj| {
            let graph = resolve_graph_mut(&mut proj.lore, &key)?;
            if graph.find_node(&id).is_some() {
                graph.update_node_position(&id, rx, ry);
                proj.mark_dirty_by("user");
            }
            Ok(map_lore_workspace(proj, Some(&key)))
        })
        .ok_or(AppError::NoActiveProject)?;

    result
}

#[tauri::command]
pub fn delete_lore_graph_node(
    id: String,
    graph_key: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    let key = graph_key
        .as_deref()
        .map(sanitize_graph_key)
        .unwrap_or_else(|| "data".to_string());

    let result = state
        .handler
        .with_project_mut(|proj| {
            let graph = resolve_graph_mut(&mut proj.lore, &key)?;
            if graph.remove_node(&id) {
                proj.mark_dirty_by("user");
            }
            Ok(map_lore_workspace(proj, Some(&key)))
        })
        .ok_or(AppError::NoActiveProject)?;

    result
}

#[tauri::command]
pub fn connect_lore_graph_nodes(
    from_id: String,
    to_id: String,
    arrow: String,
    label: String,
    graph_key: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    if from_id == to_id {
        return Err(AppError::Validation(
            "Select two distinct nodes to create a connection".to_string(),
        ));
    }
    let clean_arrow = if LoreGraph::is_valid_arrow_type(arrow.trim()) {
        arrow.trim().to_string()
    } else {
        "->".to_string()
    };
    let clean_label = sanitize_dsl_string(&label);
    let key = graph_key
        .as_deref()
        .map(sanitize_graph_key)
        .unwrap_or_else(|| "data".to_string());

    let result = state
        .handler
        .with_project_mut(|proj| {
            let graph = resolve_graph_mut(&mut proj.lore, &key)?;
            if graph.find_node(&from_id).is_none() || graph.find_node(&to_id).is_none() {
                return Err(AppError::Validation(
                    "Both source and target nodes must exist in the Lore Graph".to_string(),
                ));
            }
            graph.connect_nodes(&from_id, &to_id, &clean_arrow, &clean_label, "solid", "#94a3b8");
            proj.mark_dirty_by("user");
            Ok(map_lore_workspace(proj, Some(&key)))
        })
        .ok_or(AppError::NoActiveProject)?;

    result
}

#[tauri::command]
pub fn delete_lore_graph_connector(
    id: String,
    graph_key: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    let key = graph_key
        .as_deref()
        .map(sanitize_graph_key)
        .unwrap_or_else(|| "data".to_string());

    let result = state
        .handler
        .with_project_mut(|proj| {
            let graph = resolve_graph_mut(&mut proj.lore, &key)?;
            if graph.remove_connector(&id) {
                proj.mark_dirty_by("user");
            }
            Ok(map_lore_workspace(proj, Some(&key)))
        })
        .ok_or(AppError::NoActiveProject)?;

    result
}

#[tauri::command]
pub fn auto_layout_lore_graph(
    graph_key: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<LoreWorkspaceDto> {
    let key = graph_key
        .as_deref()
        .map(sanitize_graph_key)
        .unwrap_or_else(|| "data".to_string());

    let result = state
        .handler
        .with_project_mut(|proj| {
            let graph = resolve_graph_mut(&mut proj.lore, &key)?;
            graph.auto_layout();
            proj.mark_dirty_by("user");
            Ok(map_lore_workspace(proj, Some(&key)))
        })
        .ok_or(AppError::NoActiveProject)?;

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_graph_key_handles_extensions_and_reserved_default() {
        assert_eq!(sanitize_graph_key(""), "data");
        assert_eq!(sanitize_graph_key("DATA.grph"), "data");
        assert_eq!(sanitize_graph_key("Seirai Tsurumi.grph"), "seirai_tsurumi");
        assert_eq!(sanitize_graph_key("  act-2 / climax  "), "act-2_climax");
    }

    #[test]
    fn map_lore_workspace_exposes_named_graphs_and_agentic_notes() {
        let mut proj = Ao3Project::new();
        let mut g = LoreGraph::new();
        g.title = "Seirai to Tsurumi".to_string();
        g.add_or_update_node(LoreGraphNode {
            id: "ichika".to_string(),
            label: "Ichika".to_string(),
            node_type: "character".to_string(),
            ..Default::default()
        });
        proj.lore.named_graphs.insert("seirai_tsurumi".to_string(), g);
        proj.agentic_data
            .set_shared_file("character_notes.md", b"# Notes\nShared continuity.".to_vec())
            .expect("shared note");
        proj.agentic_data
            .set_agent_file("critic", "draft_log.md", b"Agent note.".to_vec())
            .expect("agent note");
        proj.agentic_data
            .set_shared_file("bin.dat", vec![0, 1, 2, 3])
            .expect("binary note");

        let dto = map_lore_workspace(&proj, Some("seirai_tsurumi"));
        assert_eq!(dto.active_graph_key, "seirai_tsurumi");
        assert_eq!(dto.graphs.len(), 2);
        assert_eq!(dto.graphs[0].key, "data");
        assert!(dto.graphs[0].is_default);
        assert_eq!(dto.graphs[1].key, "seirai_tsurumi");
        assert_eq!(dto.graphs[1].file_name, "seirai_tsurumi.grph");
        assert_eq!(dto.graph.nodes.len(), 1);
        assert_eq!(dto.graph.nodes[0].id, "ichika");

        assert_eq!(dto.agentic_notes.len(), 3);
        let shared = dto.agentic_notes.iter().find(|n| n.path == "character_notes.md").expect("shared");
        assert_eq!(shared.scope, "shared");
        assert!(!shared.is_binary);
        assert!(shared.content.contains("Shared continuity"));

        let bin = dto.agentic_notes.iter().find(|n| n.path == "bin.dat").expect("bin");
        assert!(bin.is_binary);
        assert!(bin.content.is_empty());

        let agent = dto.agentic_notes.iter().find(|n| n.path == "draft_log.md").expect("agent");
        assert_eq!(agent.scope, "agent");
        assert_eq!(agent.agent_name.as_deref(), Some("critic"));
        assert!(!dto.agentic_history.is_empty());
    }
}
