use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

fn app() -> axum::Router {
    swb_server::App::new(swb_catalog::Catalog::default(), swb_store::Store::open_in_memory().unwrap()).router()
}

async fn call(app: &axum::Router, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let r = app.clone().oneshot(req).await.unwrap();
    let (parts, body) = r.into_parts();
    (parts.status, parts.headers, body.collect().await.unwrap().to_bytes().to_vec())
}

fn jreq(method: &str, uri: &str, v: Value) -> Request<Body> {
    Request::builder().method(method).uri(uri).header(header::CONTENT_TYPE, "application/json").body(Body::from(v.to_string())).unwrap()
}

fn json(b: &[u8]) -> Value {
    serde_json::from_slice(b).unwrap()
}

#[tokio::test]
async fn project_files_conflicts_history_archives() {
    let a = app();
    let (s, _, _) = call(&a, jreq("POST", "/api/projects", json!({"name": "copters"}))).await;
    assert_eq!(s, StatusCode::CREATED);
    let (s, _, _) = call(&a, jreq("POST", "/api/projects", json!({"name": "copters"}))).await;
    assert_eq!(s, StatusCode::CONFLICT);

    // Write a file (web), read it back with its ETag.
    let put = |path: &str, body: &str, if_match: Option<&str>| {
        let mut b = Request::builder().method("PUT").uri(format!("/api/projects/copters/files/{path}")).header("x-swb-source", "web");
        if let Some(m) = if_match {
            b = b.header(header::IF_MATCH, m);
        }
        b.body(Body::from(body.to_string())).unwrap()
    };
    let (s, _, b) = call(&a, put("lua/brain.lua", "x = 1", None)).await;
    assert_eq!(s, StatusCode::OK, "{}", String::from_utf8_lossy(&b));
    let (s, h, b) = call(&a, Request::get("/api/projects/copters/files/lua/brain.lua").body(Body::empty()).unwrap()).await;
    assert_eq!((s, b.as_slice()), (StatusCode::OK, b"x = 1".as_slice()));
    let etag = h.get(header::ETAG).unwrap().to_str().unwrap().trim_matches('"').to_string();

    // Save based on that version: ok. A second save on the same old version: 409 with details.
    let (s, _, _) = call(&a, put("lua/brain.lua", "x = 2", Some(&etag))).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, b) = call(&a, put("lua/brain.lua", "x = 3", Some(&etag))).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(json(&b)["details"]["path"], "lua/brain.lua");

    // Bad paths are refused.
    let (s, _, _) = call(&a, put("../evil", "x", None)).await;
    assert!(s == StatusCode::BAD_REQUEST || s == StatusCode::NOT_FOUND, "{s}");

    // Batch commit (CLI push) and the sync plan.
    let (s, _, b) = call(
        &a,
        jreq(
            "POST",
            "/api/projects/copters/commit",
            json!({"message": "push", "changes": [
                {"op": "put", "path": "src/quad.swbl", "text": "vehicle \"q\" {}"},
                {"op": "put", "path": "import/raw.bin", "base64": "AAEC"},
                {"op": "move", "path": "lua/brain.lua", "to": "lua/copter.lua"}
            ]}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{}", String::from_utf8_lossy(&b));
    let rev = json(&b)["revision"]["id"].as_i64().unwrap();
    let (_, _, b) = call(&a, jreq("POST", "/api/projects/copters/sync", json!({"files": {"src/quad.swbl": "0000", "lua/copter.lua": swb_store::sha256(b"x = 2")}}))).await;
    let plan = json(&b);
    assert_eq!(plan["upload"], json!(["src/quad.swbl"]));
    assert_eq!(plan["only_server"], json!(["import/raw.bin", "swb.toml"]));

    // History and per-revision changes.
    let (_, _, b) = call(&a, Request::get("/api/projects/copters/history").body(Body::empty()).unwrap()).await;
    let hist = json(&b);
    assert_eq!(hist[0]["id"].as_i64().unwrap(), rev);
    assert_eq!(hist[0]["source"], "api");
    assert_eq!(hist[1]["source"], "web");
    let (_, _, b) = call(&a, Request::get(format!("/api/projects/copters/revisions/{rev}")).body(Body::empty()).unwrap()).await;
    assert_eq!(json(&b)["changes"].as_array().unwrap().len(), 4); // 2 added, move = 1 deleted + 1 added

    // Export as zip, import into a new project: same files.
    let (s, h, zip) = call(&a, Request::get("/api/projects/copters/archive?format=zip").body(Body::empty()).unwrap()).await;
    assert_eq!(s, StatusCode::OK);
    assert!(h.get(header::CONTENT_DISPOSITION).unwrap().to_str().unwrap().contains(".zip"));
    call(&a, jreq("POST", "/api/projects", json!({"name": "copy"}))).await;
    let (s, _, b) = call(&a, Request::post("/api/projects/copy/archive?replace=true").body(Body::from(zip)).unwrap()).await;
    assert_eq!(s, StatusCode::OK, "{}", String::from_utf8_lossy(&b));
    let (_, _, f1) = call(&a, Request::get("/api/projects/copters/files").body(Body::empty()).unwrap()).await;
    let (_, _, f2) = call(&a, Request::get("/api/projects/copy/files").body(Body::empty()).unwrap()).await;
    assert_eq!(json(&f1)["files"], json(&f2)["files"]);

    // Restore the first edit.
    let (_, _, b) = call(&a, Request::get("/api/projects/copters/history").body(Body::empty()).unwrap()).await;
    let first_edit = json(&b).as_array().unwrap().iter().rev().nth(1).unwrap()["id"].as_i64().unwrap();
    let (s, _, _) = call(&a, jreq("POST", "/api/projects/copters/restore", json!({"revision": first_edit}))).await;
    assert_eq!(s, StatusCode::OK);
    let (_, _, b) = call(&a, Request::get("/api/projects/copters/files/lua/brain.lua").body(Body::empty()).unwrap()).await;
    assert_eq!(b, b"x = 1");
}
