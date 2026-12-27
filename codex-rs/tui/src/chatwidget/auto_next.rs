//! Auto-next prompt generation and queueing.

use super::*;

fn sanitize_auto_next_goal_objective(objective: String) -> String {
    let objective = objective.trim();
    let objective = objective
        .strip_prefix("/goal ")
        .or_else(|| objective.strip_prefix("/goal"))
        .unwrap_or(objective)
        .trim();
    objective.trim_matches('"').trim().to_string()
}

fn local_steps_prompt(index: usize, review: bool) -> String {
    let action = if review {
        "Review: Check the main risk against existing evidence. Fix one verified gap."
    } else {
        AUTO_NEXT_STEPS_TEMPLATES[index % AUTO_NEXT_STEPS_TEMPLATES.len()]
    };
    format!(
        "{action} Reuse context, narrow tool output, report changes and checks only. Original authority only. Stop, approval needed, blocked or exhausted: end [auto-next-stop]. Batch verified with useful work remaining: end [priorities-verified]."
    )
}

impl ChatWidget {
    pub(super) fn maybe_auto_next(&mut self, reply: &str) {
        if !self.auto_next_steps && !self.auto_next_idea {
            return;
        }
        if self.has_queued_follow_up_messages() {
            self.auto_progress = Default::default();
            return;
        }
        if self.auto_next_generation_in_flight {
            return;
        }

        if idea_prompts::stop_requested(reply) {
            self.auto_next_steps = false;
            self.auto_next_idea = false;
            self.auto_progress = Default::default();
            return;
        }
        let verified = self.auto_next_idea && reply.trim().ends_with("[priorities-verified]");
        if self.auto_next_steps && (verified || self.auto_next_done_file.exists()) {
            let _ = std::fs::remove_file(&self.auto_next_done_file);
            self.auto_next_steps = false;
            self.auto_next_idea = true;
            self.auto_next_counter = 0;
            self.auto_progress = Default::default();
            self.queue_user_message(
                "Review the completed work, run a focused final verification pass, and summarize any remaining risks.".into(),
            );
            self.maybe_send_next_queued_input();
            return;
        }

        let local = std::env::var_os("CODEX_INFINITY_LOCAL_NEXT").as_deref()
            == Some(std::ffi::OsStr::new("1"));
        let idea = self.auto_next_idea && !self.auto_next_steps;
        match self.auto_progress.observe(reply, idea) {
            auto_progress::Decision::Continue => {}
            auto_progress::Decision::Recover(prompt) => {
                self.queue_user_message(prompt.into());
                self.maybe_send_next_queued_input();
                return;
            }
            auto_progress::Decision::Pause => {
                self.auto_next_steps = false;
                self.auto_next_idea = false;
                self.add_info_message("Auto-next stopped after bounded recovery attempts without progress. Send a new instruction to continue manually.".to_string(), /*hint*/ None);
                return;
            }
        }
        if idea {
            let (phase, prompt) = self.auto_progress.next_idea(reply);
            if phase == 1 && !local {
                self.spawn_auto_next_prompt_generation(
                    crate::legacy_core::auto_next_prompt::AutoNextMode::Idea,
                    prompt,
                    /*review_prompt*/ false,
                );
            } else {
                self.queue_user_message(prompt.into());
                self.maybe_send_next_queued_input();
            }
            return;
        }
        let review_prompt = (self.auto_next_counter + 1).is_multiple_of(AUTO_NEXT_REVIEW_INTERVAL);
        if local && self.auto_next_idea {
            let prompt = local_steps_prompt(self.auto_next_counter, review_prompt);
            self.auto_next_counter += 1;
            self.queue_user_message(prompt.into());
            self.maybe_send_next_queued_input();
            return;
        }
        let fallback = self.auto_next_fallback_prompt(review_prompt);
        self.auto_next_counter += 1;
        self.spawn_auto_next_prompt_generation(
            crate::legacy_core::auto_next_prompt::AutoNextMode::Steps,
            fallback,
            review_prompt,
        );
    }

    fn auto_next_fallback_prompt(&self, review_prompt: bool) -> String {
        if review_prompt {
            return AUTO_NEXT_STEPS_REVIEW_TEMPLATE.to_string();
        }
        let templates = AUTO_NEXT_STEPS_TEMPLATES;
        let mut prompt = templates[self.auto_next_counter % templates.len()].to_string();
        if self.auto_next_steps {
            prompt.push_str(AUTO_NEXT_DONE_SUFFIX_STEPS);
            prompt.push_str(&self.auto_next_done_file.display().to_string());
        }
        prompt
    }

    fn spawn_auto_next_prompt_generation(
        &mut self,
        mode: crate::legacy_core::auto_next_prompt::AutoNextMode,
        fallback_prompt: String,
        review_prompt: bool,
    ) {
        let Some(thread_id) = self.thread_id else {
            return;
        };
        self.auto_next_generation_in_flight = true;
        let app_event_tx = self.app_event_tx.clone();
        let config = self.config.clone();
        let rollout_path = self.current_rollout_path.clone();
        let idea = mode == crate::legacy_core::auto_next_prompt::AutoNextMode::Idea;
        let examples = if idea {
            vec![fallback_prompt.clone()]
        } else {
            AUTO_NEXT_STEPS_TEMPLATES
                .iter()
                .cycle()
                .skip((self.auto_next_counter - 1) % AUTO_NEXT_STEPS_TEMPLATES.len())
                .take(2)
                .map(ToString::to_string)
                .collect()
        };
        let append_done_suffix = self.auto_next_steps;
        let done_path = self.auto_next_done_file.display().to_string();
        tokio::spawn(async move {
            let generation = crate::legacy_core::auto_next_prompt::generate_auto_next_prompt(
                config,
                rollout_path,
                mode,
                examples,
                review_prompt,
            );
            let generated = tokio::time::timeout(std::time::Duration::from_secs(30), generation)
                .await
                .ok()
                .flatten();
            let mut prompt = match generated {
                Some(focus) if idea => format!(
                    "{fallback_prompt}\nSuggested evidence to investigate (verify before relying on it): {focus}"
                ),
                Some(generated) => generated,
                None => fallback_prompt,
            };
            if review_prompt && !prompt.trim_start().starts_with("Review:") {
                prompt = format!("Review: {prompt}");
            }
            if append_done_suffix && !prompt.contains(&done_path) {
                prompt.push_str(AUTO_NEXT_DONE_SUFFIX_STEPS);
                prompt.push_str(&done_path);
            }
            app_event_tx.send(AppEvent::AutoNextPromptGenerated { thread_id, prompt });
        });
    }

    pub(crate) fn handle_auto_next_prompt_generated(
        &mut self,
        thread_id: ThreadId,
        prompt: String,
    ) {
        self.auto_next_generation_in_flight = false;
        if self.thread_id != Some(thread_id) {
            return;
        }
        if self.auto_next_idea
            && !self.auto_next_steps
            && (self.bottom_pane.is_task_running()
                || self.has_queued_follow_up_messages()
                || self.input_queue.user_turn_pending_start)
        {
            self.auto_progress = Default::default();
            return;
        }
        self.queue_user_message(prompt.into());
        self.maybe_send_next_queued_input();
    }

    pub(super) fn maybe_auto_next_goal(&mut self, goal: &AppThreadGoal, from_replay: bool) {
        if from_replay
            || !self.auto_next_goal
            || !self.config.features.enabled(Feature::Goals)
            || goal.status != AppThreadGoalStatus::Complete
            || self.auto_next_goal_generation_in_flight
        {
            return;
        }

        let completed_goal = (goal.thread_id.clone(), goal.objective.clone());
        if self.last_auto_next_completed_goal.as_ref() == Some(&completed_goal) {
            return;
        }
        let Ok(thread_id) = ThreadId::from_string(&goal.thread_id) else {
            return;
        };

        self.last_auto_next_completed_goal = Some(completed_goal);
        let fallback_objective = format!(
            "Identify and implement the highest-value follow-up after completing: {}",
            goal.objective
        );
        self.spawn_auto_next_goal_generation(thread_id, fallback_objective);
    }

    fn spawn_auto_next_goal_generation(&mut self, thread_id: ThreadId, fallback_objective: String) {
        self.auto_next_goal_generation_in_flight = true;
        let app_event_tx = self.app_event_tx.clone();
        let config = self.config.clone();
        let rollout_path = self.current_rollout_path.clone();
        let examples = vec![fallback_objective.clone()];
        tokio::spawn(async move {
            let generated = crate::legacy_core::auto_next_prompt::generate_auto_next_prompt(
                config,
                rollout_path,
                crate::legacy_core::auto_next_prompt::AutoNextMode::Goal,
                examples,
                /*review_prompt*/ false,
            )
            .await;
            let objective = generated
                .map(sanitize_auto_next_goal_objective)
                .filter(|objective| !objective.is_empty())
                .unwrap_or(fallback_objective);
            app_event_tx.send(AppEvent::AutoNextGoalGenerated {
                thread_id,
                objective,
            });
        });
    }

    pub(crate) fn handle_auto_next_goal_generated(&mut self) {
        self.auto_next_goal_generation_in_flight = false;
    }
}

#[cfg(test)]
mod compact_tests {
    use super::*;

    #[test]
    fn local_prompts_rotate_and_preserve_control_markers() {
        let mut seen = std::collections::BTreeSet::new();
        for i in 0..AUTO_NEXT_STEPS_TEMPLATES.len() {
            let prompt = local_steps_prompt(i, false);
            assert!(prompt.len() <= 400);
            assert!(prompt.contains("[auto-next-stop]"));
            assert!(prompt.contains("[priorities-verified]"));
            assert!(seen.insert(prompt));
        }
        assert!(local_steps_prompt(0, true).starts_with("Review:"));
        assert_eq!(
            local_steps_prompt(0, false),
            local_steps_prompt(AUTO_NEXT_STEPS_TEMPLATES.len(), false)
        );
    }
}
