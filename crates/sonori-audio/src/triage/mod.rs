mod local;
mod remote;
mod types;

#[cfg(test)]
mod tests;

pub use local::{
    detect_breakthrough_turnaround, detect_pass_signal, measure_substantive_prose, plan_locally,
    prune_task_context,
};
pub use remote::{
    build_decision_triage_request, parse_decision_triage_response, resolve_editorial_plan,
    resolve_editorial_plan_with_endpoint,
};
pub use types::{
    EditorialPlan, LeadAngle, NarrativePace, TriageEndpoint, DECISION_TRIAGE_TIMEOUT_SECS,
    GEMINI_DECISIONS_URL, GEMINI_DECISION_MODEL,
};
