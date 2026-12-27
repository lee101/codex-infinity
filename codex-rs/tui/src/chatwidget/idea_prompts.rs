//! Shared with CIB through rust2blood. The phase is the last prompt sent.
//! Zero also denotes the initial user turn. Only a verified review reopens discovery.
pub fn stop_requested(reply: &str) -> bool {
    reply.trim().ends_with("[auto-next-stop]")
}

pub fn next_phase(previous: usize, reply: &str) -> usize {
    if previous == 0 {
        return 1;
    }
    if previous == 2 {
        return 3;
    }
    if previous == 3 && reply.trim().ends_with("[priorities-verified]") {
        return 1;
    }
    2
}

pub fn recovery_limit() -> usize {
    4
}

fn search_lens(round: usize) -> &'static str {
    let index = round % 8;
    if index == 0 {
        return "Trace a common user input to its first wrong result.";
    }
    if index == 1 {
        return "Check recent changes against documented promises. Find missing tests.";
    }
    if index == 2 {
        return "Find why failures recur together.";
    }
    if index == 3 {
        return "Test data shape, order or ownership at a component boundary.";
    }
    if index == 4 {
        return "Measure waste. Establish baseline and correctness checks first.";
    }
    if index == 5 {
        return "Test retry and resume for lost work, duplicates or false success.";
    }
    if index == 6 {
        return "Trace a recurring workaround to its cause and affected users.";
    }
    "Compare rival designs. What cheap test could reverse the choice?"
}

fn execution_lens(round: usize) -> &'static str {
    let index = round % 6;
    if index == 0 {
        return "Reproduce the top unfinished item’s failure.";
    }
    if index == 1 {
        return "Resolve the main prerequisite. Finish dependent work.";
    }
    if index == 2 {
        return "Fix failing acceptance checks in order and rerun them.";
    }
    if index == 3 {
        return "Complete the user flow including integration and failures.";
    }
    if index == 4 {
        return "Reproduce review failure, fix cause, test nearby cases.";
    }
    "Reconcile open deliverables with current evidence. Advance independent work."
}

fn verification_lens(round: usize) -> &'static str {
    let index = round % 4;
    if index == 0 {
        return "Test user flow for integration gaps and hidden failures.";
    }
    if index == 1 {
        return "Test the weakest claim. Confirm failure before fixing.";
    }
    if index == 2 {
        return "Match requirements to observed outputs, including failure paths.";
    }
    "Reproduce the main result independently and recheck constraints."
}

fn bounds() -> &'static str {
    " Keep scope and permissions. Stop requested, approval pending, blocked or done: end [auto-next-stop]."
}

pub fn idea_prompt(phase: usize, round: usize) -> String {
    let mut text = String::new();
    if phase == 1 {
        text.push_str(
            "Rank up to four new ideas by user impact, confidence, effort and reversibility. ",
        );
        text.push_str(search_lens(round));
        text.push_str(" Each needs ID/evidence/action/test.");
    } else if phase == 2 {
        text.push_str("Finish ranked priorities. ");
        text.push_str(execution_lens(round));
        text.push_str(" Verify each ID. Report only changes/checks/blockers.");
    } else {
        text.push_str("Review: ");
        text.push_str(verification_lens(round));
        text.push_str(
            " Fix gaps. List open IDs/actions. All verified, more work: end [priorities-verified].",
        );
    }
    text.push_str(bounds());
    text
}

fn recovery_lens(attempt: usize, round: usize) -> &'static str {
    let index = round % 3;
    if attempt == 1 {
        if index == 0 {
            return "Reproduce the smallest failure. Fix the mismatch.";
        }
        if index == 1 {
            return "Compare with last verified state. Restore first missing change.";
        }
        return "Retest the diagnosis with fresh evidence at the failure.";
    }
    if attempt == 2 {
        if index == 0 {
            return "Test two rival causes cheaply. Act on the evidence.";
        }
        if index == 1 {
            return "Trace failure to the first broken contract.";
        }
        return "Change one passing input. Fix first divergence.";
    }
    if attempt == 3 {
        if index == 0 {
            return "Switch interfaces. Test a reversible alternative.";
        }
        if index == 1 {
            return "Isolate the blocker. Verify independent components before reconnecting.";
        }
        return "Test a shared assumption. Revise if disproved.";
    }
    if index == 0 {
        return "Name blocker. Finish top independent item.";
    }
    if index == 1 {
        return "Deliver a working slice. Identify unmet acceptance criteria.";
    }
    "Audit open IDs once. Close actionable gaps or name the missing input."
}

pub fn recovery_prompt(attempt: usize, round: usize) -> String {
    let mut text = "Recovery: Same IDs, new tactic. ".to_string();
    text.push_str(recovery_lens(attempt, round));
    text.push_str(" Check effects before retry. Report verified changes.");
    text.push_str(bounds());
    text
}
pub fn idea_seed(text: &str) -> usize {
    let mut seed: usize = 0;
    let mut count: usize = 0;
    for ch in text.chars() {
        if count == 512 {
            break;
        }
        seed += ch as usize;
        count += 1;
    }
    seed % 24
}
