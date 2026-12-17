//! Demo mode: a stand-in model that answers every pipeline role with canned
//! text after a short delay, so the whole app (progress, scores, revisions,
//! review screens) can be tried and tested without a key or network.
//!
//! Each section fails its first evaluation and passes after one revision, so
//! a demo run shows the full draft, score, revise, re-score cycle.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use autoessay_providers::Usage;

use crate::error::PipelineResult;
use crate::llm::{ChatRequest, LlmClient, LlmResponse, Route, UsageTotals};

/// Canned research notes with two sources.
pub const DEMO_RESEARCH: &str = "## Research notes (demo)

### Key Claims
- Claim: Short daily walks are linked to better mood | Source: src_01 | Confidence: high
- Claim: City design shapes how much people walk | Source: src_02 | Confidence: medium

### Sources
- [src_01] Walking and Wellbeing, A. Rivera, 2021, https://example.org/walking, Mood improved after ten-minute walks
- [src_02] Streets for People, J. Okafor, 2019, https://example.org/streets, Wider pavements doubled foot traffic";

/// Canned outline with three sections.
pub const DEMO_OUTLINE: &str = "## Thesis
Walking is the cheapest health habit we have, and cities decide who gets it.

## Argument Structure
1. **The Ten-Minute Habit** — What the evidence says about short walks | Sources: [src_01]
2. **Streets Decide** — How design invites or blocks walking | Sources: [src_02]
3. **Who Gets to Walk** — Access, safety and time | Sources: [src_01, src_02]

## Counterargument Section
Some argue walking is a personal choice, not a design problem.

## Conclusion Arc
Treat pavements like medicine.";

const DEMO_OUTLINE_REVIEW: &str = r#"{"thesis": 8.0, "structure": 8.0, "source_coverage": 7.0, "counterargument": 7.0, "overall": "pass", "issues": [], "notes": "Clear thesis and a fair counterargument."}"#;

const DEMO_FAIL: &str = r#"{"accuracy": 6.5, "coherence": 7.0, "style": 6.0, "source_integrity": 7.0, "overall": "fail", "hallucination_flags": [{"claim": "walking doubles lifespan", "severity": "major", "note": "Not in the research notes."}], "claims": [{"claim": "Short walks lift mood", "source_id": "src_01", "status": "supported", "note": ""}, {"claim": "walking doubles lifespan", "source_id": null, "status": "unsupported", "note": "No source."}], "notes": "Cut the lifespan claim and tighten the opening."}"#;

const DEMO_PASS: &str = r#"{"accuracy": 9.2, "coherence": 9.0, "style": 9.1, "source_integrity": 9.3, "overall": "pass", "hallucination_flags": [], "claims": [{"claim": "Short walks lift mood", "source_id": "src_01", "status": "supported", "note": ""}], "notes": "Sourced and readable."}"#;

const DEMO_DRAFT: &str = "Ten minutes is not much. It is the gap between two meetings, the walk to a bus stop, a lap around the block after dinner. Yet the research is consistent: people who take short walks most days report better mood than those who do not [src_01]. Some writers go further and claim walking doubles lifespan, which makes for a good headline.\n\nThe habit is easy to start and easy to lose. What keeps it going is rarely willpower. It is whether the walk is pleasant, safe and on the way to somewhere.";

const DEMO_REVISION: &str = "Ten minutes is not much. It is the gap between two meetings, the walk to a bus stop, a lap around the block after dinner. Yet the research is consistent: people who take short walks most days report better mood than those who do not [src_01].\n\nThe habit is easy to start and easy to lose. What keeps it going is rarely willpower. It is whether the walk is pleasant, safe and on the way to somewhere, which is a question of how streets are built as much as of personal resolve.";

const DEMO_BRIEF: &str = "1. [Paragraph 1] Remove the unsupported lifespan claim.\n2. [Paragraph 2] Link the habit to street design to set up the next section.";

const DEMO_PANEL: &str = "**Verdict:** clear and well paced (demo review).\n\n- Paragraph 1 opens with a concrete image.\n- Paragraph 3 could use one more number.\n- The ending lands.";

/// A model stand-in for demo mode. See the module docs.
pub struct DemoLlm {
    delay: Duration,
    evaluations: AtomicU64,
    usage: Mutex<UsageTotals>,
}

impl DemoLlm {
    /// A demo model that waits `delay` before every answer.
    pub fn new(delay: Duration) -> Self {
        DemoLlm {
            delay,
            evaluations: AtomicU64::new(0),
            usage: Mutex::new(UsageTotals::default()),
        }
    }

    fn answer(&self, request: &ChatRequest) -> &'static str {
        match request.role.as_str() {
            "research" => DEMO_RESEARCH,
            "outline" => DEMO_OUTLINE,
            "outline_review" => DEMO_OUTLINE_REVIEW,
            "drafting" => DEMO_DRAFT,
            "revision" | "tightening" => DEMO_REVISION,
            "revision_brief" => DEMO_BRIEF,
            "reader_panel" => DEMO_PANEL,
            "judge" => DEMO_PASS,
            "evaluation" => {
                // Odd evaluations fail, even ones pass: each section is
                // revised exactly once.
                let n = self.evaluations.fetch_add(1, Ordering::SeqCst);
                if n.is_multiple_of(2) {
                    DEMO_FAIL
                } else {
                    DEMO_PASS
                }
            }
            _ => DEMO_BRIEF,
        }
    }
}

impl LlmClient for DemoLlm {
    async fn chat(&self, request: ChatRequest) -> PipelineResult<LlmResponse> {
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        let content = self.answer(&request);
        let usage = Usage {
            prompt_tokens: (request.all_text().len() / 4) as u32,
            completion_tokens: (content.len() / 4) as u32,
            cached_tokens: 0,
        };
        match self.usage.lock() {
            Ok(mut totals) => totals.record(&usage),
            Err(poisoned) => poisoned.into_inner().record(&usage),
        }
        Ok(LlmResponse {
            content: content.to_string(),
            model: "demo".to_string(),
            provider: "demo".to_string(),
            usage,
            finish_reason: "stop".to_string(),
        })
    }

    fn route_for_role(&self, role: &str) -> Option<Route> {
        let model = match role {
            "drafting" | "revision" | "tightening" => "demo-writer",
            "judge" => "demo-judge",
            _ => "demo-editor",
        };
        Some(Route {
            provider: "demo".to_string(),
            model: model.to_string(),
        })
    }

    fn usage_totals(&self) -> UsageTotals {
        match self.usage.lock() {
            Ok(totals) => *totals,
            Err(poisoned) => *poisoned.into_inner(),
        }
    }

    fn reset_usage(&self) {
        match self.usage.lock() {
            Ok(mut totals) => *totals = UsageTotals::default(),
            Err(poisoned) => *poisoned.into_inner() = UsageTotals::default(),
        }
    }
}
