#![forbid(unsafe_code)]
//! Read-only static multi-stack scanner for Vite/React Router, `SvelteKit`, Nuxt,
//! Prisma, Drizzle, and `OpenAPI` specifications.

mod frontend;
mod openapi;
mod schema;
mod security;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::frontend::{scan_nuxt_file, scan_react_router_file, scan_sveltekit_file};
use crate::openapi::scan_openapi_file;
use crate::schema::{scan_drizzle_file, scan_prisma_file};
use crate::security::{is_denied_path, MAX_SCAN_DEPTH};

/// Errors returned by [`scan_multistack`].
#[derive(Debug, Error)]
pub enum MultistackScanError {
    #[error("invalid repository root directory `{0}`")]
    InvalidRoot(PathBuf),
}

/// Supported frontend, schema, and API specification stacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MultistackKind {
    ViteReactRouter,
    SvelteKit,
    Nuxt,
    Prisma,
    Drizzle,
    OpenApi,
}

/// Route or API endpoint discovered across any supported stack.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MultistackRoute {
    pub stack: MultistackKind,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    pub source_file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Domain entity / database table discovered from Prisma or Drizzle schemas.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MultistackEntity {
    pub stack: MultistackKind,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_name: Option<String>,
    #[serde(default)]
    pub fields: Vec<String>,
    pub source_file: String,
}

/// Structured output emitted by [`scan_multistack`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultistackScanSummary {
    pub detected_stacks: Vec<MultistackKind>,
    pub routes: Vec<MultistackRoute>,
    pub entities: Vec<MultistackEntity>,
    pub scanned_files: usize,
}

/// Runs all read-only static multi-stack scanners on `repo_root`.
pub fn scan_multistack(repo_root: &Path) -> Result<MultistackScanSummary, MultistackScanError> {
    let canonical_root = fs::canonicalize(repo_root)
        .map_err(|_| MultistackScanError::InvalidRoot(repo_root.to_path_buf()))?;
    if !canonical_root.is_dir() {
        return Err(MultistackScanError::InvalidRoot(canonical_root));
    }

    let mut routes = BTreeSet::new();
    let mut entities = BTreeSet::new();
    let mut scanned_files = 0usize;

    let walker = WalkBuilder::new(&canonical_root)
        .follow_links(false)
        .hidden(false)
        .max_depth(Some(MAX_SCAN_DEPTH))
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !matches!(
                name.as_ref(),
                ".git" | "node_modules" | ".next" | ".svelte-kit" | ".nuxt" | "target" | "dist"
            )
        })
        .build();

    for entry in walker.flatten() {
        let path = entry.path();
        if entry.file_type().is_some_and(|ft| ft.is_dir()) {
            continue;
        }
        let rel = path.strip_prefix(&canonical_root).unwrap_or(path);
        if is_denied_path(rel) {
            continue;
        }

        let mut touched = false;
        touched |= scan_sveltekit_file(&canonical_root, path, &mut routes);
        touched |= scan_nuxt_file(&canonical_root, path, &mut routes);
        touched |= scan_openapi_file(&canonical_root, path, &mut routes);
        touched |= scan_prisma_file(&canonical_root, path, &mut entities);
        touched |= scan_drizzle_file(&canonical_root, path, &mut entities);
        touched |= scan_react_router_file(&canonical_root, path, &mut routes);

        if touched {
            scanned_files += 1;
        }
    }

    let mut detected_set = BTreeSet::new();
    for route in &routes {
        detected_set.insert(route.stack);
    }
    for entity in &entities {
        detected_set.insert(entity.stack);
    }

    Ok(MultistackScanSummary {
        detected_stacks: detected_set.into_iter().collect(),
        routes: routes.into_iter().collect(),
        entities: entities.into_iter().collect(),
        scanned_files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_vite_react_router_jsx_and_create_browser_router() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("src")).expect("mkdir");
        fs::write(
            root.join("src/App.tsx"),
            r#"import { Routes, Route } from "react-router-dom";
export function App() {
  return (
    <Routes>
      <Route path="/" element={<Home />} />
      <Route path="/pricing" element={<Pricing />} />
      <Route path='/projects/:id' element={<Project />} />
    </Routes>
  );
}
"#,
        )
        .expect("write App.tsx");
        fs::write(
            root.join("src/router.tsx"),
            r#"import { createBrowserRouter } from "react-router-dom";
export const router = createBrowserRouter([
  {
    path: "/dashboard",
    children: [
      { path: "billing" },
      { path: "settings" },
    ],
  },
]);
"#,
        )
        .expect("write router.tsx");

        let summary = scan_multistack(root).expect("scan");
        assert!(summary
            .detected_stacks
            .contains(&MultistackKind::ViteReactRouter));
        let paths: BTreeSet<&str> = summary
            .routes
            .iter()
            .filter(|r| r.stack == MultistackKind::ViteReactRouter)
            .map(|r| r.path.as_str())
            .collect();
        assert!(paths.contains("/"));
        assert!(paths.contains("/pricing"));
        assert!(paths.contains("/projects/:id"));
        assert!(paths.contains("/dashboard"));
        assert!(paths.contains("/dashboard/billing"));
        assert!(paths.contains("/dashboard/settings"));
    }

    #[test]
    fn scans_sveltekit_routes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("src/routes/(app)/orders/[id]")).expect("mkdir");
        fs::write(root.join("src/routes/+page.svelte"), "<h1>Home</h1>").expect("write root");
        fs::write(root.join("src/routes/+layout.svelte"), "<slot />").expect("write layout");
        fs::write(
            root.join("src/routes/(app)/orders/[id]/+page.svelte"),
            "<h1>Order</h1>",
        )
        .expect("write order");

        let summary = scan_multistack(root).expect("scan");
        assert!(summary.detected_stacks.contains(&MultistackKind::SvelteKit));
        let paths: Vec<&str> = summary
            .routes
            .iter()
            .filter(|r| r.stack == MultistackKind::SvelteKit)
            .map(|r| r.path.as_str())
            .collect();
        assert_eq!(paths, vec!["/", "/orders/[id]"]);
    }

    #[test]
    fn scans_nuxt_pages() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("pages/users")).expect("mkdir");
        fs::write(root.join("pages/index.vue"), "<template />").expect("write index");
        fs::write(root.join("pages/about.vue"), "<template />").expect("write about");
        fs::write(root.join("pages/users/index.vue"), "<template />").expect("write users index");
        fs::write(root.join("pages/users/[id].vue"), "<template />").expect("write user detail");

        let summary = scan_multistack(root).expect("scan");
        assert!(summary.detected_stacks.contains(&MultistackKind::Nuxt));
        let paths: Vec<&str> = summary
            .routes
            .iter()
            .filter(|r| r.stack == MultistackKind::Nuxt)
            .map(|r| r.path.as_str())
            .collect();
        assert_eq!(paths, vec!["/", "/about", "/users", "/users/[id]"]);
    }

    #[test]
    fn scans_prisma_models() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("prisma")).expect("mkdir");
        fs::write(
            root.join("prisma/schema.prisma"),
            r#"model Workspace {
  id    String @id @default(cuid())
  name  String
  // inline comment
  users User[]
  @@map("workspaces")
}

model User {
  id    String @id
  email String @unique
}
"#,
        )
        .expect("write schema.prisma");

        let summary = scan_multistack(root).expect("scan");
        assert!(summary.detected_stacks.contains(&MultistackKind::Prisma));
        let ws = summary
            .entities
            .iter()
            .find(|e| e.name == "Workspace")
            .expect("workspace");
        assert_eq!(ws.table_name.as_deref(), Some("workspaces"));
        assert_eq!(ws.fields, vec!["id", "name", "users"]);
        let user = summary
            .entities
            .iter()
            .find(|e| e.name == "User")
            .expect("user");
        assert_eq!(user.table_name, None);
        assert_eq!(user.fields, vec!["id", "email"]);
    }

    #[test]
    fn scans_drizzle_pg_tables() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("src/db")).expect("mkdir");
        fs::write(
            root.join("src/db/schema.ts"),
            r#"import { pgTable, text, uuid } from "drizzle-orm/pg-core";

export const invoices = pgTable("invoices", {
  id: uuid("id").primaryKey(),
  customerEmail: text("customer_email").notNull(),
  status: text("status").default("draft"),
});

export const lineItems = pgTable('invoice_items', {
  id: uuid('id').primaryKey(),
  label: text('label'),
});
"#,
        )
        .expect("write schema.ts");

        let summary = scan_multistack(root).expect("scan");
        assert!(summary.detected_stacks.contains(&MultistackKind::Drizzle));
        let invoices = summary
            .entities
            .iter()
            .find(|e| e.name == "invoices")
            .expect("invoices");
        assert_eq!(invoices.table_name.as_deref(), Some("invoices"));
        assert_eq!(invoices.fields, vec!["id", "customerEmail", "status"]);
        let items = summary
            .entities
            .iter()
            .find(|e| e.name == "lineItems")
            .expect("lineItems");
        assert_eq!(items.table_name.as_deref(), Some("invoice_items"));
        assert_eq!(items.fields, vec!["id", "label"]);
    }

    #[test]
    fn scans_openapi_json_and_yaml() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("docs")).expect("mkdir");
        fs::write(
            root.join("openapi.json"),
            r#"{
  "openapi": "3.1.0",
  "paths": {
    "/v1/customers": {
      "get": { "operationId": "listCustomers" },
      "post": { "summary": "Create customer" }
    }
  }
}"#,
        )
        .expect("write openapi.json");
        fs::write(
            root.join("docs/openapi.yaml"),
            r#"openapi: 3.1.0
info:
  title: Example
paths:
  /v1/orders:
    get:
      operationId: listOrders
    post:
      summary: Create order
  "/v1/orders/{id}":
    delete:
      operationId: deleteOrder
components:
  schemas: {}
"#,
        )
        .expect("write openapi.yaml");

        let summary = scan_multistack(root).expect("scan");
        assert!(summary.detected_stacks.contains(&MultistackKind::OpenApi));
        let triples: BTreeSet<(&str, Option<&str>, Option<&str>)> = summary
            .routes
            .iter()
            .filter(|r| r.stack == MultistackKind::OpenApi)
            .map(|r| (r.path.as_str(), r.method.as_deref(), r.name.as_deref()))
            .collect();
        assert!(triples.contains(&("/v1/customers", Some("GET"), Some("listCustomers"))));
        assert!(triples.contains(&("/v1/customers", Some("POST"), Some("Create customer"))));
        assert!(triples.contains(&("/v1/orders", Some("GET"), Some("listOrders"))));
        assert!(triples.contains(&("/v1/orders", Some("POST"), Some("Create order"))));
        assert!(triples.contains(&("/v1/orders/{id}", Some("DELETE"), Some("deleteOrder"))));
    }
}
