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
        return "Find a shared cause behind recurring failures.";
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
        return "Start with the top unfinished item. Reproduce its failure.";
    }
    if index == 1 {
        return "Resolve the biggest prerequisite, then finish dependent work.";
    }
    if index == 2 {
        return "Fix failing acceptance checks in order and rerun them.";
    }
    if index == 3 {
        return "Complete the user journey, including integration and failure handling.";
    }
    if index == 4 {
        return "Reproduce the last review failure. Fix its cause and test adjacent cases.";
    }
    "Reconcile open deliverables with current evidence. Advance independent work."
}

fn verification_lens(round: usize) -> &'static str {
    let index = round % 4;
    if index == 0 {
        return "Test from the user entry point. Check for missing integration or masked failures.";
    }
    if index == 1 {
        return "Challenge the weakest claim with a test that fails before the fix.";
    }
    if index == 2 {
        return "Match requirements to observed outputs, including failure paths.";
    }
    "Reproduce the main result independently and recheck constraints."
}

fn bounds() -> &'static str {
    " Original scope and permissions only. Stop request, pending approval, blocked or done: end [auto-next-stop]."
}

pub fn idea_prompt(phase: usize, round: usize) -> String {
    let mut text = String::new();
    if phase == 1 {
        text.push_str("Rank ideas. ");
        text.push_str(search_lens(round));
        text.push_str(" Order up to four new options by user impact, confidence, effort and reversibility. Each line: ID, evidence, action, test.");
    } else if phase == 2 {
        text.push_str("Work through our ranked priorities. ");
        text.push_str(execution_lens(round));
        text.push_str(" Finish and verify each ID. Report only changes, checks and blockers.");
    } else {
        text.push_str("Review: ");
        text.push_str(verification_lens(round));
        text.push_str(" Fix gaps. List open IDs and actions. All verified with work remaining: end [priorities-verified].");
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
            return "Compare against the last verified state. Restore the first missing change.";
        }
        return "Retest the diagnosis with fresh evidence at the failure.";
    }
    if attempt == 2 {
        if index == 0 {
            return "Test two rival causes cheaply. Act on the evidence.";
        }
        if index == 1 {
            return "Trace the failed check back to the first broken contract.";
        }
        return "Vary one input from a passing case. Fix the first divergence.";
    }
    if attempt == 3 {
        if index == 0 {
            return "Switch interfaces. Test a reversible alternative.";
        }
        if index == 1 {
            return "Isolate the blocker. Verify independent components before reconnecting.";
        }
        return "Challenge a shared assumption. Revise if disproved.";
    }
    if index == 0 {
        return "Name the blocking dependency. Finish the top independent item.";
    }
    if index == 1 {
        return "Deliver a working slice. Identify unmet acceptance criteria.";
    }
    "Audit open IDs once. Close actionable gaps or name the missing input."
}

pub fn recovery_prompt(attempt: usize, round: usize) -> String {
    let mut text = "Recovery: Same IDs, new tactic. ".to_string();
    text.push_str(recovery_lens(attempt, round));
    text.push_str(" Check prior effects before retrying. Verify and report changes.");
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
