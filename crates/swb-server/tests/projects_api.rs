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

fn put_req(project: &str, path: &str, body: &str) -> Request<Body> {
    Request::builder().method("PUT").uri(format!("/api/projects/{project}/files/{path}")).body(Body::from(body.to_string())).unwrap()
}

fn real_app() -> Option<axum::Router> {
    let cat = swb_catalog::Catalog::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../catalog/catalog.json")).ok()?;
    Some(swb_server::App::new(cat, swb_store::Store::open_in_memory().unwrap()).router())
}

#[tokio::test]
async fn check_build_cache_export_run() {
    let a = real_app().unwrap_or_else(app);
    call(&a, jreq("POST", "/api/projects", json!({"name": "b"}))).await;
    let mc = "microcontroller \"Brain\" (2 x 1) {\n  in number x at (0, 0)\n  out number y at (1, 0)\n  script = lua file \"../lua/brain.lua\" { input x -> 1 }\n  y = script.out[1]\n}\n";
    call(&a, put_req("b", "mc/brain.swmc", mc)).await;
    call(&a, put_req("b", "lua/brain.lua", "function onTick() output.setNumber(1, input.getNumber(1)) end")).await;

    // Check: compiles both, nothing stored.
    let (s, _, b) = call(&a, jreq("POST", "/api/projects/b/check", json!({}))).await;
    assert_eq!(s, StatusCode::OK, "{}", String::from_utf8_lossy(&b));
    let r = &json(&b)["report"];
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["compiled"], 2);
    let unit = r["units"].as_array().unwrap().iter().find(|u| u["entry"] == "mc/brain.swmc").unwrap();
    assert_eq!(unit["inputs"], json!(["mc/brain.swmc", "lua/brain.lua"]));

    // Unsaved Lua buffer with a syntax error: reported at its line; the MC that uses it recompiles.
    let (_, _, b) = call(&a, jreq("POST", "/api/projects/b/check", json!({"files": {"lua/brain.lua": "x = 1\nfunction onTick(\n"}}))).await;
    let r = &json(&b)["report"];
    assert_eq!(r["ok"], false);
    let d = &r["diagnostics"][0];
    assert_eq!((d["path"].as_str(), d["severity"].as_str()), (Some("lua/brain.lua"), Some("error")), "{r}");
    assert_eq!(r["compiled"], 2);

    // SWBL error points into the file with line and column.
    let (_, _, b) = call(&a, jreq("POST", "/api/projects/b/check", json!({"files": {"mc/brain.swmc": "microcontroller \"Brain\" (2 x 1) {\n  in numbr x at (0, 0)\n}\n"}}))).await;
    let d = &json(&b)["report"]["diagnostics"][0];
    assert_eq!((d["path"].as_str(), d["line"].as_u64()), (Some("mc/brain.swmc"), Some(2)), "{d}");

    // Build: saved stored outputs; same revision again is reused; everything cached on force.
    let (s, _, b) = call(&a, jreq("POST", "/api/projects/b/build", json!({}))).await;
    assert_eq!(s, StatusCode::OK, "{}", String::from_utf8_lossy(&b));
    let j = json(&b);
    assert_eq!(j["reused"], false);
    assert_eq!(j["files"][0]["path"], "microprocessors/Brain.xml");
    let (_, _, b) = call(&a, jreq("POST", "/api/projects/b/build", json!({}))).await;
    assert_eq!(json(&b)["reused"], true);
    let (_, _, b) = call(&a, jreq("POST", "/api/projects/b/build", json!({"force": true}))).await;
    let j = json(&b);
    assert_eq!((j["report"]["cached"].as_u64(), j["report"]["compiled"].as_u64()), (Some(2), Some(0)), "{j}");

    let (s, _, b) = call(&a, Request::get("/api/projects/b/builds/latest/files/microprocessors/Brain.xml").body(Body::empty()).unwrap()).await;
    assert_eq!(s, StatusCode::OK);
    assert!(String::from_utf8_lossy(&b).contains("<microprocessor "));
    let (s, h, b) = call(&a, Request::get("/api/projects/b/builds/latest/archive?format=tar.gz").body(Body::empty()).unwrap()).await;
    assert_eq!(s, StatusCode::OK);
    assert!(h.get(header::CONTENT_DISPOSITION).unwrap().to_str().unwrap().contains("b-build"));
    assert_eq!(&b[..2], &[0x1f, 0x8b]);

    // Sessions over the API come only from projects.
    let (s, _, _) = call(&a, jreq("POST", "/api/sessions", json!({"vehicle": "/etc/passwd"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Rename and copy keep everything.
    let (s, _, _) = call(&a, jreq("POST", "/api/projects/b/rename", json!({"to": "brains"}))).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = call(&a, jreq("POST", "/api/projects/brains/copy", json!({"to": "brains2"}))).await;
    assert_eq!(s, StatusCode::CREATED);
    let (_, _, b) = call(&a, Request::get("/api/projects/brains/builds").body(Body::empty()).unwrap()).await;
    assert_eq!(json(&b).as_array().unwrap().len(), 2); // the reused one is not a new build

    // A vehicle (needs the part catalog) builds and runs from the project.
    if real_app().is_none() {
        return;
    }
    call(&a, put_req("brains", "swb.toml", "name = \"brains\"\n\n[sim]\nground = 5\n")).await;
    call(
        &a,
        put_req(
            "brains",
            "plate.swbl",
            "vehicle \"plate\" {\n  fill block from (-1, 0, -1) to (1, 0, 1)\n  gate_float_constant at (0, 1, 0) { custom_name = \"SWB Revision\" }\n  gate_float_constant at (1, 1, 0) { custom_name = \"SWB Build\" }\n}\n",
        ),
    )
    .await;
    let (_, _, b) = call(&a, jreq("POST", "/api/projects/brains/build", json!({}))).await;
    let j = json(&b);
    assert_eq!(j["report"]["ok"], true, "{j}");
    assert_eq!(j["report"]["cached"], 2, "{j}");
    let first_build = j["build"]["id"].as_i64().unwrap();
    let revision = j["build"]["revision"].as_i64().unwrap();
    let (_, _, xml) = call(&a, Request::get("/api/projects/brains/builds/latest/files/vehicles/plate.xml").body(Body::empty()).unwrap()).await;
    let stamped = swb_vehicle::Vehicle::parse(&String::from_utf8_lossy(&xml)).unwrap();
    let values: Vec<String> = stamped
        .components()
        .filter(|(_, c)| c.prop("custom_name").is_some_and(|n| n.starts_with("SWB ")))
        .map(|(_, c)| c.prop_element("property_output_float_val").unwrap().attr("text").unwrap().to_string())
        .collect();
    assert_eq!(values, [revision.to_string(), first_build.to_string()]);
    let (_, _, b) = call(&a, jreq("POST", "/api/projects/brains/build", json!({"force": true}))).await;
    let second_build = json(&b)["build"]["id"].as_i64().unwrap();
    assert!(second_build > first_build);
    let (_, _, xml) = call(&a, Request::get("/api/projects/brains/builds/latest/files/vehicles/plate.xml").body(Body::empty()).unwrap()).await;
    assert!(String::from_utf8_lossy(&xml).contains(&format!("property_output_float_val text=\"{second_build}\"")));
    let (s, _, b) = call(&a, jreq("POST", "/api/sessions", json!({"project": "brains", "vehicle": "plate"}))).await;
    assert_eq!(s, StatusCode::OK, "{}", String::from_utf8_lossy(&b));
    let id = json(&b)["id"].as_str().unwrap().to_string();
    let (_, _, b) = call(&a, Request::get(format!("/api/sessions/{id}/geometry")).body(Body::empty()).unwrap()).await;
    assert_eq!(json(&b)["ground"], 5.0);
    call(&a, Request::delete(format!("/api/sessions/{id}")).body(Body::empty()).unwrap()).await;
}

#[tokio::test]
async fn addon_folders_are_published_under_missions() {
    let a = app();
    call(&a, jreq("POST", "/api/projects", json!({"name": "boat"}))).await;
    let playlist = "<?xml version=\"1.0\"?>\n<playlist folder_path=\"data/missions/sea_chart\" file_store=\"4\" name=\"Sea Chart\"/>\n";
    call(&a, put_req("boat", "addon/playlist.xml", playlist)).await;
    // An addon script has no 4096-character limit.
    let script = format!("-- {}\nfunction onTick() end\n", "x".repeat(5000));
    call(&a, put_req("boat", "addon/script.lua", &script)).await;
    let (s, _, b) = call(&a, jreq("POST", "/api/projects/boat/build", json!({}))).await;
    assert_eq!(s, StatusCode::OK, "{}", String::from_utf8_lossy(&b));
    let j = json(&b);
    assert_eq!(j["report"]["ok"], true, "{j}");
    assert_eq!(j["report"]["diagnostics"], json!([]), "{j}");
    let paths: Vec<&str> = j["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["missions/sea_chart/playlist.xml", "missions/sea_chart/script.lua"]);
    let (s, h, b) = call(&a, Request::get("/api/projects/boat/builds/latest/files/missions/sea_chart/script.lua").body(Body::empty()).unwrap()).await;
    assert_eq!(s, StatusCode::OK);
    assert!(h.get(header::CONTENT_TYPE).unwrap().to_str().unwrap().starts_with("text/plain"));
    assert_eq!(b, script.as_bytes());

    // A Lua error in the addon and a playlist outside data/missions fail the build.
    call(&a, put_req("boat", "addon/script.lua", "function onTick(\n")).await;
    let (_, _, b) = call(&a, jreq("POST", "/api/projects/boat/build", json!({}))).await;
    assert_eq!(json(&b)["report"]["diagnostics"][0]["path"], "addon/script.lua");
    call(&a, put_req("boat", "addon/playlist.xml", "<playlist folder_path=\"rom/x\"/>")).await;
    let (_, _, b) = call(&a, jreq("POST", "/api/projects/boat/build", json!({}))).await;
    let j = json(&b);
    assert_eq!(j["report"]["ok"], false);
    assert!(j["report"]["diagnostics"].as_array().unwrap().iter().any(|d| d["path"] == "addon/playlist.xml"), "{j}");
}
