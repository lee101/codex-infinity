use super::*;
use crate::ModelsManagerConfig;
use codex_prompts::render_model_instructions;
use codex_protocol::config_types::Personality;
use codex_protocol::openai_models::ApprovalMessages;
use codex_protocol::openai_models::AppsMessages;
use codex_protocol::openai_models::AutoReviewMessages;
use codex_protocol::openai_models::CollaborationModeMessages;
use codex_protocol::openai_models::ConfirmationPolicies;
use codex_protocol::openai_models::GranularApprovalMessages;
use codex_protocol::openai_models::GuardianV2ModelConfig;
use codex_protocol::openai_models::ModelTokenBudgetConfig;
use codex_protocol::openai_models::ModelVisibility;
use codex_protocol::openai_models::MultiAgentMessages;
use codex_protocol::openai_models::MultiAgentModeMessages;
use codex_protocol::openai_models::MultiAgentRoleMessages;
use codex_protocol::openai_models::MultiAgentToolMessages;
use codex_protocol::openai_models::PermissionMessages;
use codex_protocol::openai_models::ToolMessage;
use codex_protocol::openai_models::ToolMessages;
use pretty_assertions::assert_eq;

fn config_with_personality(personality: Option<Personality>) -> ModelsManagerConfig {
    ModelsManagerConfig {
        personality,
        ..Default::default()
    }
}

#[test]
fn catalog_refresh_preserves_concise_prompt_for_every_listed_model() {
    let models = crate::bundled_models_response().unwrap().models;
    let concise = models
        .iter()
        .find(|model| model.slug == "gpt-6.2-sol")
        .and_then(|model| model.model_messages.as_ref())
        .and_then(|messages| messages.instructions_template.clone());

    for mut model in models
        .into_iter()
        .filter(|model| model.visibility == ModelVisibility::List)
    {
        let expected = model.model_messages.clone();
        assert_eq!(
            expected
                .as_ref()
                .and_then(|messages| messages.instructions_template.clone()),
            concise,
            "{}",
            model.slug
        );
        model
            .model_messages
            .get_or_insert_default()
            .instructions_template = Some("Backend verbose prompt".into());

        let refreshed = with_config_overrides(model.clone(), &ModelsManagerConfig::default());
        assert_eq!(refreshed.model_messages, expected, "{}", model.slug);

        let config = ModelsManagerConfig {
            base_instructions: Some("User instructions".to_string()),
            ..Default::default()
        };
        let overridden = with_config_overrides(model, &config);
        let mut expected = expected.unwrap();
        expected.instructions_template = config.base_instructions.map(Into::into);
        assert_eq!(overridden.model_messages, Some(expected));
    }
}

#[test]
fn client_version_is_new_enough_for_every_bundled_model() {
    // Model discovery rejects or hides models that need a newer client than we report.
    let parse = |version: &str| -> Vec<u32> {
        version
            .split('.')
            .map(|part| part.parse().unwrap())
            .collect()
    };
    let client = parse(&crate::client_version_to_whole());
    let catalog: serde_json::Value = serde_json::from_str(include_str!("../models.json")).unwrap();

    for model in catalog["models"].as_array().unwrap() {
        let minimum = model["minimal_client_version"].as_str().unwrap();
        assert!(
            client >= parse(minimum),
            "{} needs client {minimum}; raise the workspace version",
            model["slug"]
        );
    }
}

#[test]
fn deepseek_v4_has_native_context_and_reasoning_metadata() {
    for slug in [
        "deepseek-v4-flash",
        "deepseek-v4-pro",
        "deepseek-v4.1-flash",
    ] {
        let model = model_info_from_slug(slug);
        assert_eq!(model.context_window, Some(1_000_000));
        assert_eq!(model.max_context_window, Some(1_000_000));
        assert_eq!(model.default_reasoning_level, Some(ReasoningEffort::High));
    }
}

#[test]
fn deepseek_v4_1_flash_alias_resolves_to_the_served_model_id() {
    assert!(is_deepseek_slug("deepseek-v4.1-flash"));
    assert_eq!(wire_model("deepseek-v4.1-flash"), "deepseek-flash");
    // Ids DeepSeek serves directly must pass through untouched.
    for slug in [
        "deepseek-flash",
        "deepseek-v4-flash",
        "deepseek-v4-pro",
        "gpt-6-sol",
    ] {
        assert_eq!(wire_model(slug), slug);
    }
}

#[test]
fn gateway_model_slugs_resolve_to_the_ids_their_providers_serve() {
    assert_eq!(
        wire_model("openrouter/mimo-v2.6-pro"),
        "xiaomi/mimo-v2.6-pro"
    );
    assert_eq!(
        wire_model("openrouter/space-bunny-alpha"),
        "stealth/space-bunny-alpha"
    );
    assert_eq!(wire_model("openpaths/openpaths-free"), "openpaths-free");
    // Fully qualified OpenRouter slugs only lose the Codex-side provider prefix.
    assert_eq!(
        wire_model("openrouter/xiaomi/mimo-v2.6-pro"),
        "xiaomi/mimo-v2.6-pro"
    );
    // Ids the providers serve directly must pass through untouched.
    for slug in [
        "xiaomi/mimo-v2.6-pro",
        "stealth/space-bunny-alpha",
        "openpaths/auto",
        "openpaths/composer-2.5",
    ] {
        assert_eq!(wire_model(slug), slug);
    }
}

#[test]
fn base_instruction_override_is_literal_and_preserves_catalog_messages() {
    let override_instructions = "override {{ personality }}\n# Personality\nKeep me";
    let persistent_instructions = "Follow up on the active task.";
    let async_message_description = "Catalog async message description.";
    let mut model = model_info_from_slug("unknown-model");
    let approvals = ApprovalMessages {
        on_request: Some("user approvals".into()),
        on_request_auto_review: Some("auto approvals".into()),
        never: Some("never approvals".into()),
        unless_trusted: Some("unless-trusted approvals".into()),
        granular: Some(GranularApprovalMessages {
            intro: Some("Catalog: {{ policy }}".into()),
            prompted_categories: Some("Allowed: {{ categories }}".into()),
            rejected_categories: Some("Denied: {{ categories }}".into()),
        }),
        ..Default::default()
    };
    let collaboration_modes = CollaborationModeMessages {
        initial: Some("initial instructions".into()),
        default: Some("default instructions".into()),
        plan: Some("plan instructions".into()),
    };
    let auto_review = AutoReviewMessages {
        deny_threshold_basis_points: None,
        policy: Some("review policy".into()),
        policy_template: Some("review policy template".into()),
        node_repl_policy: None,
        rejection_instructions: Some("rejection instructions".into()),
        timeout_instructions: Some("".into()),
    };
    let permissions = PermissionMessages {
        danger_full_access: Some("danger".into()),
        workspace_write: Some("".into()),
        read_only: None,
        approved_prefixes: None,
        ..PermissionMessages::default()
    };
    let multi_agent = MultiAgentMessages {
        role: Some(MultiAgentRoleMessages {
            root: Some("root base".into()),
            subagent: Some("subagent base".into()),
        }),
        mode: Some(MultiAgentModeMessages {
            explicit: Some("explicit mode".into()),
            proactive: Some("proactive mode".into()),
            hint_text: Some("mode hint".into()),
        }),
    };
    let token_budget = ModelTokenBudgetConfig {
        enabled: false,
        use_history_notes_extension: false,
        history_notes_tools_in_code_mode: false,
        history_notes_api_version: None,
        reminder_threshold_tokens: 128,
        reminder_message_template: "budget reminder".into(),
        guidance_message: "budget guidance".into(),
        auto_compact_fallback_prompt: "compact prompt".into(),
        auto_compact_fallback_buffer_tokens: 64,
    };
    let guardian_v2 = GuardianV2ModelConfig {
        classifier_instructions: Some("Guardian experiment".into()),
        ..Default::default()
    };
    let confirmation_policies = ConfirmationPolicies {
        browser_use: Some("# Browser policy\n\n{{literal_markdown}}\n".into()),
        computer_use: Some("  # Native policy\r\n\n${native_markdown}\n".into()),
    };
    let mut messages = ModelMessages {
        apps: Some(AppsMessages {
            usage_instructions: Some("Catalog Apps instructions.".into()),
        }),
        plugins: None,
        async_compaction: None,
        content_filter_guidance: None,
        persistent_instructions: Some(persistent_instructions.into()),
        persistent_turn_budget: None,
        persistent_cost_budget: None,
        tools: Some(ToolMessages {
            send_user_message_async: Some(ToolMessage {
                description: Some(async_message_description.into()),
                ..Default::default()
            }),
            multi_agent: Some(MultiAgentToolMessages {
                spawn_agent: Some(ToolMessage {
                    description: Some("Catalog spawn description.".into()),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }),
        instructions_template: Some("template".into()),
        approvals: Some(approvals),
        collaboration_modes: Some(collaboration_modes),
        auto_review: Some(auto_review),
        permissions: Some(permissions),
        multi_agent: Some(multi_agent),
        token_budget: Some(token_budget),
        confirmation_policies: Some(confirmation_policies),
        guardian_v2: Some(guardian_v2),
        intelligent_ui_instructions: None,
    };
    model.model_messages = Some(messages.clone());
    let config = ModelsManagerConfig {
        base_instructions: Some(override_instructions.to_string()),
        personality: Some(Personality::None),
        ..Default::default()
    };

    let updated = with_config_overrides(model, &config);

    messages.instructions_template = Some(override_instructions.into());
    assert_eq!(updated.model_messages, Some(messages));
    assert_eq!(render_model_instructions(&updated), override_instructions);
}

#[test]
fn personality_none_strips_catalog_instruction_sources_through_the_next_h1() {
    let config = config_with_personality(Some(Personality::None));
    for (instructions, expected) in [
        (
            "Intro\n\n# Personality\n\nRemove me\n\n## Writing Style\n\nRemove me too\n\n# Safety\n\nKeep me",
            "Intro\n\n# Safety\n\nKeep me",
        ),
        ("Intro\n\n# Personality\n\nRemove me", "Intro\n\n"),
        (
            "Intro\n\n## Personality\n\nKeep me",
            "Intro\n\n## Personality\n\nKeep me",
        ),
        (
            "Intro\n\n# Personality \n\nKeep me",
            "Intro\n\n# Personality \n\nKeep me",
        ),
        (
            "Intro\r\n\r\n# Personality\r\n\r\nRemove me\r\n\r\n## Writing Style\r\n\r\nRemove me too\r\n\r\n# General\r\n\r\nKeep me",
            "Intro\r\n\r\n# General\r\n\r\nKeep me",
        ),
    ] {
        let mut messages = ModelMessages {
            instructions_template: Some(instructions.into()),
            persistent_instructions: Some("".into()),
            tools: Some(ToolMessages {
                send_user_message_async: Some(ToolMessage {
                    description: Some("".into()),
                    ..Default::default()
                }),
                multi_agent: Some(MultiAgentToolMessages {
                    spawn_agent: Some(ToolMessage {
                        description: Some("".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            approvals: Some(ApprovalMessages {
                on_request: Some("user approvals".into()),
                on_request_auto_review: None,
                never: None,
                unless_trusted: None,
                granular: None,
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut model = model_info_from_slug("unknown-model");
        model.model_messages = Some(messages.clone());

        let updated = with_config_overrides(model, &config);

        messages.instructions_template = Some(expected.into());
        assert_eq!(updated.model_messages, Some(messages));
    }
}

#[test]
fn baked_personality_section_is_preserved_without_explicit_none() {
    let instructions = "Intro\n# Personality\nKeep me\n# General\nKeep me too";
    let configs = [
        config_with_personality(/*personality*/ None),
        config_with_personality(Some(Personality::Friendly)),
        config_with_personality(Some(Personality::Pragmatic)),
    ];

    for config in configs {
        let mut model = model_info_from_slug("unknown-model");
        model
            .model_messages
            .as_mut()
            .expect("fallback model messages")
            .instructions_template = Some(instructions.into());

        assert_eq!(
            render_model_instructions(&with_config_overrides(model, &config)),
            instructions
        );
    }
}

#[test]
fn explicit_empty_base_instructions_stay_empty_with_personality_none() {
    let mut model = model_info_from_slug("unknown-model");
    model
        .model_messages
        .as_mut()
        .expect("fallback model messages")
        .instructions_template = Some("Intro\n# Personality\nRemove me".into());
    let config = ModelsManagerConfig {
        base_instructions: Some(String::new()),
        personality: Some(Personality::None),
        ..Default::default()
    };

    let updated = with_config_overrides(model, &config);

    assert_eq!(
        updated
            .model_messages
            .as_ref()
            .and_then(|messages| messages.instructions_template.as_deref()),
        Some("")
    );
    assert_eq!(render_model_instructions(&updated), "");
}

#[test]
fn unknown_model_uses_builtin_instruction_template() {
    let model = model_info_from_slug("unknown-model");

    assert_eq!(render_model_instructions(&model), BASE_INSTRUCTIONS);
}

#[test]
fn model_context_window_override_clamps_to_max_context_window() {
    let mut model = model_info_from_slug("unknown-model");
    model.context_window = Some(273_000);
    model.max_context_window = Some(400_000);
    let config = ModelsManagerConfig {
        model_context_window: Some(500_000),
        ..Default::default()
    };

    let updated = with_config_overrides(model.clone(), &config);
    let mut expected = model;
    expected.context_window = Some(400_000);

    assert_eq!(updated, expected);
}

#[test]
fn model_context_window_uses_model_value_without_override() {
    let mut model = model_info_from_slug("unknown-model");
    model.context_window = Some(273_000);
    model.max_context_window = Some(400_000);
    let config = ModelsManagerConfig::default();

    let updated = with_config_overrides(model.clone(), &config);

    assert_eq!(updated, model);
}
