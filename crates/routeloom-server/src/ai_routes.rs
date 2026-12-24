//! HTTP handlers for BYO-AI configuration, connectivity tests, live Grill Q&A,
//! and the maieutic Art Direction rebound API.

use std::sync::Arc;
use std::time::Instant;

use axum::extract::State;
use axum::Json;
use routeloom_model::{ExpressivenessLevel, PageGrillQuestion, PageIaBlueprint, SurfaceId};
use routeloom_ports::AiRequest;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ai_providers::{ensure_ai_allowed, AiProviderKind, StoredAiConfig};
use crate::error::ServerError;
use crate::state::AppState;

/// Sanitized AI configuration response returned by `GET` / `PUT /api/ai/config`.
/// Never exposes raw API key values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct AiConfigResponse {
    pub provider_kind: AiProviderKind,
    pub base_url: String,
    pub model: String,
    pub api_key_env: String,
    pub cli_binary: String,
    pub cli_args: Vec<String>,
    pub api_key_present: bool,
    pub offline: bool,
    pub no_ai: bool,
    pub effective_enabled: bool,
}

impl AiConfigResponse {
    fn from_state(cfg: StoredAiConfig, state: &AppState) -> Self {
        let api_key_present = cfg.api_key_present();
        let configured = cfg.provider_kind != AiProviderKind::None;
        let effective_enabled = configured && !state.offline && !state.no_ai;
        Self {
            provider_kind: cfg.provider_kind,
            base_url: cfg.base_url.unwrap_or_default(),
            model: cfg.model.unwrap_or_default(),
            api_key_env: cfg.api_key_env.unwrap_or_default(),
            cli_binary: cfg.cli_binary.unwrap_or_default(),
            cli_args: cfg.cli_args,
            api_key_present,
            offline: state.offline,
            no_ai: state.no_ai,
            effective_enabled,
        }
    }
}

/// Response returned by `POST /api/ai/test`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiTestResponse {
    pub ok: bool,
    pub provider: String,
    pub model: Option<String>,
    pub latency_ms: u64,
    pub message: String,
    pub response_preview: Option<String>,
}

/// Request payload for `POST /api/ai/grill`.
#[derive(Debug, Clone, Deserialize)]
pub struct AiGrillRequest {
    pub surface_id: String,
}

/// Response payload for `POST /api/ai/grill`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiGrillResponse {
    pub surface_id: SurfaceId,
    pub source: String,
    pub provider: String,
    pub questions: Vec<PageGrillQuestion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Sliders steering the Art Direction rebound axes (`0..=100`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtDirectionSliders {
    #[serde(default = "default_slider")]
    pub calm_to_spectacular: u8,
    #[serde(default = "default_slider")]
    pub warm_to_surgical: u8,
    #[serde(default = "default_slider")]
    pub editorial_to_app: u8,
}

impl Default for ArtDirectionSliders {
    fn default() -> Self {
        Self {
            calm_to_spectacular: 50,
            warm_to_surgical: 50,
            editorial_to_app: 50,
        }
    }
}

const fn default_slider() -> u8 {
    50
}

fn default_door() -> String {
    "guided".to_owned()
}

/// Request payload for `POST /api/ai/art-direction`.
#[derive(Debug, Clone, Deserialize)]
pub struct AiArtDirectionRequest {
    #[serde(default)]
    pub surface_id: Option<String>,
    #[serde(default = "default_door")]
    pub door: String,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub rejected_directions: Vec<String>,
    #[serde(default)]
    pub sliders: ArtDirectionSliders,
    #[serde(default)]
    pub reference_urls: Vec<String>,
}

/// Resolved color palette tokens for an Art Direction proposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtDirectionPalette {
    pub bg: String,
    pub surface: String,
    #[serde(default)]
    pub card: String,
    pub ink: String,
    pub muted: String,
    pub accent: String,
    #[serde(default)]
    pub accent_ink: String,
    pub border: String,
}

/// Typography pairing for an Art Direction proposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtDirectionTypography {
    pub display: String,
    pub body: String,
    pub mono: String,
    pub scale: String,
}

/// Motion spec for an Art Direction proposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtDirectionMotion {
    pub style: String,
    pub duration_ms_min: u32,
    pub duration_ms_max: u32,
    pub easing: String,
    pub reduced_motion_fallback: bool,
}

/// Single polarized Art Direction proposal returned by `POST /api/ai/art-direction`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtDirectionProposal {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub rationale: String,
    pub palette: ArtDirectionPalette,
    pub typography: ArtDirectionTypography,
    #[serde(default)]
    pub font_pairing: String,
    pub layout: String,
    pub motion: ArtDirectionMotion,
    #[serde(default)]
    pub motion_ms: u32,
    pub expressiveness: ExpressivenessLevel,
    #[serde(default)]
    pub contrasts_with: Vec<String>,
    #[serde(default)]
    pub fixes_rejected: String,
}

/// Response payload for `POST /api/ai/art-direction`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiArtDirectionResponse {
    pub source: String,
    pub provider: String,
    pub summary: String,
    pub rebound_note: String,
    pub rebound_explanation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub directions: Vec<ArtDirectionProposal>,
}

/// `GET /api/ai/config` — returns sanitized off-repo AI provider config + flags.
pub async fn get_ai_config(State(state): State<Arc<AppState>>) -> Json<AiConfigResponse> {
    let cfg = state.ai_config.load();
    Json(AiConfigResponse::from_state(cfg, &state))
}

/// `PUT /api/ai/config` — validates and persists off-repo AI provider config.
pub async fn put_ai_config(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<StoredAiConfig>,
) -> Result<Json<AiConfigResponse>, ServerError> {
    let saved = state.ai_config.save(&payload)?;
    Ok(Json(AiConfigResponse::from_state(saved, &state)))
}

/// `POST /api/ai/test` — sends a minimal prompt to the configured BYO-AI provider.
pub async fn post_ai_test(State(state): State<Arc<AppState>>) -> Json<AiTestResponse> {
    let started = Instant::now();
    if let Err(err) = ensure_ai_allowed(state.offline, state.no_ai) {
        return Json(AiTestResponse {
            ok: false,
            provider: "none".to_owned(),
            model: None,
            latency_ms: elapsed_ms(started),
            message: err.to_string(),
            response_preview: None,
        });
    }

    let cfg = state.ai_config.load();
    let provider = match cfg.build_provider(state.offline, state.no_ai) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return Json(AiTestResponse {
                ok: false,
                provider: "none".to_owned(),
                model: None,
                latency_ms: elapsed_ms(started),
                message: "No AI provider configured. Set provider_kind via PUT /api/ai/config."
                    .to_owned(),
                response_preview: None,
            });
        }
        Err(err) => {
            return Json(AiTestResponse {
                ok: false,
                provider: "invalid".to_owned(),
                model: cfg.model,
                latency_ms: elapsed_ms(started),
                message: err.to_string(),
                response_preview: None,
            });
        }
    };

    let req = AiRequest {
        system: "You are a connectivity probe. Reply with exactly: OK".to_owned(),
        prompt: "Ping".to_owned(),
        max_tokens: 16,
    };
    let provider_name = provider.provider_name().to_owned();
    let model = provider.model().map(ToOwned::to_owned);

    match provider.complete_async(&req).await {
        Ok(resp) => {
            let preview = resp.text.trim().chars().take(120).collect::<String>();
            Json(AiTestResponse {
                ok: true,
                provider: resp.provider,
                model,
                latency_ms: elapsed_ms(started),
                message: "Provider responded successfully.".to_owned(),
                response_preview: Some(preview),
            })
        }
        Err(err) => Json(AiTestResponse {
            ok: false,
            provider: provider_name,
            model,
            latency_ms: elapsed_ms(started),
            message: err.to_string(),
            response_preview: None,
        }),
    }
}

/// `POST /api/ai/grill` — builds real context from `PageIaBlueprint` and invokes the configured
/// BYO-AI provider, falling back cleanly to deterministic graph questions if unavailable.
pub async fn post_ai_grill(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AiGrillRequest>,
) -> Result<Json<AiGrillResponse>, ServerError> {
    let surface_id: SurfaceId = req.surface_id.parse()?;
    let blueprint = {
        let guard = state
            .graph
            .read()
            .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
        guard.analyze_page_ia(&surface_id)?
    };

    if let Err(err) = ensure_ai_allowed(state.offline, state.no_ai) {
        return Ok(Json(deterministic_grill_response(
            surface_id,
            &blueprint,
            Some(err.to_string()),
        )));
    }

    let cfg = state.ai_config.load();
    let provider = match cfg.build_provider(state.offline, state.no_ai) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return Ok(Json(deterministic_grill_response(
                surface_id,
                &blueprint,
                Some(
                    "No AI provider configured; using deterministic blueprint questions."
                        .to_owned(),
                ),
            )));
        }
        Err(err) => {
            return Ok(Json(deterministic_grill_response(
                surface_id,
                &blueprint,
                Some(format!(
                    "AI config invalid ({err}); using deterministic fallback."
                )),
            )));
        }
    };

    let ai_req = AiRequest {
        system: "You are a principal product designer and information architect. \
Return ONLY a valid JSON array of 4 to 6 sharp, non-generic critique questions for the given screen blueprint. \
Each element MUST have string fields: \"id\", \"category\", \"question\", \"context\"."
            .to_owned(),
        prompt: format_blueprint_prompt(&blueprint),
        max_tokens: 900,
    };

    match provider.complete_async(&ai_req).await {
        Ok(resp) => match parse_grill_questions(&resp.text) {
            Some(questions) if !questions.is_empty() => Ok(Json(AiGrillResponse {
                surface_id,
                source: "ai".to_owned(),
                provider: resp.provider,
                questions,
                note: None,
            })),
            _ => Ok(Json(deterministic_grill_response(
                surface_id,
                &blueprint,
                Some(
                    "AI response could not be parsed as grill question JSON; using deterministic fallback."
                        .to_owned(),
                ),
            ))),
        },
        Err(err) => Ok(Json(deterministic_grill_response(
            surface_id,
            &blueprint,
            Some(format!("AI provider error ({err}); using deterministic fallback.")),
        ))),
    }
}

/// `POST /api/ai/art-direction` — generates 4 polarized Art Direction proposals addressing
/// `rejected_directions`, the 3 axes sliders, and reference URLs.
#[allow(clippy::too_many_lines)]
pub async fn post_ai_art_direction(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AiArtDirectionRequest>,
) -> Result<Json<AiArtDirectionResponse>, ServerError> {
    let clamped_sliders = ArtDirectionSliders {
        calm_to_spectacular: req.sliders.calm_to_spectacular.min(100),
        warm_to_surgical: req.sliders.warm_to_surgical.min(100),
        editorial_to_app: req.sliders.editorial_to_app.min(100),
    };

    let surface_context = req
        .surface_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|raw| raw.parse::<SurfaceId>().ok())
        .and_then(|sid| {
            let guard = state.graph.read().ok()?;
            guard.analyze_page_ia(&sid).ok().map(|bp| {
                format!(
                    "Surface: {} (route: {}, archetype: {:?}, objects: {}, cognitive_budget: {}/{})",
                    bp.surface_title,
                    bp.route_pattern.as_deref().unwrap_or("none"),
                    bp.inferred_archetype,
                    bp.cognitive_budget.object_count,
                    bp.cognitive_budget.score,
                    bp.cognitive_budget.level
                )
            })
        });

    if let Err(err) = ensure_ai_allowed(state.offline, state.no_ai) {
        return Ok(Json(maieutic_local_art_direction(
            &req,
            clamped_sliders,
            surface_context.as_deref(),
            Some(err.to_string()),
        )));
    }

    let cfg = state.ai_config.load();
    let provider = match cfg.build_provider(state.offline, state.no_ai) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return Ok(Json(maieutic_local_art_direction(
                &req,
                clamped_sliders,
                surface_context.as_deref(),
                Some("No AI provider configured; using local maieutic rebound engine.".to_owned()),
            )));
        }
        Err(err) => {
            return Ok(Json(maieutic_local_art_direction(
                &req,
                clamped_sliders,
                surface_context.as_deref(),
                Some(format!(
                    "AI config invalid ({err}); using local maieutic rebound engine."
                )),
            )));
        }
    };

    let ai_req = AiRequest {
        system: "You are a senior creative director running a maieutic art direction critique. \
Return ONLY a valid JSON object matching: \
{\"rebound_explanation\": string, \"directions\": [4 objects with id, name, tagline, rationale, \
palette: {bg, surface, ink, muted, accent, border} (real #RRGGBB hex codes), \
typography: {display, body, mono, scale}, layout, \
motion: {style, duration_ms_min, duration_ms_max, easing, reduced_motion_fallback}, \
expressiveness: \"expressive\"|\"tactile_fast\"|\"surgical\", contrasts_with: string[]]}. \
Make the 4 directions genuinely polarized and explicitly pivot away from every rejected direction."
            .to_owned(),
        prompt: format_art_direction_prompt(&req, clamped_sliders, surface_context.as_deref()),
        max_tokens: 1800,
    };

    match provider.complete_async(&ai_req).await {
        Ok(resp) => match parse_art_direction_response(&resp.text) {
            Some((rebound_explanation, mut directions)) if !directions.is_empty() => {
                for dir in &mut directions {
                    hydrate_compat_fields(dir);
                }
                Ok(Json(AiArtDirectionResponse {
                    source: "ai".to_owned(),
                    provider: resp.provider,
                    summary: format!("{} directions calibrées par IA.", directions.len()),
                    rebound_note: rebound_explanation.clone(),
                    rebound_explanation,
                    note: None,
                    directions,
                }))
            }
            _ => Ok(Json(maieutic_local_art_direction(
                &req,
                clamped_sliders,
                surface_context.as_deref(),
                Some(
                    "AI response could not be parsed as Art Direction JSON; using local maieutic rebound engine."
                        .to_owned(),
                ),
            ))),
        },
        Err(err) => Ok(Json(maieutic_local_art_direction(
            &req,
            clamped_sliders,
            surface_context.as_deref(),
            Some(format!(
                "AI provider error ({err}); using local maieutic rebound engine."
            )),
        ))),
    }
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn strip_code_fences(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(after_start) = trimmed.strip_prefix("```") {
        let after_lang = after_start
            .find('\n')
            .map_or(after_start, |idx| &after_start[idx + 1..]);
        if let Some(body) = after_lang.strip_suffix("```") {
            return body.trim();
        }
        return after_lang.trim();
    }
    trimmed
}

fn parse_grill_questions(raw: &str) -> Option<Vec<PageGrillQuestion>> {
    let cleaned = strip_code_fences(raw);
    if let Ok(list) = serde_json::from_str::<Vec<PageGrillQuestion>>(cleaned) {
        return Some(list);
    }
    let val: Value = serde_json::from_str(cleaned).ok()?;
    let arr = val.get("questions")?.clone();
    serde_json::from_value::<Vec<PageGrillQuestion>>(arr).ok()
}

fn parse_art_direction_response(raw: &str) -> Option<(String, Vec<ArtDirectionProposal>)> {
    let cleaned = strip_code_fences(raw);
    let val: Value = serde_json::from_str(cleaned).ok()?;
    let rebound = val
        .get("rebound_explanation")
        .and_then(Value::as_str)
        .unwrap_or("Directions recalibrated from your feedback.")
        .to_owned();
    let dirs_val = val.get("directions")?.clone();
    let dirs: Vec<ArtDirectionProposal> = serde_json::from_value(dirs_val).ok()?;
    if dirs.is_empty() {
        return None;
    }
    Some((rebound, dirs))
}

fn format_blueprint_prompt(bp: &PageIaBlueprint) -> String {
    let objects: Vec<String> = bp
        .ranked_objects
        .iter()
        .take(8)
        .map(|o| format!("{} ({:?}, score={})", o.name, o.role, o.score))
        .collect();
    let personas: Vec<String> = bp
        .persona_previews
        .iter()
        .take(5)
        .map(|p| {
            format!(
                "{} [{}] visible={} hidden={}",
                p.persona_name, p.role, p.visible_blocks, p.hidden_blocks
            )
        })
        .collect();
    format!(
        "Surface: {}\nRoute: {}\nArchetype: {:?}\nIncoming: {}\nOutgoing: {}\n\
Objects: {}\nCognitive budget: score={} level={} p1={}/{} primary_ctas={}\nWarnings: {}\n\
Personas: {}\nUnrepresented rules: {}\nUnrepresented outgoing: {}\nBaseline deterministic questions: {}",
        bp.surface_title,
        bp.route_pattern.as_deref().unwrap_or("none"),
        bp.inferred_archetype,
        bp.incoming_context.join(", "),
        bp.outgoing_targets.join(", "),
        objects.join(", "),
        bp.cognitive_budget.score,
        bp.cognitive_budget.level,
        bp.cognitive_budget.p1_blocks,
        bp.cognitive_budget.p1_max,
        bp.cognitive_budget.primary_ctas,
        bp.cognitive_budget.warnings.join(" | "),
        personas.join(" | "),
        bp.unrepresented_rules.join(" | "),
        bp.unrepresented_outgoing.join(" | "),
        bp.grill_questions
            .iter()
            .map(|q| q.question.as_str())
            .collect::<Vec<_>>()
            .join(" | "),
    )
}

fn format_art_direction_prompt(
    req: &AiArtDirectionRequest,
    sliders: ArtDirectionSliders,
    surface_context: Option<&str>,
) -> String {
    let rejected = if req.rejected_directions.is_empty() {
        "none".to_owned()
    } else {
        req.rejected_directions.join(" | ")
    };
    let refs = if req.reference_urls.is_empty() {
        "none".to_owned()
    } else {
        req.reference_urls.join(", ")
    };
    format!(
        "Door: {}\nBrief: {}\n{}\nSliders (0-100): calm_to_spectacular={}, warm_to_surgical={}, editorial_to_app={}\n\
Rejected directions to explicitly pivot away from: {}\nReference URLs: {}",
        req.door,
        req.prompt.trim(),
        surface_context.unwrap_or("Surface: global project"),
        sliders.calm_to_spectacular,
        sliders.warm_to_surgical,
        sliders.editorial_to_app,
        rejected,
        refs
    )
}

fn deterministic_grill_response(
    surface_id: SurfaceId,
    blueprint: &PageIaBlueprint,
    note: Option<String>,
) -> AiGrillResponse {
    let mut questions = blueprint.grill_questions.clone();
    if questions.is_empty() {
        questions.push(PageGrillQuestion {
            id: "ia-primary-action".to_owned(),
            category: "hierarchy".to_owned(),
            question: format!(
                "On `{}`, what single action must succeed in under 5 seconds without scanning secondary blocks?",
                blueprint.surface_title
            ),
            context: format!(
                "Archetype `{:?}` with cognitive budget `{}` ({} objects).",
                blueprint.inferred_archetype,
                blueprint.cognitive_budget.level,
                blueprint.cognitive_budget.object_count
            ),
        });
    }
    if !blueprint.unrepresented_rules.is_empty() {
        questions.push(PageGrillQuestion {
            id: "rules-visibility".to_owned(),
            category: "compliance".to_owned(),
            question: format!(
                "{} business rule(s) are unrepresented on `{}` — which need inline feedback vs server-side blocking?",
                blueprint.unrepresented_rules.len(),
                blueprint.surface_title
            ),
            context: blueprint.unrepresented_rules.join(", "),
        });
    }
    if !blueprint.unrepresented_outgoing.is_empty() {
        questions.push(PageGrillQuestion {
            id: "flow-continuity".to_owned(),
            category: "navigation".to_owned(),
            question: format!(
                "How does the user reach {} from `{}` without leaving dead-ends?",
                blueprint.unrepresented_outgoing.join(", "),
                blueprint.surface_title
            ),
            context: "Outgoing graph edges missing from current wireframe blocks.".to_owned(),
        });
    }
    if blueprint.cognitive_budget.primary_ctas > 1 {
        questions.push(PageGrillQuestion {
            id: "cta-tension".to_owned(),
            category: "focus".to_owned(),
            question: format!(
                "There are {} primary CTAs competing above the fold — which one gets demoted to secondary?",
                blueprint.cognitive_budget.primary_ctas
            ),
            context: format!("Cognitive score: {}.", blueprint.cognitive_budget.score),
        });
    }

    AiGrillResponse {
        surface_id,
        source: "deterministic-fallback".to_owned(),
        provider: "local-blueprint".to_owned(),
        questions,
        note,
    }
}

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)]
struct RejectionSignals {
    no_blue: bool,
    no_dark: bool,
    no_light: bool,
    no_cold: bool,
    no_warm: bool,
    no_corporate: bool,
    no_minimal: bool,
    no_dense: bool,
    no_flashy: bool,
    no_neon: bool,
    no_pastel: bool,
    no_serif: bool,
    no_slow: bool,
}

impl RejectionSignals {
    fn from_rejected(rejected: &[String]) -> Self {
        let joined = rejected.join(" ").to_ascii_lowercase();
        let has = |terms: &[&str]| terms.iter().any(|t| joined.contains(t));
        Self {
            no_blue: has(&["blue", "bleu", "indigo", "cobalt", "navy"]),
            no_dark: has(&["dark", "sombre", "noir", "black", "obsidian", "night"]),
            no_light: has(&["light", "clair", "blanc", "white", "paper", "crème"]),
            no_cold: has(&[
                "cold", "froid", "sterile", "stérile", "glacial", "slate", "gris", "gray", "grey",
            ]),
            no_warm: has(&[
                "warm",
                "chaud",
                "orange",
                "terracotta",
                "beige",
                "ochre",
                "ocre",
            ]),
            no_corporate: has(&[
                "corporate",
                "b2b",
                "banque",
                "bank",
                "saas",
                "generic",
                "générique",
                "template",
                "startup",
            ]),
            no_minimal: has(&[
                "minimal", "vide", "empty", "plat", "flat", "boring", "ennuyeux", "austere",
                "austère",
            ]),
            no_dense: has(&[
                "dense",
                "chargé",
                "charge",
                "crowded",
                "cluttered",
                "lourd",
                "heavy",
                "noisy",
            ]),
            no_flashy: has(&[
                "flashy",
                "bruyant",
                "loud",
                "spectacular",
                "spectaculaire",
                "exagéré",
                "over-the-top",
                "gimmick",
            ]),
            no_neon: has(&["neon", "néon", "violet", "purple", "cyber", "glow", "acid"]),
            no_pastel: has(&["pastel", "soft", "doux", "candy", "muted"]),
            no_serif: has(&[
                "serif",
                "luxe",
                "luxury",
                "magazine",
                "classic",
                "classique",
            ]),
            no_slow: has(&["slow", "lent", "sluggish", "floaty", "inertiel"]),
        }
    }

    fn summary_pivots(&self) -> Vec<&'static str> {
        let mut pivots = Vec::new();
        if self.no_blue {
            pivots.push("dropped blue/indigo accents in favor of mineral/terracotta/emerald hues");
        }
        if self.no_dark {
            pivots.push("pivoted to daylight surfaces with ink-on-paper contrast");
        }
        if self.no_light {
            pivots.push("pivoted to deep charcoal/espresso dark surfaces");
        }
        if self.no_cold {
            pivots.push("warmed paper neutrals and border tints away from sterile slate");
        }
        if self.no_warm {
            pivots.push("cooled surfaces toward crisp graphite, zinc, and mineral ink");
        }
        if self.no_corporate {
            pivots
                .push("removed generic B2B card-grid chrome in favor of editorial/tactile rhythm");
        }
        if self.no_minimal {
            pivots.push("added structural density, tonal depth, and stronger accent hierarchy");
        }
        if self.no_dense {
            pivots.push("opened whitespace margins and pruned above-the-fold framing");
        }
        if self.no_flashy {
            pivots.push("capped motion amplitude and shifted to crisp micro-feedback");
        }
        if self.no_neon {
            pivots.push("replaced neon/purple saturation with grounded pigment accents");
        }
        if self.no_pastel {
            pivots.push("sharpened contrast and saturated primary signals beyond pastel washes");
        }
        if self.no_serif {
            pivots.push("replaced editorial serif headlines with geometric/grotesk display type");
        }
        if self.no_slow {
            pivots.push("tightened motion durations under 180 ms for immediate response");
        }
        pivots
    }
}

fn accent_ink_for(hex: &str) -> String {
    let trimmed = hex.trim().trim_start_matches('#');
    if trimmed.len() != 6 {
        return "#FFFFFF".to_owned();
    }
    let parse = |range: std::ops::Range<usize>| -> f64 {
        u8::from_str_radix(&trimmed[range], 16).map_or(0.0, f64::from) / 255.0
    };
    let lin = |c: f64| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = 0.2126 * lin(parse(0..2)) + 0.7152 * lin(parse(2..4)) + 0.0722 * lin(parse(4..6));
    if lum > 0.42 {
        "#11161A".to_owned()
    } else {
        "#FFFFFF".to_owned()
    }
}

fn hydrate_compat_fields(dir: &mut ArtDirectionProposal) {
    if dir.palette.card.is_empty() {
        dir.palette.card.clone_from(&dir.palette.surface);
    }
    if dir.palette.accent_ink.is_empty() {
        dir.palette.accent_ink = accent_ink_for(&dir.palette.accent);
    }
    if dir.font_pairing.is_empty() {
        dir.font_pairing = format!("{} + {}", dir.typography.display, dir.typography.body);
    }
    if dir.motion_ms == 0 {
        dir.motion_ms = dir.motion.duration_ms_max;
    }
    if dir.fixes_rejected.is_empty() {
        dir.fixes_rejected = if dir.contrasts_with.is_empty() {
            "Direction polarisée contre le gabarit générique".to_owned()
        } else {
            format!("Évite : {}", dir.contrasts_with.join(", "))
        };
    }
}

fn make_palette(
    bg: &str,
    surface: &str,
    ink: &str,
    muted: &str,
    accent: &str,
    border: &str,
) -> ArtDirectionPalette {
    ArtDirectionPalette {
        bg: bg.to_owned(),
        surface: surface.to_owned(),
        card: surface.to_owned(),
        ink: ink.to_owned(),
        muted: muted.to_owned(),
        accent: accent.to_owned(),
        accent_ink: accent_ink_for(accent),
        border: border.to_owned(),
    }
}

fn pick_palette(
    dark: bool,
    warm: bool,
    accent_slot: usize,
    signals: &RejectionSignals,
) -> ArtDirectionPalette {
    let warm_accents = ["#B4532A", "#1F6F54", "#9F2D3C", "#8A6D1F"];
    let cool_accents = ["#0F766E", "#1D4ED8", "#3F6212", "#A21CAF"];
    let no_blue_cool_accents = ["#0F766E", "#2F6F3E", "#9D174D", "#C2410C"];
    let no_neon_accents = ["#1F5F4A", "#9A3412", "#334155", "#7C2D12"];

    let pool = if signals.no_neon {
        no_neon_accents
    } else if warm {
        warm_accents
    } else if signals.no_blue {
        no_blue_cool_accents
    } else {
        cool_accents
    };

    let accent = pool[accent_slot % pool.len()].to_owned();

    if dark {
        let dark_accent = match accent.as_str() {
            "#0F766E" => "#2DD4BF",
            "#1D4ED8" => "#60A5FA",
            "#B4532A" => "#F59E6C",
            "#1F6F54" | "#2F6F3E" => "#4ADE80",
            "#9F2D3C" => "#FB7185",
            "#8A6D1F" => "#FBBF24",
            "#3F6212" => "#A3E635",
            "#9D174D" => "#F472B6",
            "#C2410C" => "#FB923C",
            "#1F5F4A" => "#34D399",
            "#9A3412" => "#FDBA74",
            "#334155" => "#CBD5E1",
            "#7C2D12" => "#F97316",
            _ => "#E2B857",
        }
        .to_owned();
        if warm {
            make_palette(
                "#161311",
                "#211C18",
                "#F4EDE4",
                "#B5A898",
                &dark_accent,
                "#362E28",
            )
        } else {
            make_palette(
                "#0F1214",
                "#171C20",
                "#EEF2F6",
                "#94A3B8",
                &dark_accent,
                "#262E35",
            )
        }
    } else if warm {
        make_palette(
            "#F8F3EC", "#FFFDF9", "#1E1915", "#6B5E51", &accent, "#E2D7C8",
        )
    } else {
        make_palette(
            "#F4F6F7", "#FFFFFF", "#11161A", "#586673", &accent, "#D5DDE3",
        )
    }
}

fn motion_from_energy(
    energy: u8,
    signals: &RejectionSignals,
) -> (ArtDirectionMotion, ExpressivenessLevel) {
    let capped = if signals.no_flashy {
        energy.min(48)
    } else if signals.no_minimal {
        energy.max(45)
    } else {
        energy
    };
    let fast_bias = if signals.no_slow { 40_u32 } else { 0_u32 };

    if capped >= 70 {
        let min_ms = 210_u32.saturating_sub(fast_bias).max(110);
        let max_ms = 420_u32.saturating_sub(fast_bias * 2).max(200);
        (
            ArtDirectionMotion {
                style: "choreographed-spring".to_owned(),
                duration_ms_min: min_ms,
                duration_ms_max: max_ms,
                easing: "cubic-bezier(0.22, 1, 0.36, 1)".to_owned(),
                reduced_motion_fallback: true,
            },
            ExpressivenessLevel::Expressive,
        )
    } else if capped >= 38 {
        let min_ms = 140_u32.saturating_sub(fast_bias / 2).max(90);
        let max_ms = 240_u32.saturating_sub(fast_bias).max(150);
        (
            ArtDirectionMotion {
                style: "tactile-snap".to_owned(),
                duration_ms_min: min_ms,
                duration_ms_max: max_ms,
                easing: "cubic-bezier(0.2, 0.8, 0.2, 1)".to_owned(),
                reduced_motion_fallback: true,
            },
            ExpressivenessLevel::TactileFast,
        )
    } else {
        let min_ms = 80_u32.saturating_sub(fast_bias / 4).max(50);
        let max_ms = 140_u32.saturating_sub(fast_bias / 2).max(90);
        (
            ArtDirectionMotion {
                style: "surgical-instant".to_owned(),
                duration_ms_min: min_ms,
                duration_ms_max: max_ms,
                easing: "cubic-bezier(0.4, 0, 0.2, 1)".to_owned(),
                reduced_motion_fallback: true,
            },
            ExpressivenessLevel::Surgical,
        )
    }
}

#[allow(clippy::too_many_lines)]
fn maieutic_local_art_direction(
    req: &AiArtDirectionRequest,
    sliders: ArtDirectionSliders,
    surface_context: Option<&str>,
    note: Option<String>,
) -> AiArtDirectionResponse {
    let signals = RejectionSignals::from_rejected(&req.rejected_directions);
    let base_warm = if signals.no_warm {
        false
    } else if signals.no_cold {
        true
    } else {
        sliders.warm_to_surgical < 50
    };
    let prefer_dark = if signals.no_dark {
        false
    } else if signals.no_light {
        true
    } else {
        sliders.calm_to_spectacular >= 72
    };
    let prefer_editorial = sliders.editorial_to_app < 50;
    let contrasts = if req.rejected_directions.is_empty() {
        vec!["default-generic-template".to_owned()]
    } else {
        req.rejected_directions.clone()
    };

    let (m0, e0) = motion_from_energy(sliders.calm_to_spectacular, &signals);
    let (m1, e1) = motion_from_energy(sliders.calm_to_spectacular.saturating_sub(24), &signals);
    let (m2, e2) = motion_from_energy(
        sliders.calm_to_spectacular.saturating_add(16).min(100),
        &signals,
    );
    let (m3, e3) = motion_from_energy(if signals.no_flashy { 35 } else { 82 }, &signals);

    let display_serif = !signals.no_serif && (prefer_editorial || signals.no_corporate);
    let layout_anchor = if signals.no_dense {
        "Single-column breathing canvas, 1 primary focus above the fold, progressive side drawer for metadata"
    } else if signals.no_minimal {
        "Asymmetric bento command rail with persistent hairline grid, inline KPI strip, and layered surface cards"
    } else if prefer_editorial {
        "Magazine column rhythm with bold typographic lead, sticky margin annotations, and split showcase panels"
    } else {
        "Focused workbench split-pane with compact top rail, keyboard-first master list, and contextual inspector"
    };

    let prompt_snippet = if req.prompt.trim().is_empty() {
        "balanced product surface".to_owned()
    } else {
        req.prompt.trim().chars().take(90).collect::<String>()
    };

    let mut directions = vec![
        ArtDirectionProposal {
            id: "pole-calibrated".to_owned(),
            name: if base_warm { "Atelier Calibré" } else { "Précision Minérale" }.to_owned(),
            tagline: format!(
                "Anchored directly to your axes ({}/{}/{}) for {}",
                sliders.calm_to_spectacular, sliders.warm_to_surgical, sliders.editorial_to_app, prompt_snippet
            ),
            rationale: format!(
                "Respects your target temperature ({}) and density posture while steering clear of rejected cues.",
                if base_warm { "warm" } else { "surgical" }
            ),
            palette: pick_palette(prefer_dark, base_warm, 0, &signals),
            typography: ArtDirectionTypography {
                display: if display_serif { "Instrument Serif" } else { "Space Grotesk" }.to_owned(),
                body: if base_warm { "Source Sans 3" } else { "Inter" }.to_owned(),
                mono: "JetBrains Mono".to_owned(),
                scale: if prefer_editorial { "1.333 (Perfect Fourth)" } else { "1.200 (Minor Third)" }.to_owned(),
            },
            font_pairing: String::new(),
            layout: layout_anchor.to_owned(),
            motion: m0,
            motion_ms: 0,
            expressiveness: e0,
            contrasts_with: contrasts.clone(),
            fixes_rejected: String::new(),
        },
        ArtDirectionProposal {
            id: "pole-editorial".to_owned(),
            name: if signals.no_serif { "Monograph Grotesk" } else { "Cahier Typographique" }.to_owned(),
            tagline: "High-breathing-room editorial counterpoint driven by hierarchy over chrome".to_owned(),
            rationale: "Strips decorative box borders and shifts visual weight into scale contrast, margin rhythm, and restrained pigment accents.".to_owned(),
            palette: pick_palette(false, !signals.no_warm && (base_warm || signals.no_cold), 1, &signals),
            typography: ArtDirectionTypography {
                display: if signals.no_serif { "Syne" } else { "Fraunces" }.to_owned(),
                body: "Plus Jakarta Sans".to_owned(),
                mono: "IBM Plex Mono".to_owned(),
                scale: "1.414 (Augmented Fourth)".to_owned(),
            },
            font_pairing: String::new(),
            layout: "Full-height reading grid with left index rail, wide content column, and zero nested card soup".to_owned(),
            motion: m1,
            motion_ms: 0,
            expressiveness: e1,
            contrasts_with: contrasts.clone(),
            fixes_rejected: String::new(),
        },
        ArtDirectionProposal {
            id: "pole-tactile".to_owned(),
            name: if base_warm { "Outil de Terrain" } else { "Signal Tactique" }.to_owned(),
            tagline: "Fast, high-contrast operational shell built for muscle memory and crisp feedback".to_owned(),
            rationale: "Maximizes glanceable contrast, tightens interaction latency, and replaces vague gradients with unmistakable state indicators.".to_owned(),
            palette: pick_palette(signals.no_light, base_warm, 2, &signals),
            typography: ArtDirectionTypography {
                display: "Plus Jakarta Sans".to_owned(),
                body: "Inter".to_owned(),
                mono: "JetBrains Mono".to_owned(),
                scale: "1.125 (Major Second)".to_owned(),
            },
            font_pairing: String::new(),
            layout: "Compact toolbar + hairline-separated list/detail panes with instant keyboard navigation and pinned primary action".to_owned(),
            motion: m2,
            motion_ms: 0,
            expressiveness: e2,
            contrasts_with: contrasts.clone(),
            fixes_rejected: String::new(),
        },
        ArtDirectionProposal {
            id: "pole-counterpoint".to_owned(),
            name: if signals.no_dark { "Papier Brut" } else { "Chambre Noire" }.to_owned(),
            tagline: "Maximum polarity rebound — deliberately pushes farthest from what you rejected".to_owned(),
            rationale: if req.rejected_directions.is_empty() {
                "Offers a high-conviction opposite polarity so you can immediately feel your true visual boundary.".to_owned()
            } else {
                format!(
                    "Directly inverts `{}` using an unexpected surface polarity and focused pigment accent.",
                    req.rejected_directions.join(", ")
                )
            },
            palette: pick_palette(!prefer_dark && !signals.no_dark, !base_warm && !signals.no_warm, 3, &signals),
            typography: ArtDirectionTypography {
                display: if signals.no_serif { "Bricolage Grotesque" } else { "Playfair Display" }.to_owned(),
                body: "DM Sans".to_owned(),
                mono: "Geist Mono".to_owned(),
                scale: "1.250 (Major Third)".to_owned(),
            },
            font_pairing: String::new(),
            layout: "Poster-style hero split with overlapping live proof card, crisp rule dividers, and deliberate negative space".to_owned(),
            motion: m3,
            motion_ms: 0,
            expressiveness: e3,
            contrasts_with: contrasts,
            fixes_rejected: String::new(),
        },
    ];
    for dir in &mut directions {
        hydrate_compat_fields(dir);
    }

    let pivots = signals.summary_pivots();
    let rebound_explanation = if req.rejected_directions.is_empty() {
        format!(
            "Generated 4 polarized directions around door=`{}` with sliders calm_to_spectacular={}, warm_to_surgical={}, editorial_to_app={}.{}",
            req.door,
            sliders.calm_to_spectacular,
            sliders.warm_to_surgical,
            sliders.editorial_to_app,
            surface_context.map_or_default(|c| format!(" Context: {c}."))
        )
    } else if pivots.is_empty() {
        format!(
            "Pivoted explicitly away from [{}] across 4 polarized directions anchored to sliders {}/{}/{} (door=`{}`).",
            req.rejected_directions.join(", "),
            sliders.calm_to_spectacular,
            sliders.warm_to_surgical,
            sliders.editorial_to_app,
            req.door
        )
    } else {
        format!(
            "Rejected [{}]: {}; calibrated to sliders {}/{}/{} (door=`{}`).",
            req.rejected_directions.join(", "),
            pivots.join("; "),
            sliders.calm_to_spectacular,
            sliders.warm_to_surgical,
            sliders.editorial_to_app,
            req.door
        )
    };

    AiArtDirectionResponse {
        source: "maieutic-local".to_owned(),
        provider: "local-maieutic".to_owned(),
        summary: format!(
            "4 directions polarisées (axes {}/{}/{})",
            sliders.calm_to_spectacular, sliders.warm_to_surgical, sliders.editorial_to_app
        ),
        rebound_note: rebound_explanation.clone(),
        rebound_explanation,
        note,
        directions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maieutic_rebound_visibly_adapts_to_rejections_and_sliders() {
        let base_req = AiArtDirectionRequest {
            surface_id: None,
            door: "guided".to_owned(),
            prompt: "Field ops cockpit".to_owned(),
            rejected_directions: Vec::new(),
            sliders: ArtDirectionSliders {
                calm_to_spectacular: 25,
                warm_to_surgical: 80,
                editorial_to_app: 85,
            },
            reference_urls: Vec::new(),
        };
        let baseline = maieutic_local_art_direction(&base_req, base_req.sliders, None, None);
        assert_eq!(baseline.directions.len(), 4);
        assert_eq!(baseline.source, "maieutic-local");

        let rebound_req = AiArtDirectionRequest {
            surface_id: None,
            door: "refs".to_owned(),
            prompt: "Field ops cockpit".to_owned(),
            rejected_directions: vec![
                "too blue and cold corporate SaaS".to_owned(),
                "too slow and flashy".to_owned(),
            ],
            sliders: ArtDirectionSliders {
                calm_to_spectacular: 90,
                warm_to_surgical: 20,
                editorial_to_app: 20,
            },
            reference_urls: vec!["https://example.com".to_owned()],
        };
        let rebound = maieutic_local_art_direction(&rebound_req, rebound_req.sliders, None, None);
        assert_eq!(rebound.directions.len(), 4);
        assert!(rebound.rebound_explanation.contains("too blue"));
        assert!(rebound.rebound_explanation.contains("dropped blue/indigo"));
        assert_ne!(
            baseline.directions[0].palette.accent,
            rebound.directions[0].palette.accent
        );
        assert_ne!(
            baseline.directions[0].palette.bg,
            rebound.directions[0].palette.bg
        );
        assert!(rebound.directions[0].motion.duration_ms_max <= 240);
    }

    #[test]
    fn strip_code_fences_parses_wrapped_json() {
        let wrapped = "```json\n[{\"id\":\"q1\",\"category\":\"ia\",\"question\":\"Why?\",\"context\":\"ctx\"}]\n```";
        let parsed = parse_grill_questions(wrapped).expect("parsed");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "q1");
    }
}
