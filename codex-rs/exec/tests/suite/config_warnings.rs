#![allow(clippy::unwrap_used)]

use core_test_support::responses;
use core_test_support::test_codex_exec::test_codex_exec;
use pretty_assertions::assert_eq;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exec_json_reports_each_config_warning_once() -> anyhow::Result<()> {
    let test = test_codex_exec();
    std::fs::write(
        test.home_path().join("config.toml"),
        "definitely_not_a_setting = 1\n",
    )?;
    let server = responses::start_mock_server().await;
    responses::mount_sse_once(
        &server,
        responses::sse(vec![
            responses::ev_response_created("resp1"),
            responses::ev_assistant_message("m1", "fixture hello"),
            responses::ev_completed("resp1"),
        ]),
    )
    .await;

    let output = test
        .cmd_with_server(&server)
        .arg("--skip-git-repo-check")
        .arg("--json")
        .arg("say hi")
        .output()?;
    assert!(output.status.success());

    let warnings: Vec<String> = String::from_utf8(output.stdout)?
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|event| event["item"]["type"] == "error")
        .map(|event| event["item"]["message"].as_str().unwrap().to_string())
        .filter(|message| message.contains("definitely_not_a_setting"))
        .collect();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exec_human_output_reports_each_config_warning_once() -> anyhow::Result<()> {
    let test = test_codex_exec();
    std::fs::write(
        test.home_path().join("config.toml"),
        "definitely_not_a_setting = 1\n",
    )?;
    let server = responses::start_mock_server().await;
    responses::mount_sse_once(
        &server,
        responses::sse(vec![
            responses::ev_response_created("resp1"),
            responses::ev_assistant_message("m1", "fixture hello"),
            responses::ev_completed("resp1"),
        ]),
    )
    .await;

    let output = test
        .cmd_with_server(&server)
        .arg("--skip-git-repo-check")
        .arg("say hi")
        .output()?;
    assert!(output.status.success());

    let stderr = String::from_utf8(output.stderr)?;
    assert_eq!(
        stderr.matches("definitely_not_a_setting").count(),
        1,
        "{stderr}"
    );
    Ok(())
}
