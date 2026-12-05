//! The worker thread: one synchronous HTTP round trip per job.
//!
//! Split from `driver` under HR-2.2; behaviour-neutral.

use super::*;

/// The worker thread: one synchronous HTTP round trip per job (§4.1: the thread *is* the
/// async boundary; no runtime is needed to keep the host non-blocking).
pub(super) fn run_worker(
    mut client: ChatClient,
    jobs: Receiver<Job>,
    results: Sender<WorkerMessage>,
) {
    while let Ok(job) = jobs.recv() {
        if job.begin_turn {
            client.begin_turn();
        }

        let mut request = ChatRequest::tool_calls(
            vec![Message::system(SYSTEM_PROMPT), Message::user(job.prompt)],
            job.temperature,
            job.max_tokens,
        );

        if let Some(effort) = job.thinking {
            request = request.with_thinking(effort);
        }

        let outcome = client.complete(&request, job.estimated_tokens);
        let message = WorkerMessage {
            turn_token: job.turn_token,
            outcome,
            client_stats: client.stats(),
            budget: client.budget_state(),
        };

        if results.try_send(message).is_err() {
            // The driver is gone (shutdown) or the queue is full: a full queue cannot
            // happen with one turn in flight, and a closed one means "stop".
            if results.is_empty() {
                break;
            }
        }
    }
}
