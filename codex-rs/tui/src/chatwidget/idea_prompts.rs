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
        return "Trace the user's most common workflow. Where does a real input first produce an incomplete or surprising result?";
    }
    if index == 1 {
        return "Compare documented promises to actual outputs and recent changes. Find a promise that lacks a convincing check.";
    }
    if index == 2 {
        return "Sample recurring failures and near misses. Separate their shared cause from incidental symptoms.";
    }
    if index == 3 {
        return "Look at boundaries between components. Test an assumption about data shape, ordering or ownership.";
    }
    if index == 4 {
        return "Find a measurable source of latency or wasted resources. Require a baseline and a correctness guard before optimizing.";
    }
    if index == 5 {
        return "Inspect interruption, retry and resume behavior. Look for lost work, duplicate effects or misleading success.";
    }
    if index == 6 {
        return "Find a repeated manual workaround. Check which underlying constraint makes it necessary and who benefits from removing it.";
    }
    "Compare the strongest prior solution with a substantially different design. Identify the cheapest observation that could change the choice."
}

fn execution_lens(round: usize) -> &'static str {
    let index = round % 6;
    if index == 0 {
        return "Start with the highest-ranked unfinished item. Carry it from the first failing example through a verified result.";
    }
    if index == 1 {
        return "Resolve the prerequisite that unlocks the most remaining work, then finish the dependent items.";
    }
    if index == 2 {
        return "Take the acceptance checks in order. Turn each missing result into a concrete fix and rerun the check.";
    }
    if index == 3 {
        return "Close the gap between the current implementation and the actual user journey, including integration and failure handling.";
    }
    if index == 4 {
        return "Use the last review's counterexample as the first regression case. Fix the cause and check adjacent cases.";
    }
    "Reconcile the ranked list with the latest evidence. Complete each open deliverable, working around independent blockers."
}

fn verification_lens(round: usize) -> &'static str {
    let index = round % 4;
    if index == 0 {
        return "Check the finished result from the user's entry point. Look for a missing integration step or a fallback masking failure.";
    }
    if index == 1 {
        return "Challenge the weakest claim with a negative example. Confirm that the check would fail on the earlier behavior.";
    }
    if index == 2 {
        return "Trace each requirement to a concrete artifact and observed outcome. Check the paths that the happy case skips.";
    }
    "Independently reproduce the highest-impact result and check that the change preserved the original constraints."
}

fn bounds() -> &'static str {
    " Original scope and permissions only. Stop request, approval needed, exhausted or blocked: end [auto-next-stop]."
}

pub fn idea_prompt(phase: usize, round: usize) -> String {
    let mut text = String::new();
    if phase == 1 {
        text.push_str("Rank ideas. Reuse evidence, check gaps. ");
        text.push_str(search_lens(round));
        text.push_str(" Rank up to four new options by impact, confidence, effort and reversibility. User needs first. One line each: ID, evidence, action, success check.");
    } else if phase == 2 {
        text.push_str("Work through our ranked priorities. Keep IDs. ");
        text.push_str(execution_lens(round));
        text.push_str(" Finish and verify each. Skip blocked items after naming the blocker. Report only changes and checks.");
    } else {
        text.push_str("Review: Check the same IDs. ");
        text.push_str(verification_lens(round));
        text.push_str(" Fix gaps. Name open IDs and actions. If all verified and useful scope remains, end [priorities-verified].");
    }
    text.push_str(bounds());
    text
}

fn recovery_lens(attempt: usize, round: usize) -> &'static str {
    let index = round % 3;
    if attempt == 1 {
        if index == 0 {
            return "Reproduce the smallest failing case and compare expected to observed output. Use the difference to make one targeted correction.";
        }
        if index == 1 {
            return "Locate the last verified state. Compare it with the current artifact and isolate the first missing change.";
        }
        return "Check a new source of evidence at the point of failure. Test whether the previous diagnosis still holds.";
    }
    if attempt == 2 {
        if index == 0 {
            return "List two competing causes. Run the cheapest check that would disprove one, then act on the surviving evidence.";
        }
        if index == 1 {
            return "Work backward from the acceptance check. Inspect the first input or dependency that does not match its contract.";
        }
        return "Find a known-good example and vary one input at a time. Use the first divergence to choose the fix.";
    }
    if attempt == 3 {
        if index == 0 {
            return "Drop the failing tactic. Try a reversible alternative through a different interface and compare its outcome.";
        }
        if index == 1 {
            return "Separate the blocked component from the rest. Verify an independent part against its real contract before reconnecting it.";
        }
        return "Question the assumption shared by earlier attempts. Construct a counterexample and use it to revise the implementation.";
    }
    if index == 0 {
        return "Move to the highest-ranked independent unfinished item. Complete and verify it. Record the exact dependency preventing the original item.";
    }
    if index == 1 {
        return "Produce the smallest useful end-to-end result still possible. Check it against the original acceptance criteria and identify the precise remaining gap.";
    }
    "Audit the evidence for each open ID once. Finish any actionable gap now. If none can advance, report the specific missing input and stop."
}

pub fn recovery_prompt(attempt: usize, round: usize) -> String {
    let mut text = "Recovery: Keep IDs. Change tactics. ".to_string();
    text.push_str(recovery_lens(attempt, round));
    text.push_str(" Verify prior effects before retrying. Report the delta and check.");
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
