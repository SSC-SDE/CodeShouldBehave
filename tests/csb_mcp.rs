use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
};

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(repo)
        .args([
            "-c",
            "user.name=MCP Fixture",
            "-c",
            "user.email=mcp@example.test",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().into()
}

#[test]
fn serves_a_bounded_review_of_committed_architecture_changes() {
    let root = std::env::temp_dir().join(format!("csb-mcp-test-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let repo = root.join("repo");
    let cache = root.join("cache");
    let reports = root.join("reports # A2");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&reports).unwrap();
    fs::create_dir_all(repo.join("src")).unwrap();
    git(&repo, &["init", "--template="]);
    let revision = |source: &str| {
        fs::write(repo.join("src/lib.rs"), source).unwrap();
        git(&repo, &["add", "src/lib.rs"]);
        git(&repo, &["commit", "-m", "coverage fixture"]);
        git(&repo, &["rev-parse", "HEAD"])
    };
    let initial = revision("pub fn value() -> i32 { 1 }\n");
    let clean = revision("pub fn value() -> i32 { return 1; }\n");
    let omitted = revision(&format!(
        "// private-note-{}\npub fn value() -> i32 {{ 1 }}\n",
        "x".repeat(270 * 1024)
    ));
    let broken = revision("pub fn value( {\n");
    let still_broken = revision("pub fn value( {{\n");
    fs::write(repo.join("src/storage.rs"), "pub fn save_order() {}\n").unwrap();
    fs::write(
        repo.join("src/service.rs"),
        "pub fn submit() { crate::storage::save_order(); }\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/lib.rs"),
        "mod storage;\nmod service;\nfn run() { service::submit(); }\n",
    )
    .unwrap();
    git(&repo, &["add", "src"]);
    git(&repo, &["commit", "-m", "base"]);
    let base = git(&repo, &["rev-parse", "HEAD"]);
    fs::write(
        repo.join("src/queue.rs"),
        "pub fn enqueue() -> bool { true }\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/worker.rs"),
        "pub fn process() { crate::storage::save_order(); }\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/service.rs"),
        "pub fn submit() -> bool { crate::queue::enqueue() }\n",
    )
    .unwrap();
    fs::write(repo.join("src/lib.rs"), "mod storage;\nmod service;\nmod queue;\nmod worker;\nfn run() { if service::submit() { worker::process(); } }\n").unwrap();
    fs::write(repo.join("src/extra.py"), "# unmodeled static coverage\n").unwrap();
    git(&repo, &["add", "src"]);
    git(&repo, &["commit", "-m", "proposal"]);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    fs::write(
        repo.join("src/uncommitted.rs"),
        "pub fn uncommitted_sentinel() {}\n",
    )
    .unwrap();

    let executable = std::env::var_os("CSB_MCP_TEST_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_csb-mcp").into());
    let mut command = Command::new(executable);
    command
        .arg("--repo")
        .arg(repo.canonicalize().unwrap())
        .arg("--cache-dir")
        .arg(cache)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let mut server = command.spawn().unwrap();
    let mut input = server.stdin.take().unwrap();
    let tool_call = |id, name, arguments| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":arguments}});
    let call = |id, arguments| tool_call(id, "review_commits", arguments);
    let report_call = |id, arguments| tool_call(id, "generate_interactive_report", arguments);
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}});
    let ready = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
    let list = json!({"jsonrpc":"2.0","id":2,"method":"tools/list"});
    for request in [
        json!({"jsonrpc":"2.0","id":0,"method":"tools/list"}),
        init.clone(),
        ready.clone(),
        list.clone(),
        call(3, json!({"base":"HEAD~1","head":head})),
        call(4, json!({"base":base,"head":head,"repo":"/another/repo"})),
        call(5, json!({"base":head,"head":head})),
        call(6, json!({"base":base,"head":head})),
    ] {
        writeln!(input, "{request}").unwrap();
    }
    writeln!(input, "{}", " ".repeat(17 * 1024)).unwrap();
    writeln!(input, "{{bad json").unwrap();
    writeln!(input, "{}", json!({"jsonrpc":"2.0","id":7,"method":"ping"})).unwrap();
    writeln!(
        input,
        "{}",
        report_call(8, json!({"base":base,"head":head}))
    )
    .unwrap();
    drop(input);
    let output = server.wait_with_output().unwrap();
    assert!(output.status.success());
    let replies: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies[0]["error"]["code"], -32002);
    assert_eq!(replies[1]["result"]["serverInfo"]["version"], "0.2.0-dev");
    assert_eq!(replies[2]["result"]["tools"][0]["name"], "review_commits");
    assert_eq!(replies[2]["result"]["tools"].as_array().unwrap().len(), 1);
    for reply in &replies[3..6] {
        assert_eq!(reply["result"]["isError"], true);
    }
    let result = &replies[6]["result"];
    let text = result["content"][0]["text"].as_str().unwrap();
    for signal in [
        "src/queue.rs",
        "src/worker.rs",
        "save_order",
        "enqueue",
        "Branch/loop syntax changed",
        "incomplete",
        "runtime not verified",
    ] {
        assert!(text.contains(signal), "missing {signal}: {text}");
    }
    assert_eq!(text.lines().count(), 4);
    assert!(!text.contains("uncommitted"));
    assert!(!text.contains("pub fn"));
    assert_eq!(result["structuredContent"]["head"], head);
    assert_eq!(result["structuredContent"]["outcome"], "LIMITED");
    assert_eq!(result["structuredContent"]["incomplete"], true);
    assert_eq!(replies[7]["error"]["code"], -32600);
    assert_eq!(replies[8]["error"]["code"], -32700);
    assert_eq!(replies[9]["id"], 7);
    assert_eq!(replies[10]["error"]["code"], -32602);

    let mut server = command.arg("--reports-dir").arg(&reports).spawn().unwrap();
    let mut input = server.stdin.take().unwrap();
    let mut output = BufReader::new(server.stdout.take().unwrap());
    writeln!(input, "{init}\n{ready}").unwrap();
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    let mut request = |message: Value| -> Value {
        writeln!(input, "{message}").unwrap();
        line.clear();
        output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    };
    assert_eq!(
        request(list)["result"]["tools"][1]["name"],
        "generate_interactive_report"
    );
    let commits = json!({"base":base,"head":head});
    assert_eq!(
        request(call(3, commits.clone()))["result"]["isError"],
        false
    );
    assert_eq!(reports.read_dir().unwrap().count(), 0);
    let denied = request(report_call(
        4,
        json!({"base":base,"head":head,"out_dir":repo}),
    ));
    assert_eq!(denied["result"]["isError"], true);
    assert_eq!(reports.read_dir().unwrap().count(), 0);
    let response = request(report_call(5, commits.clone()));
    assert_eq!(response["result"]["isError"], false, "{response}");
    let details = &response["result"]["structuredContent"];
    let html = Path::new(details["html_path"].as_str().unwrap());
    assert!(html.starts_with(reports.canonicalize().unwrap()));
    assert_eq!(details["head"], head);
    assert_eq!(details["incomplete"], true);
    let site = fs::read_to_string(html).unwrap();
    assert!(site.contains("Architectural Storyboard"));
    let fragment = details["entry_fragment"].as_str().unwrap();
    let finding = fragment.strip_prefix("finding-").unwrap();
    assert!(site.contains(&format!("\"{finding}\"")));
    #[cfg(unix)]
    {
        let url = details["html_url"].as_str().unwrap();
        assert!(url.starts_with("file:///"));
        let directory = html
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap();
        assert!(url.ends_with(&format!(
            "/reports%20%23%20A2/{directory}/index.html#{fragment}"
        )));
        assert!(
            response["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains(url)
        );
    }
    assert!(site.contains("save_order"));
    assert!(!site.contains("uncommitted_sentinel"));
    assert!(!response.to_string().contains("save_order"));
    flowdiff::csb_site::verify(html.parent().unwrap()).unwrap();
    let second = request(report_call(6, commits));
    assert_eq!(second["result"]["isError"], false);
    assert_ne!(
        second["result"]["structuredContent"]["html_path"],
        details["html_path"]
    );
    assert_eq!(fs::read_to_string(html).unwrap(), site);

    for (from, to, outcome, incomplete, message) in [
        (
            &initial,
            &clean,
            "SUCCESS_WITH_FINDINGS",
            false,
            "within engine scope",
        ),
        (
            &clean,
            &omitted,
            "SUCCESS_WITH_FINDINGS",
            true,
            "incomplete",
        ),
        (&clean, &broken, "PARTIAL_FAILURE", true, "partial failure"),
        (&broken, &still_broken, "FAILED", true, "analysis failed"),
    ] {
        let commits = json!({"base":from,"head":to});
        let brief = request(call(7, commits.clone()));
        let report = request(report_call(8, commits));
        for reply in [&brief, &report] {
            let data = &reply["result"]["structuredContent"];
            assert_eq!(data["outcome"], outcome, "{reply}");
            assert_eq!(data["incomplete"], incomplete);
            assert!(!reply.to_string().contains("private-note-"));
        }
        let text = brief["result"]["content"][0]["text"].as_str().unwrap();
        assert_eq!(text.lines().count(), 4);
        assert!(text.contains(message), "{text}");
        let data = &report["result"]["structuredContent"];
        let path = Path::new(data["html_path"].as_str().unwrap());
        let manifest = flowdiff::csb_site::verify(path.parent().unwrap()).unwrap();
        assert_eq!(manifest.incomplete, incomplete, "{outcome}");
    }
    drop(input);
    assert!(server.wait().unwrap().success());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&reports, fs::Permissions::from_mode(0o755)).unwrap();
        let refused = command.stdin(Stdio::null()).output().unwrap();
        assert!(!refused.status.success());
        assert!(String::from_utf8_lossy(&refused.stderr).contains("private directory"));
    }
}
