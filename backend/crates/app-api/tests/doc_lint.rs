//! TC-074 (P8, P10): Doc_Lint, determinisme, dan berkas `backend/openapi.json` mutakhir.
#![allow(
    unused_crate_dependencies,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::assert_is_empty,
    clippy::similar_names,
    clippy::doc_markdown
)]

use std::collections::BTreeSet;
use std::process::Command;

use serde_json::{Value, json};

const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];
const STANDARD_ERRORS: [&str; 5] = ["400", "422", "429", "500", "503"];

fn is_lower_camel_case(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase()) && chars.all(|c| c.is_ascii_alphanumeric())
}

/// Doc_Lint: mengembalikan daftar pelanggaran (kosong = lulus).
fn lint(document: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let mut seen = BTreeSet::new();
    let paths = document["paths"].as_object().cloned().unwrap_or_default();
    for (path, item) in &paths {
        for method in METHODS {
            let Some(operation) = item.get(method) else {
                continue;
            };
            let at = format!("{} {path}", method.to_uppercase());
            match operation["operationId"].as_str() {
                Some(id) if is_lower_camel_case(id) => {
                    if !seen.insert(id.to_owned()) {
                        problems.push(format!("{at}: operationId ganda {id}"));
                    }
                }
                _ => problems.push(format!(
                    "{at}: operationId kosong atau bukan lowerCamelCase"
                )),
            }
            if operation["tags"].as_array().is_none_or(Vec::is_empty) {
                problems.push(format!("{at}: tags kosong"));
            }
            if operation["summary"].as_str().is_none_or(str::is_empty) {
                problems.push(format!("{at}: summary kosong"));
            }
            let responses = operation["responses"]
                .as_object()
                .cloned()
                .unwrap_or_default();
            let success: Vec<_> = responses
                .iter()
                .filter(|(s, _)| s.starts_with('2'))
                .collect();
            if success.is_empty() {
                problems.push(format!("{at}: tanpa respons 2xx"));
            }
            for (status, response) in success {
                // Respons berkas (mis. gambar) tanpa badan JSON tidak memerlukan contoh JSON.
                let media = &response["content"]["application/json"];
                let json_body = response["content"].get("application/json").is_some()
                    || response.get("content").is_none();
                if json_body
                    && media.get("example").is_none()
                    && media.get("examples").is_none()
                    && status != "204"
                {
                    problems.push(format!("{at}: respons {status} tanpa contoh"));
                }
            }
            for status in STANDARD_ERRORS {
                let schema = &responses
                    .get(status)
                    .map(|r| r["content"]["application/json"]["schema"]["$ref"].clone());
                if schema.as_ref().and_then(Value::as_str) != Some("#/components/schemas/ApiError")
                {
                    problems.push(format!("{at}: respons {status} bukan ApiError"));
                }
            }
            match operation["x-permission"].as_str() {
                None => problems.push(format!("{at}: x-permission tidak ada")),
                Some("public") => {}
                Some("order-token") => {
                    if !responses.contains_key("404") {
                        problems.push(format!("{at}: order-token tanpa respons 404"));
                    }
                }
                Some(name) => {
                    let known = name == "authenticated"
                        || domain_admin_access::Permission::ALL
                            .iter()
                            .any(|permission| permission.name() == name);
                    if !known {
                        problems.push(format!("{at}: x-permission tidak dikenal {name}"));
                    }
                    if path.starts_with("/admin/") {
                        let forbidden = responses
                            .get("403")
                            .and_then(|r| r["description"].as_str())
                            .unwrap_or_default();
                        for code in ["FORBIDDEN", "CSRF_INVALID"] {
                            if !forbidden.contains(code) {
                                problems.push(format!("{at}: 403 tidak menyebut {code}"));
                            }
                        }
                    }
                    for status in ["401", "403"] {
                        if !responses.contains_key(status) {
                            problems.push(format!("{at}: tanpa respons {status}"));
                        }
                    }
                }
            }
        }
    }
    problems
}

fn current_document() -> Value {
    serde_json::to_value(app_api::openapi::document()).unwrap()
}

#[test]
fn doc_lint_passes_for_the_real_document() {
    let document = current_document();
    assert_eq!(lint(&document), Vec::<String>::new());
}

#[test]
fn doc_lint_p8_the_document_has_health_and_admin_and_internal_routes_are_absent() {
    let document = current_document();
    let paths: Vec<_> = document["paths"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert!(paths.contains(&"/health".to_owned()));
    assert!(paths.iter().all(|p| {
        p == "/health"
            || p.starts_with("/admin/")
            || p.starts_with("/categories")
            || p.starts_with("/products")
            || p.starts_with("/search")
            || p == "/sitemap"
            || p.starts_with("/media/")
    }));
    for required in [
        "/admin/auth/login",
        "/admin/auth/totp",
        "/admin/auth/totp/enroll",
        "/admin/auth/logout",
        "/admin/me",
        "/admin/me/password",
        "/admin/users",
        "/admin/users/{id}",
        "/admin/users/{id}/totp/reset",
        "/admin/roles",
        "/admin/categories",
        "/admin/products",
        "/admin/products/{id}",
        "/admin/uploads/images",
        "/admin/uploads/images/{id}",
        "/products",
        "/products/{slug}",
        "/media/images/{id}",
        "/admin/categories/{id}",
        "/admin/categories/order",
        "/categories",
        "/categories/{slug}",
    ] {
        assert!(
            paths.contains(&required.to_owned()),
            "{required}: {paths:?}"
        );
    }
    assert_eq!(document["openapi"], "3.1.0");
    assert_eq!(document["servers"][0]["url"], "/api/v1");
    assert_eq!(
        document["paths"]["/health"]["get"]["operationId"],
        "getHealth"
    );
    let text = document.to_string();
    assert!(!text.contains("/ready") && !text.contains("/internal"));
    for schema in ["ApiError", "FieldError", "PageRequest", "Page"] {
        assert!(
            document["components"]["schemas"].get(schema).is_some(),
            "{schema}"
        );
    }
}

#[test]
fn doc_lint_detects_each_kind_of_defect() {
    let ok_response = json!({"content": {"application/json": {"schema": {"$ref": "#/components/schemas/ApiError"}}}});
    let mut responses = json!({"200": {"content": {"application/json": {"example": {"a": 1}}}}});
    for status in STANDARD_ERRORS {
        responses[status] = ok_response.clone();
    }
    let good = json!({
        "operationId": "listThings", "tags": ["things"], "summary": "Daftar",
        "responses": responses, "x-permission": "public"
    });
    let doc = |operation: Value| json!({"paths": {"/a": {"get": operation}}});
    assert!(lint(&doc(good.clone())).is_empty());

    let mutate = |f: &dyn Fn(&mut Value)| {
        let mut operation = good.clone();
        f(&mut operation);
        lint(&doc(operation))
    };
    assert!(!mutate(&|o| o["operationId"] = json!("List_Things")).is_empty());
    assert!(
        !mutate(&|o| {
            o.as_object_mut().unwrap().remove("operationId");
        })
        .is_empty()
    );
    assert!(!mutate(&|o| o["tags"] = json!([])).is_empty());
    assert!(!mutate(&|o| o["summary"] = json!("")).is_empty());
    assert!(
        !mutate(&|o| {
            o["responses"].as_object_mut().unwrap().remove("200");
        })
        .is_empty()
    );
    assert!(
        !mutate(&|o| {
            o["responses"]["200"] = json!({"content": {"application/json": {}}});
        })
        .is_empty()
    );
    assert!(
        !mutate(&|o| {
            o["responses"].as_object_mut().unwrap().remove("422");
        })
        .is_empty()
    );
    assert!(
        !mutate(&|o| {
            o.as_object_mut().unwrap().remove("x-permission");
        })
        .is_empty()
    );
    assert!(!mutate(&|o| o["x-permission"] = json!("customer")).is_empty());
    assert!(!mutate(&|o| o["x-permission"] = json!("order-token")).is_empty());
    let duplicate = json!({"paths": {"/a": {"get": good.clone()}, "/b": {"get": good}}});
    assert!(lint(&duplicate).iter().any(|p| p.contains("ganda")));
}

fn generate() -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_app-api"))
        .arg("openapi")
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn doc_lint_p10_generation_is_deterministic_and_the_committed_file_is_current() {
    let first = generate();
    assert_eq!(first, generate());
    assert!(first.ends_with("}\n"));
    let committed =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../openapi.json"))
            .unwrap();
    assert_eq!(
        committed, first,
        "backend/openapi.json usang; regenerasi: cargo run -p app-api -- openapi > openapi.json (di folder backend)"
    );
    assert_eq!(first, app_api::openapi::openapi_json());
}
