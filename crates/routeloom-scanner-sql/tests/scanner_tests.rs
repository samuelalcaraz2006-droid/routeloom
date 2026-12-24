use std::fs;
use std::path::Path;

use routeloom_model::{RlsPermissions, SqlPolicySummary};
use routeloom_ports::{DomainScannerPort, SqlScanOptions};
use routeloom_scanner_sql::sql_parser::split_sql_statements;
use routeloom_scanner_sql::ts_roles::extract_roles_from_ts_source;
use routeloom_scanner_sql::{compute_rls_for_role, SqlDomainScanner};
use tempfile::TempDir;

fn write_file(root: &Path, rel: &str, contents: &str) {
    let full = root.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(full, contents).expect("write fixture");
}

#[test]
fn splits_sql_handling_comments_quotes_and_dollar_blocks() {
    let sql = r#"
        -- leading line comment; ignored
        /* outer /* nested ; comment */ still comment ; */
        CREATE TABLE orders (
            id uuid PRIMARY KEY,
            note text DEFAULT 'it''s a ; literal'
        );
        CREATE FUNCTION notify_order() RETURNS trigger AS $$
        BEGIN
            PERFORM pg_notify('orders', 'created;ok');
            RETURN NEW;
        END;
        $$ LANGUAGE plpgsql;
        CREATE FUNCTION tagged_fn() RETURNS void AS $body$
        BEGIN
            PERFORM $inner$a;b$inner$;
        END;
        $body$ LANGUAGE plpgsql;
        SELECT "weird;col""name" FROM orders;
    "#;

    let stmts = split_sql_statements(sql);
    assert_eq!(stmts.len(), 4);
    assert!(stmts[0].starts_with("CREATE TABLE orders"));
    assert!(stmts[1].contains("PERFORM pg_notify"));
    assert!(stmts[2].contains("$inner$a;b$inner$"));
    assert!(stmts[3].contains("\"weird;col\"\"name\""));
}

#[test]
fn replays_ddl_lifecycle_and_policies_chronologically() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();
    seed_ddl_lifecycle_migrations(root);

    let res = SqlDomainScanner
        .scan_domain(root, &SqlScanOptions::default())
        .expect("scan domain");

    assert_eq!(res.scanner_name, "scanner-sql");
    assert_eq!(res.scanned_files, 3);

    // Internal schemas & dropped tables must be excluded.
    let names: Vec<&str> = res.objects.iter().map(|o| o.table_name.as_str()).collect();
    assert_eq!(names, vec!["archived_items", "invoices", "orders"]);

    let orders = res
        .objects
        .iter()
        .find(|o| o.table_name == "orders")
        .expect("orders object");
    assert!(orders.rls_enabled);
    assert_eq!(orders.display_name, "Orders");

    let field_names: Vec<&str> = orders.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        field_names,
        vec!["id", "total", "created_at", "invoice_id", "status"]
    );
    assert!(orders.fields[0].required);
    assert_eq!(orders.fields[1].field_type, "numeric(10, 2)");
    assert!(orders.fields[1].required);
    assert_eq!(orders.fields[2].field_type, "timestamp with time zone");
    assert_eq!(orders.fields[3].notes, "REFERENCES invoices(id)");
    assert_eq!(orders.fields[4].name, "status");
    assert!(orders.fields[4].required);

    // Policy overwrite & DROP POLICY check
    let policy_names: Vec<&str> = orders.policies.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        policy_names,
        vec![
            "orders_admin_all",
            "orders_helper_update",
            "orders_member_read",
            "orders_service_only"
        ]
    );
    let member_pol = orders
        .policies
        .iter()
        .find(|p| p.name == "orders_member_read")
        .expect("member policy");
    assert_eq!(member_pol.app_roles, vec!["member", "viewer"]);
    assert_eq!(
        member_pol.source_file.as_str(),
        "supabase/migrations/002_evolve.sql"
    );

    let helper_pol = orders
        .policies
        .iter()
        .find(|p| p.name == "orders_helper_update")
        .expect("helper policy");
    assert_eq!(helper_pol.app_roles, vec!["editor"]);
    assert!(helper_pol.commands.update);
    assert!(!helper_pol.commands.delete);

    // Renamed table kept its policy
    let archived = res
        .objects
        .iter()
        .find(|o| o.table_name == "archived_items")
        .expect("archived_items");
    assert_eq!(archived.policies.len(), 1);
    assert_eq!(archived.policies[0].name, "archived_read");

    let invoices = res
        .objects
        .iter()
        .find(|o| o.table_name == "invoices")
        .expect("invoices");
    assert!(!invoices.rls_enabled);

    // Roles merged and sorted with humanized display names
    let role_names: Vec<&str> = res.roles.iter().map(|r| r.role.as_str()).collect();
    assert_eq!(role_names, vec!["admin", "editor", "member", "viewer"]);
    assert_eq!(res.roles[0].display_name, "Admin");
}

fn seed_ddl_lifecycle_migrations(root: &Path) {
    write_file(
        root,
        "supabase/migrations/001_init.sql",
        r"
        CREATE TYPE public.member_role AS ENUM ('admin', 'member');

        CREATE TABLE IF NOT EXISTS public.orders (
            id uuid PRIMARY KEY,
            code varchar(32) NOT NULL UNIQUE,
            total numeric(10, 2) NOT NULL DEFAULT 0,
            created_at timestamp with time zone NOT NULL DEFAULT now(),
            invoice_id uuid REFERENCES public.invoices(id) ON DELETE SET NULL,
            CONSTRAINT orders_total_non_neg CHECK (total >= 0),
            UNIQUE (code)
        );

        CREATE TABLE public.invoices (
            id uuid PRIMARY KEY,
            number text NOT NULL
        );

        CREATE TABLE public.temp_scratch (
            id int PRIMARY KEY
        );

        CREATE TABLE auth.users (
            id uuid PRIMARY KEY
        );

        CREATE TABLE storage.objects (
            id uuid PRIMARY KEY
        );

        ALTER TABLE public.orders ENABLE ROW LEVEL SECURITY;
        ALTER TABLE public.invoices ENABLE ROW LEVEL SECURITY;

        CREATE POLICY orders_admin_all ON public.orders
            FOR ALL TO authenticated
            USING (role = 'admin');

        CREATE POLICY orders_member_read ON public.orders
            FOR SELECT TO authenticated
            USING (role IN ('member', 'viewer'));

        CREATE POLICY orders_stale ON public.orders
            FOR DELETE TO authenticated
            USING (role = 'member');
        ",
    );

    write_file(
        root,
        "supabase/migrations/002_evolve.sql",
        r"
        ALTER TYPE public.member_role ADD VALUE IF NOT EXISTS 'viewer';

        ALTER TABLE public.orders
            ADD COLUMN IF NOT EXISTS status text NOT NULL DEFAULT 'draft',
            ADD CONSTRAINT orders_status_chk CHECK (status <> ''),
            DROP COLUMN code;

        DROP POLICY IF EXISTS orders_stale ON public.orders;

        -- Overwrite existing policy cleanly
        CREATE POLICY orders_member_read ON public.orders
            FOR SELECT TO authenticated
            USING (role = ANY (ARRAY['member'::text, 'viewer'::text]));

        CREATE POLICY orders_service_only ON public.orders
            FOR ALL TO service_role
            USING (true);

        CREATE POLICY orders_helper_update ON public.orders
            FOR UPDATE TO authenticated
            USING (public.has_role(auth.uid(), 'editor') AND role != 'banned');

        ALTER TABLE public.invoices DISABLE ROW LEVEL SECURITY;
        ALTER TABLE public.temp_scratch RENAME TO archived_items;
        CREATE POLICY archived_read ON public.archived_items FOR SELECT TO authenticated USING (true);
        DROP TABLE public.temp_scratch;
        ",
    );

    write_file(
        root,
        "supabase/migrations/003_cleanup.sql",
        r"
        CREATE TABLE public.ephemeral (id uuid PRIMARY KEY);
        CREATE POLICY eph_pol ON public.ephemeral FOR SELECT TO public USING (true);
        DROP TABLE IF EXISTS public.ephemeral;
        ",
    );
}

#[test]
fn extracts_ts_roles_from_unions_enums_and_records() {
    let source = r"
        export type MemberRole = 'admin' | 'member' | 'team_lead' | '' | '/dashboard' | 'not a role';
        export type UnrelatedUnion = 'foo' | 'bar';

        export enum UserRole {
            Viewer = 'viewer',
            Auditor = 'auditor',
        }

        export type RoleKeyMap = Record<'owner' | 'billing', boolean>;

        export const ROLE_LABELS: Record<MemberRole, string> = {
            admin: 'Admin',
            member: 'Member',
            team_lead: 'Team lead',
        };

        export const roleConfig = {
            enabled: true,
            maxRetries: 3,
        };
    ";

    let roles = extract_roles_from_ts_source(Path::new("src/lib/roles.ts"), source);
    assert_eq!(
        roles,
        vec![
            "admin",
            "auditor",
            "billing",
            "member",
            "owner",
            "team_lead",
            "viewer"
        ]
    );
}

#[test]
fn merges_sql_and_ts_roles_with_display_names() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    write_file(
        root,
        "supabase/migrations/001.sql",
        "CREATE TYPE app_role AS ENUM ('admin', 'chef_equipe');",
    );
    write_file(
        root,
        "src/auth/roles.ts",
        "export type AppRole = 'admin' | 'viewer';",
    );
    write_file(
        root,
        "src/auth/roles.test.ts",
        "export type TestRole = 'ghost_role';",
    );
    write_file(
        root,
        "src/__tests__/auth-roles.ts",
        "export type IgnoredRole = 'ignored_role';",
    );

    let res = SqlDomainScanner
        .scan_domain(root, &SqlScanOptions::default())
        .expect("scan domain");

    let names: Vec<(&str, &str)> = res
        .roles
        .iter()
        .map(|r| (r.role.as_str(), r.display_name.as_str()))
        .collect();
    assert_eq!(
        names,
        vec![
            ("admin", "Admin"),
            ("chef_equipe", "Chef equipe"),
            ("viewer", "Viewer"),
        ]
    );
    let admin = res.roles.iter().find(|r| r.role == "admin").expect("admin");
    assert!(admin.sources.iter().any(|s| s.starts_with("sql:enum:")));
    assert!(admin.sources.iter().any(|s| s.starts_with("ts:")));
}

#[test]
fn ignores_non_role_words_and_dto_type_literals() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    write_file(
        root,
        "supabase/migrations/001.sql",
        "CREATE TYPE public.controle_status AS ENUM ('ok', 'ko');",
    );
    write_file(
        root,
        "src/lib/controle-3-voies.ts",
        r"
        export type ControleRole = { totalCents: number; lineItems: string[] };
        export type ControleResult = 'matched' | 'mismatch';
        ",
    );
    write_file(
        root,
        "src/lib/auth/roles.ts",
        r"
        export type MemberRole = 'owner' | 'member' | 'viewer';
        export type RoleDto = { totalOrderCents: number; hasReceipt: boolean };
        export const ROLE_RANK: Record<MemberRole, number> = {
            owner: 3,
            member: 2,
            viewer: 1,
        };
        export const ROLE_META: Record<string, string> = {
            shouldIgnoreMe: 'nope',
        };
        ",
    );

    let res = SqlDomainScanner
        .scan_domain(root, &SqlScanOptions::default())
        .expect("scan domain");

    let roles: Vec<&str> = res.roles.iter().map(|r| r.role.as_str()).collect();
    assert_eq!(roles, vec!["member", "owner", "viewer"]);
}

#[test]
fn compute_rls_for_role_respects_app_and_sql_roles() {
    let policies = vec![
        SqlPolicySummary {
            name: "admin_all".to_owned(),
            sql_roles: vec!["authenticated".to_owned()],
            app_roles: vec!["admin".to_owned()],
            commands: RlsPermissions {
                read: true,
                create: true,
                update: true,
                delete: true,
            },
        },
        SqlPolicySummary {
            name: "member_read".to_owned(),
            sql_roles: vec!["authenticated".to_owned()],
            app_roles: vec!["member".to_owned()],
            commands: RlsPermissions {
                read: true,
                create: false,
                update: false,
                delete: false,
            },
        },
        SqlPolicySummary {
            name: "auth_insert".to_owned(),
            sql_roles: vec!["authenticated".to_owned()],
            app_roles: vec![],
            commands: RlsPermissions {
                read: false,
                create: true,
                update: false,
                delete: false,
            },
        },
        SqlPolicySummary {
            name: "anon_read".to_owned(),
            sql_roles: vec!["anon".to_owned()],
            app_roles: vec![],
            commands: RlsPermissions {
                read: true,
                create: false,
                update: false,
                delete: false,
            },
        },
        SqlPolicySummary {
            name: "service_only".to_owned(),
            sql_roles: vec!["service_role".to_owned()],
            app_roles: vec![],
            commands: RlsPermissions {
                read: true,
                create: true,
                update: true,
                delete: true,
            },
        },
    ];

    let admin = compute_rls_for_role("admin", &policies).expect("admin perms");
    assert!(admin.read && admin.create && admin.update && admin.delete);

    // `member` gets member_read + auth_insert, NOT admin_all, anon_read, or service_only.
    let member = compute_rls_for_role("MEMBER", &policies).expect("member perms");
    assert!(member.read && member.create && !member.update && !member.delete);

    // Arbitrary app role does NOT get `anon` or `service_role` policies.
    let anon_only = vec![policies[3].clone(), policies[4].clone()];
    assert_eq!(compute_rls_for_role("viewer", &anon_only), None);

    let anon = compute_rls_for_role("anon", &anon_only).expect("anon perms");
    assert!(anon.read && !anon.create && !anon.update && !anon.delete);

    let service = compute_rls_for_role("service_role", &anon_only).expect("service perms");
    assert!(service.read && service.create && service.update && service.delete);

    assert_eq!(compute_rls_for_role("   ", &policies), None);
}

#[test]
fn security_skips_tests_seed_env_oversized_and_symlink_escape() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path().join("repo");
    fs::create_dir_all(&root).expect("create repo");
    let outside = tmp.path().join("outside.sql");
    fs::write(&outside, "CREATE TABLE leaked (id uuid PRIMARY KEY);").expect("write outside");

    write_file(
        &root,
        "supabase/migrations/001_valid.sql",
        "CREATE TABLE public.orders (id uuid PRIMARY KEY);",
    );
    write_file(
        &root,
        "supabase/migrations/seed.sql",
        "CREATE TABLE public.seed_table (id uuid PRIMARY KEY);",
    );
    write_file(
        &root,
        "supabase/migrations/tests/001_test.sql",
        "CREATE TABLE public.test_table (id uuid PRIMARY KEY);",
    );
    write_file(
        &root,
        "supabase/migrations/.env.sql",
        "CREATE TABLE public.env_table (id uuid PRIMARY KEY);",
    );
    write_file(
        &root,
        "supabase/migrations/999_huge.sql",
        &format!(
            "CREATE TABLE public.huge_table (id uuid PRIMARY KEY); -- {}",
            "x".repeat(2048)
        ),
    );

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, root.join("supabase/migrations/002_escape.sql"))
            .expect("create symlink");
    }

    let opts = SqlScanOptions {
        max_file_bytes: 512,
        ..SqlScanOptions::default()
    };

    let res = SqlDomainScanner
        .scan_domain(&root, &opts)
        .expect("scan domain");

    let names: Vec<&str> = res.objects.iter().map(|o| o.table_name.as_str()).collect();
    assert_eq!(names, vec!["orders"]);
    assert!(res.skipped_files >= 2);
    assert_ne!(res.warnings.len(), 0);
}

#[test]
fn extracts_roles_from_with_check_reverse_eq_and_ignores_auth_role_builtin() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    write_file(
        root,
        "supabase/migrations/001_policies.sql",
        r"
        CREATE TABLE public.invoices (
            id uuid PRIMARY KEY,
            total integer NOT NULL
        );

        CREATE POLICY invoices_auth_read ON public.invoices
            FOR SELECT
            USING (auth.role() = 'authenticated');

        CREATE POLICY invoices_owner_write ON public.invoices
            FOR INSERT TO authenticated
            WITH CHECK ('owner' = role);

        CREATE POLICY invoices_public_read ON public.invoices
            FOR SELECT TO public
            USING (true);
        ",
    );

    let res = SqlDomainScanner
        .scan_domain(root, &SqlScanOptions::default())
        .expect("scan domain");

    let invoices = res
        .objects
        .iter()
        .find(|o| o.table_name == "invoices")
        .expect("invoices");

    let auth_read = invoices
        .policies
        .iter()
        .find(|p| p.name == "invoices_auth_read")
        .expect("auth read");
    assert_eq!(auth_read.app_roles, Vec::<String>::new());
    assert_eq!(auth_read.sql_roles, vec!["authenticated"]);

    let owner_write = invoices
        .policies
        .iter()
        .find(|p| p.name == "invoices_owner_write")
        .expect("owner write");
    assert_eq!(owner_write.app_roles, vec!["owner"]);
    assert!(owner_write.commands.create);

    let summaries: Vec<SqlPolicySummary> = invoices
        .policies
        .iter()
        .map(|p| SqlPolicySummary {
            name: p.name.clone(),
            sql_roles: p.sql_roles.clone(),
            app_roles: p.app_roles.clone(),
            commands: p.commands,
        })
        .collect();

    // `public` grants read to `anon` and app roles, but not `service_role`.
    let anon = compute_rls_for_role("anon", &summaries).expect("anon perms");
    assert!(anon.read && !anon.create);
    let viewer = compute_rls_for_role("viewer", &summaries).expect("viewer perms");
    assert!(viewer.read && !viewer.create);
    let owner = compute_rls_for_role("owner", &summaries).expect("owner perms");
    assert!(owner.read && owner.create);
    assert_eq!(compute_rls_for_role("service_role", &summaries), None);
}

#[test]
fn splitter_handles_unclosed_comments_quotes_dollar_tags_and_utf8_without_panic() {
    let malformed_cases = [
        "SELECT 1; -- trailing comment without newline",
        "SELECT 1; /* unclosed block comment /* nested",
        "SELECT 'unclosed string with '' escaped and éàü",
        "SELECT \"unclosed ident with \"\" escaped",
        "CREATE FUNCTION f() AS $$ BEGIN PERFORM 'héllo';",
        "CREATE FUNCTION g() AS $tag$ BEGIN SELECT 1;",
        "SELECT $unclosed_tag + $1 FROM café;",
    ];
    for case in malformed_cases {
        let stmts = split_sql_statements(case);
        assert!(
            !stmts.is_empty(),
            "malformed SQL case should terminate cleanly: {case}"
        );
    }
}

#[test]
fn replays_do_foreach_dynamic_rls_and_policies() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    write_file(
        root,
        "supabase/migrations/001_dynamic_rls.sql",
        r"
        CREATE TABLE public.orders_part_a (
            id uuid PRIMARY KEY,
            role text NOT NULL
        );

        CREATE TABLE public.orders_part_b (
            id uuid PRIMARY KEY,
            role text NOT NULL
        );

        DO $$
        DECLARE
            t text;
        BEGIN
            FOREACH t IN ARRAY ARRAY['orders_part_a', 'orders_part_b'] LOOP
                EXECUTE format('ALTER TABLE public.%I ENABLE ROW LEVEL SECURITY', t);
                EXECUTE format($pol$
                    CREATE POLICY %I ON public.%I
                        FOR SELECT TO authenticated
                        USING (role IN ('admin', 'member'))
                $pol$, t || '_read_pol', t);
            END LOOP;
        END $$;
        ",
    );

    let res = SqlDomainScanner
        .scan_domain(root, &SqlScanOptions::default())
        .expect("scan domain");

    for (table_name, expected_pol_name) in [
        ("orders_part_a", "orders_part_a_read_pol"),
        ("orders_part_b", "orders_part_b_read_pol"),
    ] {
        let table = res
            .objects
            .iter()
            .find(|o| o.table_name == table_name)
            .unwrap_or_else(|| panic!("missing table {table_name}"));
        assert!(table.rls_enabled, "{table_name} should have RLS enabled");
        assert_eq!(table.policies.len(), 1);
        let pol = &table.policies[0];
        assert_eq!(pol.name, expected_pol_name);
        assert!(pol.commands.read);
        assert!(!pol.commands.create && !pol.commands.update && !pol.commands.delete);
        assert_eq!(pol.sql_roles, vec!["authenticated"]);
        assert_eq!(pol.app_roles, vec!["admin", "member"]);
    }

    let role_names: Vec<&str> = res.roles.iter().map(|r| r.role.as_str()).collect();
    assert_eq!(role_names, vec!["admin", "member"]);
    let admin = res.roles.iter().find(|r| r.role == "admin").expect("admin");
    assert!(admin
        .sources
        .iter()
        .any(|s| s == "sql:policy:orders_part_a"));
    assert!(admin
        .sources
        .iter()
        .any(|s| s == "sql:policy:orders_part_b"));
}

#[test]
fn replays_do_foreach_disable_rls_cast_quoted_and_tagged_body() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    write_file(
        root,
        "supabase/migrations/001_tagged_do.sql",
        r#"
        CREATE TABLE public.orders_part_a (id uuid PRIMARY KEY, role text NOT NULL);
        CREATE TABLE public.orders_part_b (id uuid PRIMARY KEY, role text NOT NULL);

        DO $mig$
        DECLARE
            tbl text;
        BEGIN
            FOREACH tbl IN ARRAY ARRAY['public.orders_part_a', '"orders_part_b"']::text[] LOOP
                EXECUTE format('ALTER TABLE public.%I ENABLE ROW LEVEL SECURITY', tbl);
                EXECUTE format('CREATE POLICY %I ON public.%I FOR INSERT TO authenticated WITH CHECK (role = ''admin'')', some_helper(tbl), tbl);
                EXECUTE format('ALTER TABLE public.%I DISABLE ROW LEVEL SECURITY', tbl);
            END LOOP;
        END $mig$;

        -- Table not in state must NOT be created by dynamic ENABLE RLS.
        DO $$
        BEGIN
            FOREACH t IN ARRAY ARRAY['missing_table'] LOOP
                EXECUTE format('ALTER TABLE public.%I ENABLE ROW LEVEL SECURITY', t);
            END LOOP;
        END $$;
        "#,
    );

    let res = SqlDomainScanner
        .scan_domain(root, &SqlScanOptions::default())
        .expect("scan domain");

    let names: Vec<&str> = res.objects.iter().map(|o| o.table_name.as_str()).collect();
    assert_eq!(names, vec!["orders_part_a", "orders_part_b"]);

    for (table_name, fallback_pol) in [
        ("orders_part_a", "orders_part_a_dyn_pol_0"),
        ("orders_part_b", "orders_part_b_dyn_pol_0"),
    ] {
        let table = res
            .objects
            .iter()
            .find(|o| o.table_name == table_name)
            .expect("table");
        assert!(!table.rls_enabled, "{table_name} RLS should be disabled");
        assert_eq!(table.policies.len(), 1);
        assert_eq!(table.policies[0].name, fallback_pol);
        assert!(table.policies[0].commands.create);
        assert_eq!(table.policies[0].app_roles, vec!["admin"]);
    }
}

#[test]
fn ignores_do_blocks_without_foreach_and_malformed_loops() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    write_file(
        root,
        "supabase/migrations/001_noop_do.sql",
        r"
        CREATE TABLE public.orders_part_a (id uuid PRIMARY KEY);

        DO $$
        BEGIN
            RAISE NOTICE 'no foreach here';
        END $$;

        DO $$
        BEGIN
            FOREACH t IN ARRAY ARRAY['orders_part_a'
        ",
    );

    let res = SqlDomainScanner
        .scan_domain(root, &SqlScanOptions::default())
        .expect("scan domain");

    assert_eq!(res.objects.len(), 1);
    assert_eq!(res.objects[0].table_name, "orders_part_a");
    assert!(!res.objects[0].rls_enabled);
    assert_eq!(res.objects[0].policies.len(), 0);
}

#[test]
fn do_foreach_handles_nested_loops_unclosed_dollars_and_malformed_formats_safely() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    write_file(
        root,
        "supabase/migrations/001_edge_cases.sql",
        r"
        CREATE TABLE public.orders_nested (id uuid PRIMARY KEY, role text NOT NULL);

        -- Nested FOR LOOP inside FOREACH + LANGUAGE plpgsql prefix + malformed format specifiers + UTF-8.
        DO LANGUAGE plpgsql $$
        DECLARE
            t text;
            n int;
        BEGIN
            FOREACH t IN ARRAY ARRAY['orders_nested'] LOOP
                FOR n IN 1..2 LOOP
                    PERFORM n;
                END LOOP;
                FOREACH n IN ARRAY ARRAY['ignored_inner'] LOOP
                    PERFORM n;
                END LOOP;
                EXECUTE format('ALTER TABLE public.%I ENABLE ROW LEVEL SECURITY -- %0$I %99999999999999999999999$I %z éà€ %', t);
                EXECUTE format('CREATE POLICY %I ON public.%I FOR SELECT TO authenticated USING (role = ''admin'')', t || '_nested_pol', t);
            END LOOP;
        END $$;

        -- Malformed unclosed LOOP and unclosed inner dollar-quoted literal.
        DO $outer$
        BEGIN
            FOREACH t IN ARRAY ARRAY['orders_nested'] LOOP
                FOR n IN 1..2 LOOP
                    EXECUTE format($unclosed$
                        ALTER TABLE public.%I DISABLE ROW LEVEL SECURITY
        $outer$;

        -- Truncated DO LANGUAGE without body.
        DO LANGUAGE;
        ",
    );

    let res = SqlDomainScanner
        .scan_domain(root, &SqlScanOptions::default())
        .expect("scan domain");

    assert_eq!(res.objects.len(), 1);
    let table = &res.objects[0];
    assert_eq!(table.table_name, "orders_nested");
    assert!(table.rls_enabled);
    assert_eq!(table.policies.len(), 1);
    assert_eq!(table.policies[0].name, "orders_nested_nested_pol");
    assert_eq!(table.policies[0].app_roles, vec!["admin"]);
}

#[test]
fn revoke_all_from_anon_authenticated_protects_internal_table() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    write_file(
        root,
        "supabase/migrations/20260101_internal.sql",
        "
        CREATE TABLE public.rate_limit_token (
          key text PRIMARY KEY,
          tokens int NOT NULL
        );
        REVOKE ALL ON TABLE public.rate_limit_token FROM anon, authenticated;

        CREATE TABLE public.public_only_revoke (
          key text PRIMARY KEY
        );
        REVOKE ALL ON public.public_only_revoke FROM PUBLIC;

        CREATE TABLE public.unprotected_table (
          key text PRIMARY KEY
        );
        ",
    );

    let res = SqlDomainScanner
        .scan_domain(root, &SqlScanOptions::default())
        .expect("scan domain");

    let rl = res
        .objects
        .iter()
        .find(|o| o.table_name == "rate_limit_token")
        .expect("rate_limit_token");
    assert!(rl.rls_enabled);
    assert!(rl
        .policies
        .iter()
        .any(|p| p.name.contains("service_role-only")));

    let pub_rev = res
        .objects
        .iter()
        .find(|o| o.table_name == "public_only_revoke")
        .expect("public_only_revoke");
    assert!(pub_rev.rls_enabled);

    let unp = res
        .objects
        .iter()
        .find(|o| o.table_name == "unprotected_table")
        .expect("unprotected_table");
    assert!(!unp.rls_enabled);
}
