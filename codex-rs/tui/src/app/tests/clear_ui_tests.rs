use super::*;
use pretty_assertions::assert_eq;

#[tokio::test]
async fn clear_only_ui_reset_preserves_chat_session_state() {
    let mut app = make_test_app().await;
    let thread_id = ThreadId::new();
    app.configure_test_session(crate::session_state::ThreadSessionState {
        read_only_history: false,
        thread_settings_confirmed: true,
        confirmed_permissions: None,
        default_environment_cwd: None,
        daybreak_enabled: false,
        windows_sandbox_host: crate::app::WindowsSandboxHost::Local,
        thread_id,
        forked_from_id: None,
        fork_parent_title: None,
        thread_name: Some("keep me".to_string()),
        model: "gpt-test".to_string(),
        model_provider_id: "test-provider".to_string(),
        service_tier: None,
        approval_policy: AskForApproval::Never,
        approvals_reviewer: ApprovalsReviewer::User,
        permission_profile: PermissionProfile::read_only(),
        active_permission_profile: None,
        cwd: test_path_buf("/tmp/project").abs().into(),
        runtime_workspace_roots: Vec::new(),
        instruction_source_paths: Vec::new(),
        reasoning_effort: None,
        collaboration_mode: None,
        message_history: None,
        network_proxy: None,
        rollout_path: Some(PathBuf::new()),
    });
    app.chat_widget
        .apply_external_edit("draft prompt".to_string());
    app.transcript_cells = vec![Arc::new(UserHistoryCell {
        presentation: Default::default(),
        message: "old message".to_string(),
        text_elements: Vec::new(),
        local_image_paths: Vec::new(),
        remote_image_urls: Vec::new(),
    }) as Arc<dyn HistoryCell>];
    app.overlay = Some(Overlay::new_transcript(
        app.transcript_cells.clone(),
        crate::keymap::RuntimeKeymap::defaults().pager.clone(),
        /*copy_on_select*/ false,
        /*mouse_scroll_speed*/ 1.0,
        /*bidi_layout*/ false,
    ));
    app.deferred_history_lines = vec![Line::from("stale buffered line").into()];
    app.has_emitted_history_lines = true;
    app.backtrack.primed = true;
    app.backtrack.overlay_preview_active = true;
    app.backtrack.nth_user_message = 0;
    app.backtrack_render_pending = true;

    app.reset_app_ui_state_after_clear();

    assert!(app.overlay.is_none());
    assert!(app.transcript_cells.is_empty());
    assert!(app.deferred_history_lines.is_empty());
    assert!(!app.has_emitted_history_lines);
    assert!(!app.backtrack.primed);
    assert!(!app.backtrack.overlay_preview_active);
    assert!(!app.backtrack_render_pending);
    assert_eq!(app.chat_widget.thread_id(), Some(thread_id));
    assert_eq!(app.chat_widget.composer_text_with_pending(), "draft prompt");
}

#[tokio::test]
async fn clear_only_ui_reset_allows_active_skill_warning_to_render_again() {
    let mut app = make_test_app().await;
    let error = SkillErrorInfo {
        path: test_path_buf("/tmp/project/.codex/skills/abc/SKILL.md"),
        message: "invalid description".to_string(),
    };

    assert_eq!(
        app.skill_load_warnings
            .newly_active_errors(std::slice::from_ref(&error)),
        vec![error.clone()]
    );
    assert_eq!(
        app.skill_load_warnings
            .newly_active_errors(std::slice::from_ref(&error)),
        Vec::<SkillErrorInfo>::new()
    );

    app.reset_app_ui_state_after_clear();

    assert_eq!(
        app.skill_load_warnings
            .newly_active_errors(std::slice::from_ref(&error)),
        vec![error]
    );
}
