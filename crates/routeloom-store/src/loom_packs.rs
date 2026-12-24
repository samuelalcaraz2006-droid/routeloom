use std::collections::BTreeMap;

use chrono::Utc;
use routeloom_model::{
    BusinessRule, Decision, DecisionId, DecisionStatus, DomainObject, ErrorCost, Fidelity,
    ObjectField, ObjectId, Persona, PersonaAccessLevel, PersonaId, RevHash, RlsPermissions, RuleId,
    RuleSeverity, StateCoverage, Surface, SurfaceId, SurfaceKind, SurfaceStates, SurfaceStatus,
    TechComfort, UsageFrequency,
};
use serde::{Deserialize, Serialize};

use crate::error::StoreError;
use crate::store::RepoStore;

const PLACEHOLDER_REV: &str = "00000000";

/// Public metadata describing a built-in curated Loom Pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoomPackMeta {
    pub id: String,
    pub name: String,
    pub description: String,
    pub decision_count: usize,
    pub rule_count: usize,
    pub persona_count: usize,
    pub object_count: usize,
    pub surface_count: usize,
}

/// Counts returned after applying a Loom Pack to a repository store.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoomPackApplyResult {
    pub pack_id: String,
    pub decisions_created: usize,
    pub rules_created: usize,
    pub personas_created: usize,
    pub objects_created: usize,
    pub surfaces_created: usize,
    pub skipped_existing: usize,
}

struct PackSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    decisions: &'static [DecisionSeed],
    personas: &'static [PersonaSeed],
    objects: &'static [ObjectSeed],
    surfaces: &'static [SurfaceSeed],
    rules: &'static [RuleSeed],
}

struct DecisionSeed {
    code: &'static str,
    title: &'static str,
    statement: &'static str,
    rationale: &'static str,
}

struct PersonaSeed {
    name: &'static str,
    role: &'static str,
    plan: &'static str,
    context: &'static str,
    frequency: UsageFrequency,
    tech_comfort: TechComfort,
    error_cost: ErrorCost,
}

struct FieldSeed {
    name: &'static str,
    field_type: &'static str,
    required: bool,
    notes: &'static str,
}

struct ObjectSeed {
    name: &'static str,
    description: &'static str,
    table_name: &'static str,
    fields: &'static [FieldSeed],
    /// Persona indices granted read/create/update/delete.
    rls: &'static [(usize, bool, bool, bool, bool)],
}

struct SurfaceSeed {
    title: &'static str,
    summary: &'static str,
    kind: SurfaceKind,
    zone: &'static str,
    /// Object indices linked to this surface.
    object_indices: &'static [usize],
    /// Persona indices explicitly marked `Blocked` on this surface.
    blocked_personas: &'static [usize],
}

struct RuleSeed {
    code: &'static str,
    title: &'static str,
    statement: &'static str,
    severity: RuleSeverity,
    object_index: Option<usize>,
    surface_indices: &'static [usize],
}

const PACK_SAAS_B2B: PackSpec = PackSpec {
    id: "saas-b2b",
    name: "SaaS B2B Starter",
    description: "Multi-tenant workspaces, RBAC roles, billing lifecycle, and tenant-isolation baselines for B2B SaaS products.",
    decisions: &[
        DecisionSeed {
            code: "ADR-SAAS-001",
            title: "Strict Tenant Isolation per Workspace",
            statement: "Every tenant-owned record MUST be scoped to a workspace_id enforced via Row-Level Security policies.",
            rationale: "Prevents cross-tenant data leakage even if an application query omits a workspace filter.",
        },
        DecisionSeed {
            code: "ADR-SAAS-002",
            title: "Seat-Based Role Enforcement",
            statement: "Billing mutations and member invitations are restricted to Owner and Admin roles.",
            rationale: "Centralizes financial and security governance inside each customer organization.",
        },
    ],
    personas: &[
        PersonaSeed {
            name: "Workspace Admin",
            role: "admin",
            plan: "team",
            context: "Manages billing, seats, SSO, and workspace policies.",
            frequency: UsageFrequency::Weekly,
            tech_comfort: TechComfort::High,
            error_cost: ErrorCost::High,
        },
        PersonaSeed {
            name: "Workspace Member",
            role: "member",
            plan: "team",
            context: "Executes daily collaborative workflows inside assigned workspaces.",
            frequency: UsageFrequency::Daily,
            tech_comfort: TechComfort::Medium,
            error_cost: ErrorCost::Medium,
        },
        PersonaSeed {
            name: "Read-Only Auditor",
            role: "viewer",
            plan: "enterprise",
            context: "Reviews dashboards, invoices, and activity logs without mutating records.",
            frequency: UsageFrequency::Occasional,
            tech_comfort: TechComfort::Medium,
            error_cost: ErrorCost::Low,
        },
    ],
    objects: &[
        ObjectSeed {
            name: "Workspace",
            description: "Isolated tenant organization owning members, projects, and subscriptions.",
            table_name: "workspaces",
            fields: &[
                FieldSeed { name: "id", field_type: "uuid", required: true, notes: "Primary key" },
                FieldSeed { name: "name", field_type: "text", required: true, notes: "Display name" },
                FieldSeed { name: "slug", field_type: "text", required: true, notes: "Unique URL identifier" },
            ],
            rls: &[
                (0, true, true, true, true),
                (1, true, false, false, false),
                (2, true, false, false, false),
            ],
        },
        ObjectSeed {
            name: "Membership",
            description: "Join record binding a user identity to a Workspace with a specific RBAC role.",
            table_name: "memberships",
            fields: &[
                FieldSeed { name: "id", field_type: "uuid", required: true, notes: "Primary key" },
                FieldSeed { name: "workspace_id", field_type: "uuid", required: true, notes: "Tenant scope" },
                FieldSeed { name: "role", field_type: "text", required: true, notes: "admin | member | viewer" },
            ],
            rls: &[
                (0, true, true, true, true),
                (1, true, false, false, false),
                (2, true, false, false, false),
            ],
        },
        ObjectSeed {
            name: "Subscription",
            description: "Active billing plan, seat count, and renewal status for a Workspace.",
            table_name: "subscriptions",
            fields: &[
                FieldSeed { name: "id", field_type: "uuid", required: true, notes: "Primary key" },
                FieldSeed { name: "workspace_id", field_type: "uuid", required: true, notes: "Tenant scope" },
                FieldSeed { name: "status", field_type: "text", required: true, notes: "trialing | active | past_due | canceled" },
            ],
            rls: &[
                (0, true, true, true, false),
                (1, false, false, false, false),
                (2, true, false, false, false),
            ],
        },
    ],
    surfaces: &[
        SurfaceSeed {
            title: "Workspace Dashboard",
            summary: "Primary authenticated overview for tenant activity and quick actions.",
            kind: SurfaceKind::Page,
            zone: "workspace",
            object_indices: &[0, 1],
            blocked_personas: &[],
        },
        SurfaceSeed {
            title: "Team & Roles Settings",
            summary: "Invite teammates, adjust RBAC roles, and revoke access.",
            kind: SurfaceKind::Page,
            zone: "settings",
            object_indices: &[0, 1],
            blocked_personas: &[1, 2],
        },
        SurfaceSeed {
            title: "Billing & Plan",
            summary: "Manage subscription tier, seat counts, and payment methods.",
            kind: SurfaceKind::Page,
            zone: "billing",
            object_indices: &[2],
            blocked_personas: &[1],
        },
    ],
    rules: &[
        RuleSeed {
            code: "RM-SAAS-001",
            title: "Prevent Removing Last Admin",
            statement: "A workspace MUST retain at least one Membership with the admin role at all times.",
            severity: RuleSeverity::Must,
            object_index: Some(1),
            surface_indices: &[1],
        },
        RuleSeed {
            code: "RM-SAAS-002",
            title: "Block Mutating Actions During Past Due",
            statement: "Workspaces whose subscription is past_due past the grace window SHOULD enter read-only mode.",
            severity: RuleSeverity::Should,
            object_index: Some(2),
            surface_indices: &[0, 2],
        },
    ],
};

const PACK_ECOMMERCE: PackSpec = PackSpec {
    id: "ecommerce",
    name: "E-Commerce Storefront",
    description: "Catalog, cart, checkout, order fulfillment, and refund guardrails for online storefronts.",
    decisions: &[
        DecisionSeed {
            code: "ADR-ECOM-001",
            title: "Immutable Order Line Pricing",
            statement: "Order line items MUST snapshot unit price, currency, and tax rate at checkout time.",
            rationale: "Catalog price edits must never alter historical invoices or refund calculations.",
        },
        DecisionSeed {
            code: "ADR-ECOM-002",
            title: "Idempotent Checkout Submission",
            statement: "Checkout payment intents MUST carry an idempotency key derived from the cart attempt.",
            rationale: "Protects buyers from duplicate charges during flaky mobile retries.",
        },
    ],
    personas: &[
        PersonaSeed {
            name: "Shopper",
            role: "customer",
            plan: "public",
            context: "Browses catalog, manages cart, checks out, and tracks deliveries.",
            frequency: UsageFrequency::Occasional,
            tech_comfort: TechComfort::Medium,
            error_cost: ErrorCost::High,
        },
        PersonaSeed {
            name: "Store Operator",
            role: "operator",
            plan: "internal",
            context: "Manages inventory, fulfillment states, refunds, and customer support tickets.",
            frequency: UsageFrequency::Daily,
            tech_comfort: TechComfort::High,
            error_cost: ErrorCost::High,
        },
    ],
    objects: &[
        ObjectSeed {
            name: "Product",
            description: "Sellable catalog item with SKU, pricing, and inventory count.",
            table_name: "products",
            fields: &[
                FieldSeed { name: "id", field_type: "uuid", required: true, notes: "Primary key" },
                FieldSeed { name: "sku", field_type: "text", required: true, notes: "Unique stock keeping unit" },
                FieldSeed { name: "price_cents", field_type: "integer", required: true, notes: "Minor currency unit" },
                FieldSeed { name: "stock_qty", field_type: "integer", required: true, notes: "Available inventory" },
            ],
            rls: &[
                (0, true, false, false, false),
                (1, true, true, true, true),
            ],
        },
        ObjectSeed {
            name: "Order",
            description: "Confirmed customer purchase tracking payment and fulfillment states.",
            table_name: "orders",
            fields: &[
                FieldSeed { name: "id", field_type: "uuid", required: true, notes: "Primary key" },
                FieldSeed { name: "customer_id", field_type: "uuid", required: true, notes: "Buyer identity" },
                FieldSeed { name: "total_cents", field_type: "integer", required: true, notes: "Snapshot total" },
                FieldSeed { name: "status", field_type: "text", required: true, notes: "pending | paid | shipped | refunded" },
            ],
            rls: &[
                (0, true, true, false, false),
                (1, true, true, true, false),
            ],
        },
    ],
    surfaces: &[
        SurfaceSeed {
            title: "Catalog Browse",
            summary: "Searchable and filterable product listing with live stock badges.",
            kind: SurfaceKind::Page,
            zone: "storefront",
            object_indices: &[0],
            blocked_personas: &[],
        },
        SurfaceSeed {
            title: "Checkout Flow",
            summary: "Shipping, tax calculation, promo code, and payment confirmation.",
            kind: SurfaceKind::Page,
            zone: "checkout",
            object_indices: &[0, 1],
            blocked_personas: &[],
        },
        SurfaceSeed {
            title: "Orders Fulfillment Console",
            summary: "Back-office queue for shipping, tracking updates, and partial refunds.",
            kind: SurfaceKind::Page,
            zone: "admin",
            object_indices: &[1],
            blocked_personas: &[0],
        },
    ],
    rules: &[
        RuleSeed {
            code: "RM-ECOM-001",
            title: "No Overselling Below Zero Stock",
            statement: "Checkout MUST atomically reserve stock and reject orders exceeding available inventory.",
            severity: RuleSeverity::Must,
            object_index: Some(0),
            surface_indices: &[1],
        },
        RuleSeed {
            code: "RM-ECOM-002",
            title: "Refund Cap Matches Captured Total",
            statement: "Cumulative refunds for an Order MUST NOT exceed its captured total_cents.",
            severity: RuleSeverity::Must,
            object_index: Some(1),
            surface_indices: &[2],
        },
    ],
};

const PACK_DESIGN_AGENCY: PackSpec = PackSpec {
    id: "design-agency",
    name: "Design & Creative Agency",
    description: "Client portals, project briefs, versioned deliverables, and sign-off tracking for studios and agencies.",
    decisions: &[
        DecisionSeed {
            code: "ADR-AGY-001",
            title: "Explicit Client Sign-Off Before Handoff",
            statement: "Deliverables MUST transition through client approval before final production files are unlocked.",
            rationale: "Creates an unambiguous audit trail for scope changes and billing milestones.",
        },
    ],
    personas: &[
        PersonaSeed {
            name: "Agency Lead",
            role: "producer",
            plan: "studio",
            context: "Scopes client engagements, assigns designers, and approves milestone invoices.",
            frequency: UsageFrequency::Daily,
            tech_comfort: TechComfort::High,
            error_cost: ErrorCost::High,
        },
        PersonaSeed {
            name: "Designer",
            role: "designer",
            plan: "studio",
            context: "Uploads deliverable iterations and resolves client feedback threads.",
            frequency: UsageFrequency::Daily,
            tech_comfort: TechComfort::High,
            error_cost: ErrorCost::Medium,
        },
        PersonaSeed {
            name: "Client Reviewer",
            role: "client",
            plan: "portal",
            context: "Reviews creative proofs and approves or requests revisions.",
            frequency: UsageFrequency::Weekly,
            tech_comfort: TechComfort::Low,
            error_cost: ErrorCost::Medium,
        },
    ],
    objects: &[
        ObjectSeed {
            name: "ClientProject",
            description: "Scoped engagement binding a client organization, timeline, and budget.",
            table_name: "client_projects",
            fields: &[
                FieldSeed { name: "id", field_type: "uuid", required: true, notes: "Primary key" },
                FieldSeed { name: "client_name", field_type: "text", required: true, notes: "Organization name" },
                FieldSeed { name: "status", field_type: "text", required: true, notes: "discovery | active | review | closed" },
            ],
            rls: &[
                (0, true, true, true, true),
                (1, true, false, true, false),
                (2, true, false, false, false),
            ],
        },
        ObjectSeed {
            name: "Deliverable",
            description: "Versioned design artifact pending internal QA or client approval.",
            table_name: "deliverables",
            fields: &[
                FieldSeed { name: "id", field_type: "uuid", required: true, notes: "Primary key" },
                FieldSeed { name: "project_id", field_type: "uuid", required: true, notes: "Owning project" },
                FieldSeed { name: "version", field_type: "integer", required: true, notes: "Monotonic revision" },
                FieldSeed { name: "approval_status", field_type: "text", required: true, notes: "draft | in_review | approved" },
            ],
            rls: &[
                (0, true, true, true, true),
                (1, true, true, true, false),
                (2, true, false, true, false),
            ],
        },
    ],
    surfaces: &[
        SurfaceSeed {
            title: "Client Portal Overview",
            summary: "Shared workspace displaying milestones, next actions, and approved deliverables.",
            kind: SurfaceKind::Page,
            zone: "portal",
            object_indices: &[0, 1],
            blocked_personas: &[],
        },
        SurfaceSeed {
            title: "Deliverable Review Room",
            summary: "Proof viewer with anchored comments, revision history, and approval button.",
            kind: SurfaceKind::Page,
            zone: "review",
            object_indices: &[1],
            blocked_personas: &[],
        },
    ],
    rules: &[
        RuleSeed {
            code: "RM-AGY-001",
            title: "Preserve Revision History",
            statement: "Approved Deliverable versions MUST remain immutable; revisions create a new version number.",
            severity: RuleSeverity::Must,
            object_index: Some(1),
            surface_indices: &[1],
        },
    ],
};

const PACK_RGPD: PackSpec = PackSpec {
    id: "rgpd",
    name: "RGPD / GDPR Compliance",
    description: "Data minimization, consent records, DSAR export/erasure workflows, and retention controls for EU privacy compliance.",
    decisions: &[
        DecisionSeed {
            code: "ADR-RGPD-001",
            title: "Verifiable Consent Ledger",
            statement: "Every optional processing purpose MUST record explicit opt-in timestamp, policy version, and withdrawal path.",
            rationale: "Demonstrates accountability under GDPR Article 7 during supervisory audits.",
        },
        DecisionSeed {
            code: "ADR-RGPD-002",
            title: "Automated Retention & Right to Erasure",
            statement: "Personal data MUST carry an explicit retention schedule and support verifiable deletion or anonymization.",
            rationale: "Enforces storage limitation (Art. 5) and right to erasure (Art. 17) systematically.",
        },
    ],
    personas: &[
        PersonaSeed {
            name: "Data Subject",
            role: "data_subject",
            plan: "public",
            context: "Individual exercising consent choices, data portability, or erasure requests.",
            frequency: UsageFrequency::Occasional,
            tech_comfort: TechComfort::Low,
            error_cost: ErrorCost::High,
        },
        PersonaSeed {
            name: "Data Protection Officer",
            role: "dpo",
            plan: "compliance",
            context: "Audits processing registers, approves DSAR completions, and tracks retention policies.",
            frequency: UsageFrequency::Weekly,
            tech_comfort: TechComfort::High,
            error_cost: ErrorCost::High,
        },
    ],
    objects: &[
        ObjectSeed {
            name: "ConsentRecord",
            description: "Append-only ledger of opt-in/opt-out choices per processing purpose.",
            table_name: "consent_records",
            fields: &[
                FieldSeed { name: "id", field_type: "uuid", required: true, notes: "Primary key" },
                FieldSeed { name: "subject_id", field_type: "uuid", required: true, notes: "Data subject reference" },
                FieldSeed { name: "purpose", field_type: "text", required: true, notes: "Processing purpose code" },
                FieldSeed { name: "granted", field_type: "boolean", required: true, notes: "Current consent state" },
            ],
            rls: &[
                (0, true, true, false, false),
                (1, true, false, false, false),
            ],
        },
        ObjectSeed {
            name: "DataSubjectRequest",
            description: "Tracked DSAR workflow (access, rectification, export, erasure) with statutory deadline.",
            table_name: "dsar_requests",
            fields: &[
                FieldSeed { name: "id", field_type: "uuid", required: true, notes: "Primary key" },
                FieldSeed { name: "request_type", field_type: "text", required: true, notes: "access | export | erasure | rectification" },
                FieldSeed { name: "due_at", field_type: "timestamptz", required: true, notes: "30-day statutory deadline" },
                FieldSeed { name: "status", field_type: "text", required: true, notes: "open | verifying | completed | rejected" },
            ],
            rls: &[
                (0, true, true, false, false),
                (1, true, true, true, false),
            ],
        },
    ],
    surfaces: &[
        SurfaceSeed {
            title: "Privacy & Consent Center",
            summary: "Self-service screen allowing users to inspect and withdraw granular consents.",
            kind: SurfaceKind::Page,
            zone: "privacy",
            object_indices: &[0],
            blocked_personas: &[],
        },
        SurfaceSeed {
            title: "DSAR Compliance Queue",
            summary: "DPO triage board monitoring statutory 30-day SLA for access and erasure requests.",
            kind: SurfaceKind::Page,
            zone: "compliance",
            object_indices: &[1],
            blocked_personas: &[0],
        },
    ],
    rules: &[
        RuleSeed {
            code: "RM-RGPD-001",
            title: "30-Day DSAR SLA",
            statement: "Every DataSubjectRequest MUST be fulfilled or formally extended within 30 calendar days.",
            severity: RuleSeverity::Must,
            object_index: Some(1),
            surface_indices: &[1],
        },
        RuleSeed {
            code: "RM-RGPD-002",
            title: "Easy Consent Withdrawal",
            statement: "Withdrawing consent MUST be as effortless as granting it from the Privacy & Consent Center.",
            severity: RuleSeverity::Must,
            object_index: Some(0),
            surface_indices: &[0],
        },
    ],
};

const ALL_PACKS: &[&PackSpec] = &[
    &PACK_SAAS_B2B,
    &PACK_ECOMMERCE,
    &PACK_DESIGN_AGENCY,
    &PACK_RGPD,
];

/// Returns metadata for all built-in curated Loom Packs.
#[must_use]
pub fn list_loom_packs() -> Vec<LoomPackMeta> {
    ALL_PACKS
        .iter()
        .map(|pack| LoomPackMeta {
            id: pack.id.to_owned(),
            name: pack.name.to_owned(),
            description: pack.description.to_owned(),
            decision_count: pack.decisions.len(),
            rule_count: pack.rules.len(),
            persona_count: pack.personas.len(),
            object_count: pack.objects.len(),
            surface_count: pack.surfaces.len(),
        })
        .collect()
}

/// Idempotently applies a built-in Loom Pack into `.routeloom/` without overwriting any
/// existing human-authored entities (matched case-insensitively by natural key).
pub fn apply_loom_pack(
    store: &RepoStore,
    pack_id: &str,
) -> Result<LoomPackApplyResult, StoreError> {
    let normalized_id = pack_id.trim().to_ascii_lowercase();
    let Some(pack) = ALL_PACKS.iter().find(|p| p.id == normalized_id) else {
        return Err(StoreError::UnknownLoomPack(pack_id.to_owned()));
    };

    let snapshot = store.load_snapshot()?;
    let now = Utc::now();
    let placeholder_rev: RevHash = PLACEHOLDER_REV.parse()?;
    let mut result = LoomPackApplyResult {
        pack_id: pack.id.to_owned(),
        ..LoomPackApplyResult::default()
    };

    let existing_decisions: BTreeMap<String, DecisionId> = snapshot
        .decisions
        .values()
        .map(|d| (d.code.trim().to_ascii_lowercase(), d.id.clone()))
        .collect();
    let existing_rules: BTreeMap<String, RuleId> = snapshot
        .rules
        .values()
        .map(|r| (r.code.trim().to_ascii_lowercase(), r.id.clone()))
        .collect();
    let existing_personas: BTreeMap<String, PersonaId> = snapshot
        .personas
        .values()
        .map(|p| (p.name.trim().to_ascii_lowercase(), p.id.clone()))
        .collect();
    let existing_objects: BTreeMap<String, ObjectId> = snapshot
        .objects
        .values()
        .map(|o| (o.name.trim().to_ascii_lowercase(), o.id.clone()))
        .collect();
    let existing_surfaces: BTreeMap<String, SurfaceId> = snapshot
        .surfaces
        .values()
        .map(|s| (s.title.trim().to_ascii_lowercase(), s.id.clone()))
        .collect();

    apply_decisions(
        store,
        pack,
        &existing_decisions,
        now,
        &placeholder_rev,
        &mut result,
    )?;
    let (persona_ids, pending_personas) =
        prepare_personas(pack, &existing_personas, now, &placeholder_rev, &mut result);
    let object_ids = apply_objects(
        store,
        pack,
        &existing_objects,
        &persona_ids,
        now,
        &placeholder_rev,
        &mut result,
    )?;
    let surface_ids = apply_surfaces(
        store,
        pack,
        &existing_surfaces,
        &object_ids,
        now,
        &placeholder_rev,
        &mut result,
    )?;
    for (p_idx, mut persona) in pending_personas {
        for (s_idx, s_seed) in pack.surfaces.iter().enumerate() {
            if s_seed.blocked_personas.contains(&p_idx) {
                if let Some(sid) = surface_ids.get(s_idx) {
                    persona
                        .surface_access
                        .insert(sid.clone(), PersonaAccessLevel::Blocked);
                }
            }
        }
        store.save_persona(&mut persona)?;
        result.personas_created += 1;
    }
    apply_rules(
        store,
        pack,
        &existing_rules,
        &object_ids,
        &surface_ids,
        now,
        &placeholder_rev,
        &mut result,
    )?;

    Ok(result)
}

fn apply_decisions(
    store: &RepoStore,
    pack: &PackSpec,
    existing: &BTreeMap<String, DecisionId>,
    now: chrono::DateTime<Utc>,
    placeholder_rev: &RevHash,
    result: &mut LoomPackApplyResult,
) -> Result<(), StoreError> {
    let mut seen = existing.clone();
    for seed in pack.decisions {
        let key = seed.code.to_ascii_lowercase();
        if seen.contains_key(&key) {
            result.skipped_existing += 1;
            continue;
        }
        let mut decision = Decision {
            id: DecisionId::generate(),
            code: seed.code.to_owned(),
            title: seed.title.to_owned(),
            status: DecisionStatus::Active,
            statement: seed.statement.to_owned(),
            rationale: seed.rationale.to_owned(),
            alternatives_rejected: Vec::new(),
            superseded_by: None,
            depends_on: Vec::new(),
            origin: format!("loom_pack:{}", pack.id),
            reviewed_by: None,
            created_at: now,
            updated_at: now,
            rev_hash: placeholder_rev.clone(),
            validated_refs: BTreeMap::new(),
        };
        store.save_decision(&mut decision)?;
        seen.insert(key, decision.id);
        result.decisions_created += 1;
    }
    Ok(())
}

fn prepare_personas(
    pack: &PackSpec,
    existing: &BTreeMap<String, PersonaId>,
    now: chrono::DateTime<Utc>,
    placeholder_rev: &RevHash,
    result: &mut LoomPackApplyResult,
) -> (Vec<PersonaId>, Vec<(usize, Persona)>) {
    let mut seen = existing.clone();
    let mut persona_ids = Vec::with_capacity(pack.personas.len());
    let mut pending = Vec::new();
    for (idx, seed) in pack.personas.iter().enumerate() {
        let key = seed.name.to_ascii_lowercase();
        if let Some(id) = seen.get(&key) {
            persona_ids.push(id.clone());
            result.skipped_existing += 1;
        } else {
            let persona = Persona {
                id: PersonaId::generate(),
                name: seed.name.to_owned(),
                role: seed.role.to_owned(),
                plan: seed.plan.to_owned(),
                context: seed.context.to_owned(),
                frequency: seed.frequency,
                tech_comfort: seed.tech_comfort,
                error_cost: seed.error_cost,
                created_at: now,
                updated_at: now,
                rev_hash: placeholder_rev.clone(),
                surface_access: BTreeMap::new(),
                validated_refs: BTreeMap::new(),
                field_constraints: None,
            };
            persona_ids.push(persona.id.clone());
            seen.insert(key, persona.id.clone());
            pending.push((idx, persona));
        }
    }
    (persona_ids, pending)
}

fn apply_objects(
    store: &RepoStore,
    pack: &PackSpec,
    existing: &BTreeMap<String, ObjectId>,
    persona_ids: &[PersonaId],
    now: chrono::DateTime<Utc>,
    placeholder_rev: &RevHash,
    result: &mut LoomPackApplyResult,
) -> Result<Vec<ObjectId>, StoreError> {
    let mut seen = existing.clone();
    let mut object_ids = Vec::with_capacity(pack.objects.len());
    for seed in pack.objects {
        let key = seed.name.to_ascii_lowercase();
        if let Some(id) = seen.get(&key) {
            object_ids.push(id.clone());
            result.skipped_existing += 1;
            continue;
        }
        let mut rls_matrix = BTreeMap::new();
        for &(p_idx, read, create, update, delete) in seed.rls {
            if let Some(pid) = persona_ids.get(p_idx) {
                rls_matrix.insert(
                    pid.clone(),
                    RlsPermissions {
                        read,
                        create,
                        update,
                        delete,
                    },
                );
            }
        }
        let mut obj = DomainObject {
            id: ObjectId::generate(),
            name: seed.name.to_owned(),
            description: seed.description.to_owned(),
            table_name: Some(seed.table_name.to_owned()),
            rls_enabled: Some(true),
            created_at: now,
            updated_at: now,
            rev_hash: placeholder_rev.clone(),
            endpoints: Vec::new(),
            fields: seed
                .fields
                .iter()
                .map(|f| ObjectField {
                    name: f.name.to_owned(),
                    field_type: f.field_type.to_owned(),
                    required: f.required,
                    notes: f.notes.to_owned(),
                })
                .collect(),
            raw_policies: Vec::new(),
            endpoint_audits: Vec::new(),
            rls_matrix,
            validated_refs: BTreeMap::new(),
            lifecycle: None,
        };
        store.save_object(&mut obj)?;
        object_ids.push(obj.id.clone());
        seen.insert(key, obj.id);
        result.objects_created += 1;
    }
    Ok(object_ids)
}

fn apply_surfaces(
    store: &RepoStore,
    pack: &PackSpec,
    existing: &BTreeMap<String, SurfaceId>,
    object_ids: &[ObjectId],
    now: chrono::DateTime<Utc>,
    placeholder_rev: &RevHash,
    result: &mut LoomPackApplyResult,
) -> Result<Vec<SurfaceId>, StoreError> {
    let mut seen = existing.clone();
    let mut surface_ids = Vec::with_capacity(pack.surfaces.len());
    for seed in pack.surfaces {
        let key = seed.title.to_ascii_lowercase();
        if let Some(id) = seen.get(&key) {
            surface_ids.push(id.clone());
            result.skipped_existing += 1;
            continue;
        }
        let object_refs = seed
            .object_indices
            .iter()
            .filter_map(|&idx| object_ids.get(idx).cloned())
            .collect();
        let mut surface = Surface {
            id: SurfaceId::generate(),
            title: seed.title.to_owned(),
            summary: seed.summary.to_owned(),
            kind: seed.kind,
            channel: None,
            fidelity: Fidelity::Intention,
            status: SurfaceStatus::Ghost,
            archetype: None,
            zone: Some(seed.zone.to_owned()),
            external_entry: false,
            object_refs,
            direct_object_refs: Vec::new(),
            replaces_surface_id: None,
            code_binding: None,
            states: SurfaceStates {
                normal: StateCoverage::Draft,
                empty: StateCoverage::Missing,
                loading: StateCoverage::Missing,
                error: StateCoverage::Missing,
                unauthorized: StateCoverage::Missing,
            },
            edges: Vec::new(),
            signals: Vec::new(),
            dom_probe_findings: Vec::new(),
            wireframe: None,
            validated_refs: BTreeMap::new(),
            created_at: now,
            updated_at: now,
            rev_hash: placeholder_rev.clone(),
        };
        store.save_surface(&mut surface)?;
        surface_ids.push(surface.id.clone());
        seen.insert(key, surface.id);
        result.surfaces_created += 1;
    }
    Ok(surface_ids)
}

#[allow(clippy::too_many_arguments)]
fn apply_rules(
    store: &RepoStore,
    pack: &PackSpec,
    existing: &BTreeMap<String, RuleId>,
    object_ids: &[ObjectId],
    surface_ids: &[SurfaceId],
    now: chrono::DateTime<Utc>,
    placeholder_rev: &RevHash,
    result: &mut LoomPackApplyResult,
) -> Result<(), StoreError> {
    let mut seen = existing.clone();
    for seed in pack.rules {
        let key = seed.code.to_ascii_lowercase();
        if seen.contains_key(&key) {
            result.skipped_existing += 1;
            continue;
        }
        let mut rule = BusinessRule {
            id: RuleId::generate(),
            code: seed.code.to_owned(),
            title: seed.title.to_owned(),
            statement: seed.statement.to_owned(),
            severity: seed.severity,
            object_id: seed
                .object_index
                .and_then(|idx| object_ids.get(idx).cloned()),
            created_at: now,
            updated_at: now,
            rev_hash: placeholder_rev.clone(),
            surface_ids: seed
                .surface_indices
                .iter()
                .filter_map(|&idx| surface_ids.get(idx).cloned())
                .collect(),
            validated_refs: BTreeMap::new(),
        };
        store.save_rule(&mut rule)?;
        seen.insert(key, rule.id);
        result.rules_created += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_all_four_curated_packs() {
        let packs = list_loom_packs();
        let ids: Vec<&str> = packs.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["saas-b2b", "ecommerce", "design-agency", "rgpd"]);
        for pack in packs {
            assert!(pack.decision_count > 0);
            assert!(pack.rule_count > 0);
            assert!(pack.persona_count > 0);
            assert!(pack.object_count > 0);
            assert!(pack.surface_count > 0);
        }
    }

    #[test]
    fn applies_pack_idempotently_without_overwriting_human_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = RepoStore::new(dir.path());
        store.init("Test App", "Idempotency test").expect("init");

        // Pre-seed a human-authored decision matching ADR-SAAS-001.
        let now = Utc::now();
        let mut human_dec = Decision {
            id: DecisionId::generate(),
            code: "ADR-SAAS-001".to_owned(),
            title: "Custom Human Tenant Decision".to_owned(),
            status: DecisionStatus::Active,
            statement: "Human-authored statement that must never be overwritten.".to_owned(),
            rationale: "Custom rationale".to_owned(),
            alternatives_rejected: Vec::new(),
            superseded_by: None,
            depends_on: Vec::new(),
            origin: "human".to_owned(),
            reviewed_by: Some("lead".to_owned()),
            created_at: now,
            updated_at: now,
            rev_hash: PLACEHOLDER_REV.parse().expect("rev"),
            validated_refs: BTreeMap::new(),
        };
        store.save_decision(&mut human_dec).expect("save human dec");

        let first = apply_loom_pack(&store, "saas-b2b").expect("first apply");
        assert_eq!(first.pack_id, "saas-b2b");
        assert_eq!(first.decisions_created, 1);
        assert_eq!(first.skipped_existing, 1);
        assert_eq!(first.personas_created, 3);
        assert_eq!(first.objects_created, 3);
        assert_eq!(first.surfaces_created, 3);
        assert_eq!(first.rules_created, 2);

        // Second apply must create nothing and skip everything.
        let second = apply_loom_pack(&store, "saas-b2b").expect("second apply");
        assert_eq!(second.decisions_created, 0);
        assert_eq!(second.personas_created, 0);
        assert_eq!(second.objects_created, 0);
        assert_eq!(second.surfaces_created, 0);
        assert_eq!(second.rules_created, 0);
        assert_eq!(second.skipped_existing, 13);

        // Verify the human-authored decision remained intact.
        let snap = store.load_snapshot().expect("load snapshot");
        let kept = snap
            .decisions
            .get(&human_dec.id)
            .expect("human decision preserved");
        assert_eq!(kept.title, "Custom Human Tenant Decision");
        assert_eq!(kept.origin, "human");
    }

    #[test]
    fn rejects_unknown_pack_id() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = RepoStore::new(dir.path());
        store.init("Test App", "").expect("init");
        let err = apply_loom_pack(&store, "does-not-exist").expect_err("expected error");
        assert!(matches!(err, StoreError::UnknownLoomPack(_)));
    }
}
