//! Bounded, live-turn history for autonomous continuation.
use super::idea_prompts;
use std::collections::VecDeque;
use std::hash::DefaultHasher;
use std::hash::Hash;
use std::hash::Hasher;

#[derive(Default)]
pub(super) struct Progress {
    pub(super) used_tool: bool,
    command_trace: Option<u64>,
    prior_traces: VecDeque<u64>,
    idle: usize,
    outcomes: VecDeque<String>,
    attempts: usize,
    phase: usize,
    rounds: [usize; 3],
    recovery_round: usize,
    seed: Option<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Continue,
    Recover(String),
    Pause,
}

impl Progress {
    // Hash in order without keeping command lines or potentially sensitive output.
    pub(super) fn command(&mut self, command: &str, output: Option<&str>) {
        let mut hash = DefaultHasher::new();
        (self.command_trace, command, output).hash(&mut hash);
        self.command_trace = Some(hash.finish());
    }

    pub(super) fn other_action(&mut self) {
        self.prior_traces.clear();
        self.command_trace = None;
    }

    pub(super) fn next_idea(&mut self, reply: &str) -> (usize, String) {
        self.phase = idea_prompts::next_phase(self.phase, reply);
        let round = &mut self.rounds[self.phase - 1];
        let prompt = idea_prompts::idea_prompt(self.phase, self.seed.unwrap_or_default() + *round);
        *round += 1;
        (self.phase, prompt)
    }

    pub(super) fn observe(&mut self, reply: &str, idea: bool) -> Decision {
        if idea {
            self.seed
                .get_or_insert_with(|| idea_prompts::idea_seed(reply));
        }
        if std::mem::take(&mut self.used_tool) {
            self.idle = 0;
        } else if !idea || self.phase != 1 || self.attempts > 0 {
            // Ranking can be productive without a tool. Execution still needs evidence.
            self.idle += 1;
        }
        let key: String = reply
            .chars()
            .filter(|c| c.is_alphabetic())
            .take(512)
            .flat_map(char::to_lowercase)
            .collect();
        let mut repeated_trace = false;
        if let Some(trace) = self.command_trace.take() {
            repeated_trace = self
                .prior_traces
                .iter()
                .filter(|old| **old == trace)
                .count()
                >= 2;
            if self.prior_traces.len() == 8 {
                self.prior_traces.pop_front();
            }
            self.prior_traces.push_back(trace);
        }
        let repeated = repeated_trace
            || (idea && self.outcomes.back() == Some(&key))
            || self.outcomes.iter().filter(|old| **old == key).count() >= 2;
        if self.outcomes.len() == 8 {
            self.outcomes.pop_front();
        }
        self.outcomes.push_back(key);
        if self.idle < 3 && !repeated && (!idea || self.attempts == 0 || self.idle == 0) {
            if self.idle == 0 {
                self.attempts = 0;
            }
            return Decision::Continue;
        }
        self.attempts += 1;
        if idea {
            if self.attempts > idea_prompts::recovery_limit() {
                return Decision::Pause;
            }
            if self.attempts == 1 {
                self.recovery_round += 1;
            }
            return Decision::Recover(idea_prompts::recovery_prompt(
                self.attempts,
                self.seed.unwrap_or_default() + self.recovery_round - 1,
            ));
        }
        match self.attempts {
            1 => Decision::Recover(
                "Progress check. Repeated outcomes or turns without action detected. Recover the actual user objective and constraints. Respect any stop or approval boundary. If authorized, inspect a fresh source of evidence and run one discriminating check. Report what changed. Avoid another recap.".into(),
            ),
            2 => Decision::Recover(
                "Change approach. Drop the repeated tactic. Within the original scope, compare two independent unresolved needs by impact and testability. Act on the strongest safe option and verify it. If blocked or complete, state the blocker or result once. Never infer permission from automated follow-ups.".into(),
            ),
            _ => Decision::Pause,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_command_cycles_recover_even_with_new_prose() {
        let mut p = Progress::default();
        for (command, reply) in [
            ("list", "first"),
            ("check", "second"),
            ("list", "third"),
            ("check", "fourth"),
        ] {
            p.used_tool = true;
            p.command(command, Some("unchanged"));
            assert_eq!(p.observe(reply, true), Decision::Continue);
        }
        p.used_tool = true;
        p.command("list", Some("unchanged"));
        assert!(matches!(p.observe("fifth", true), Decision::Recover(_)));
        p.used_tool = true;
        p.command("check", Some("new evidence"));
        assert_eq!(p.observe("sixth", true), Decision::Continue);
        p.other_action();
        p.used_tool = true;
        p.command("list", Some("unchanged"));
        assert_eq!(p.observe("seventh", true), Decision::Continue);
    }

    #[test]
    fn varied_idle_replies_exhaust_recovery() {
        let mut progress = Progress::default();
        for reply in ["waiting", "please confirm"] {
            assert_eq!(progress.observe(reply, /*idea*/ false), Decision::Continue);
        }
        assert!(matches!(
            progress.observe("still waiting", /*idea*/ false),
            Decision::Recover(_)
        ));
        assert!(matches!(
            progress.observe("blocked", /*idea*/ false),
            Decision::Recover(_)
        ));
        assert_eq!(
            progress.observe("cannot proceed", /*idea*/ false),
            Decision::Pause
        );
    }

    #[test]
    fn repeated_tool_outcomes_trigger_recovery_and_new_work_resets_it() {
        let mut progress = Progress::default();
        for reply in ["status 1", "other", "STATUS 2", "other"] {
            progress.used_tool = true;
            assert_eq!(progress.observe(reply, /*idea*/ false), Decision::Continue);
        }
        progress.used_tool = true;
        assert!(matches!(
            progress.observe("status 3", /*idea*/ false),
            Decision::Recover(_)
        ));
        progress.used_tool = true;
        assert_eq!(
            progress.observe("fixed regression", /*idea*/ false),
            Decision::Continue
        );
        assert_eq!(progress.attempts, 0);
    }

    #[test]
    fn review_keeps_open_priorities_and_only_reopens_after_verification() {
        let mut p = Progress::default();
        let phases = [
            "initial",
            "ranked",
            "done",
            "still open",
            "fixed",
            "[priorities-verified]",
        ]
        .map(|reply| p.next_idea(reply).0);
        assert_eq!(phases, [1, 2, 3, 2, 3, 1]);
        assert!(idea_prompts::stop_requested(
            "needs approval [auto-next-stop]\n"
        ));
        assert!(!idea_prompts::stop_requested("[auto-next-stop] quoted"));
    }

    #[test]
    fn idea_recovery_rotates_between_stalls_and_has_a_hard_stop() {
        let mut seen = std::collections::HashSet::new();
        let mut p = Progress::default();
        for episode in 0..3 {
            let reply = ["same", "again", "repeat"][episode];
            p.used_tool = true;
            assert_eq!(p.observe(reply, /*idea*/ true), Decision::Continue);
            for _ in 0..4 {
                p.used_tool = true;
                let Decision::Recover(prompt) = p.observe(reply, /*idea*/ true) else {
                    panic!("expected recovery")
                };
                assert!(seen.insert(prompt));
            }
        }
        assert_eq!(p.observe("repeat", /*idea*/ true), Decision::Pause);
    }

    #[test]
    fn rephrasing_a_stall_without_new_evidence_continues_recovery() {
        let mut p = Progress::default();
        p.used_tool = true;
        assert_eq!(p.observe("stuck", /*idea*/ true), Decision::Continue);
        p.used_tool = true;
        assert!(matches!(
            p.observe("stuck", /*idea*/ true),
            Decision::Recover(_)
        ));
        assert!(matches!(
            p.observe("still investigating", /*idea*/ true),
            Decision::Recover(_)
        ));
        p.used_tool = true;
        assert_eq!(
            p.observe("verified a fix", /*idea*/ true),
            Decision::Continue
        );
        assert_eq!(p.attempts, 0);
    }

    #[test]
    fn new_ranking_does_not_consume_an_idle_execution_turn() {
        let mut p = Progress::default();
        for reply in ["initial", "ranking", "work"] {
            assert_eq!(p.observe(reply, /*idea*/ true), Decision::Continue);
            p.next_idea(reply);
        }
        assert!(matches!(
            p.observe("review", /*idea*/ true),
            Decision::Recover(_)
        ));
    }
}
