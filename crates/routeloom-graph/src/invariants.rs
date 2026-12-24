//! Automatic operational invariants and 4 stress profiles injected into Contracts.

use routeloom_model::DomainObject;

/// Renders the automatic operational invariants section (idempotence, optimistic locking,
/// money/UTC conventions) and the 4 mandatory stress profiles for a set of domain objects.
#[must_use]
pub fn build_operational_invariants_markdown(objects: &[&DomainObject]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut needs_idempotency = false;
    let mut needs_optimistic_lock = false;
    let mut needs_money_utc = false;

    for obj in objects {
        let key = format!(
            "{} {}",
            obj.name.to_ascii_lowercase(),
            obj.table_name.as_deref().unwrap_or("").to_ascii_lowercase()
        );
        if [
            "payment", "stripe", "invoice", "facture", "order", "commande", "webhook", "email",
            "send", "envoi", "billing",
        ]
        .iter()
        .any(|k| key.contains(k))
            || obj
                .endpoints
                .iter()
                .any(|ep| ep.starts_with("POST ") && ep.to_ascii_lowercase().contains("webhook"))
        {
            needs_idempotency = true;
        }
        if obj.fields.iter().any(|f| {
            let n = f.name.to_ascii_lowercase();
            n == "version" || n == "updated_at" || n == "lock_version"
        }) || obj.lifecycle.is_some()
        {
            needs_optimistic_lock = true;
        }
        if obj.fields.iter().any(|f| {
            let n = f.name.to_ascii_lowercase();
            n.contains("amount")
                || n.contains("price")
                || n.contains("montant")
                || n.contains("total")
                || n.contains("cents")
                || n.ends_with("_at")
        }) {
            needs_money_utc = true;
        }
    }

    if needs_idempotency {
        lines.push(
            "**Idempotence** : exiger une `Idempotency-Key` (ou contrainte unique SQL) sur toute création de paiement, facture, commande, webhook ou envoi d'email."
                .to_owned(),
        );
    }
    if needs_optimistic_lock {
        lines.push(
            "**Concurrence** : appliquer un verrou optimiste (`updated_at` / `version`) sur les mutations et transitions de cycle de vie pour éviter les écrasements silencieux."
                .to_owned(),
        );
    }
    if needs_money_utc {
        lines.push(
            "**Montants & Temps** : stocker les montants en entiers (`cents` / centimes), jamais en flottants, et normaliser les dates en UTC (`ISO-8601`)."
                .to_owned(),
        );
    }

    lines.push("**Profil de stress 1 — Vide (0 ligne)** : état vide explicite avec action primaire claire.".to_owned());
    lines.push("**Profil de stress 2 — Nominal (5–20 lignes)** : hiérarchie visuelle lisible et action principale accessible sans scroll excessif.".to_owned());
    lines.push("**Profil de stress 3 — Extrême** : textes très longs (`truncate`/`break-words`), caractères spéciaux, doublons et erreur réseau réessayable.".to_owned());
    lines.push("**Profil de stress 4 — Volume (1 000+ lignes)** : pagination/virtualisation obligatoire, aucun gel DOM ni requête N+1.".to_owned());

    lines
}
