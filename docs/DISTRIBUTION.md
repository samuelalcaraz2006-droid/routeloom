# Distribution & Installation (RouteLoom)

RouteLoom est distribué sous licence **Apache-2.0**, local-first et sans télémétrie. Ce guide décrit les canaux de diffusion et les modes d'installation prévus pour les releases **`v0.3.0`** (puis **`v1.0.0`** après stabilisation terrain).

> **État actuel (`staging`)** : les fichiers d'empaquetage (`dist-workspace.toml`, `packaging/npm/`, `packaging/homebrew/`, `.github/workflows/release.yml`) sont prêts localement. Aucune publication distante n'est déclenchée tant que la release `v0.3.0` n'est pas coupée depuis `main`.

---

## 1. Canaux de diffusion calmes (`canary` vs `stable`)

Pour éviter toute fatigue de mise à jour (`ADR-0014`) :

| Canal | Branche | Format de tag | Public |
| :--- | :--- | :--- | :--- |
| **`stable`** *(défaut)* | `main` | `v0.3.0`, `v0.4.0`, `v1.0.0` | Utilisateurs finaux — releases groupées et testées |
| **`canary`** *(opt-in)* | `staging` | `v0.3.0-alpha.N`, `v0.3.0-rc.N` | Tests terrain et contributeurs |

---

## 2. Installation en 1 commande

### `npx routeloom` (zéro-Rust, supply-chain clean)

Le wrapper [`packaging/npm/routeloom/`](../packaging/npm/routeloom/) résout le binaire natif via `optionalDependencies` :

- **Zéro script `postinstall` / `preinstall` / `install`**
- **Zéro téléchargement réseau caché**
- Exécution directe du binaire précompilé pour `darwin-arm64`, `darwin-x64`, `linux-x64`, `linux-arm64`, `win32-x64`

```bash
npx routeloom --version
npx routeloom init
```

> Si vous installez avec `--omit=optional` ou `--no-optional`, le lanceur affiche un diagnostic explicite avec les alternatives locales.

### Homebrew (macOS & Linux)

Modèle de formule disponible dans [`packaging/homebrew/routeloom.rb`](../packaging/homebrew/routeloom.rb) :

```bash
brew install samuelalcaraz2006-droid/tap/routeloom
routeloom --version
```

### Cargo (depuis les sources)

```bash
cargo install --locked --git https://github.com/samuelalcaraz2006-droid/routeloom routeloom-cli
```

En local dans le dépôt :

```bash
cargo build --release --locked --bin routeloom
```

---

## 3. Intégrité : SHA-256, SBOM & Cosign (keyless)

Le workflow [`.github/workflows/release.yml`](../.github/workflows/release.yml) prépare pour chaque tag `v*` :

1. **Archives multi-plateformes** (`tar.xz` / `zip`) générées avec `--locked` (reproductibilité du graphe de dépendances).
2. **`SHA256SUMS`** consolidé vérifiable localement :
   ```bash
   sha256sum -c SHA256SUMS
   ```
3. **SBOM CycloneDX** (`routeloom-<tag>.cdx.json`) produit via `anchore/sbom-action`.
4. **Signature Cosign keyless (Sigstore OIDC)** *(placeholder activable lors du cut `v0.3.0`)* :
   ```bash
   cosign verify-blob \
     --bundle routeloom-cli-x86_64-unknown-linux-gnu.tar.xz.bundle \
     --certificate-identity-regexp "^https://github.com/samuelalcaraz2006-droid/routeloom/" \
     --certificate-oidc-issuer "https://token.actions.githubusercontent.com" \
     routeloom-cli-x86_64-unknown-linux-gnu.tar.xz
   ```

---

## 4. Vérification offline / air-gapped

RouteLoom fonctionne intégralement sans accès Internet :

1. Transférez sur la machine isolée : l'archive plateforme, `SHA256SUMS`, le SBOM `*.cdx.json` et (dès `v0.3.0`) le fichier `*.bundle`.
2. Vérifiez l'empreinte `SHA256SUMS` hors-ligne avant extraction.
3. Lancez le daemon / CLI en mode strict :
   ```bash
   routeloom serve --offline --no-ai
   ```
   - Aucun appel réseau sortant (BYO-AI et écritures HTTP tracker live refusés explicitement).
   - La route `POST /api/tracker/sync` renvoie uniquement des plans `dry_run: true` et payloads JSON/Markdown prêts pour import manuel (`Linear`, `GitHub Issues`, `Jira`).
