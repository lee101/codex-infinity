use std::time::Duration;

use chrono::TimeZone;
use chrono::Utc;
use codex_protocol::auth::KnownPlan;
use codex_protocol::auth::PlanType;
use codex_protocol::error::UsageLimitReachedError;
use codex_protocol::protocol::RateLimitReachedType;
use pretty_assertions::assert_eq;

use super::ResponsesStreamRequest;
use super::ResponsesStreamRetryState;
use super::delay_until_usage_limit_reset;
use super::handle_response_stream_error;
use super::is_auto_waitable_usage_limit;
use super::log_retry;
use super::should_report_first_websocket_retry;
use crate::realtime_history::RealtimeHistoryState;
use crate::session::step_context::StepContext;
use crate::session::tests::make_session_and_context;
use codex_analytics::CompactionPhase;
use codex_http_client::RetryAfter;
use codex_protocol::error::CodexErr;
use codex_protocol::error::RetryLimitReachedError;
use codex_protocol::error::UnexpectedResponseError;
use http::StatusCode;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::time::Instant;
use tracing_test::internal::MockWriter;

#[test]
fn auto_wait_skips_workspace_credit_and_spend_cap_errors() {
    let resets_at = Utc.with_ymd_and_hms(2026, 7, 10, 13, 0, 0).unwrap();
    for rate_limit_reached_type in [
        RateLimitReachedType::WorkspaceOwnerCreditsDepleted,
        RateLimitReachedType::WorkspaceMemberCreditsDepleted,
        RateLimitReachedType::WorkspaceOwnerUsageLimitReached,
        RateLimitReachedType::WorkspaceMemberUsageLimitReached,
    ] {
        let err = UsageLimitReachedError {
            plan_type: Some(PlanType::Known(KnownPlan::Pro)),
            resets_at: Some(resets_at),
            limit_window_minutes: None,
            rate_limits: None,
            promo_message: None,
            rate_limit_reached_type: Some(rate_limit_reached_type),
        };
        assert!(!is_auto_waitable_usage_limit(&err));
    }
}

#[test]
fn auto_wait_allows_rate_limit_with_reset_time() {
    let resets_at = Utc.with_ymd_and_hms(2026, 7, 10, 13, 0, 0).unwrap();
    for rate_limit_reached_type in [Some(RateLimitReachedType::RateLimitReached), None] {
        let err = UsageLimitReachedError {
            plan_type: Some(PlanType::Known(KnownPlan::Pro)),
            resets_at: Some(resets_at),
            limit_window_minutes: None,
            rate_limits: None,
            promo_message: None,
            rate_limit_reached_type,
        };
        assert!(is_auto_waitable_usage_limit(&err));
    }
}

#[test]
fn auto_wait_requires_reset_time() {
    let err = UsageLimitReachedError {
        plan_type: Some(PlanType::Known(KnownPlan::Pro)),
        resets_at: None,
        limit_window_minutes: None,
        rate_limits: None,
        promo_message: None,
        rate_limit_reached_type: None,
    };
    assert!(!is_auto_waitable_usage_limit(&err));
}

#[test]
fn delay_until_reset_is_zero_when_reset_time_has_passed() {
    let resets_at = Utc::now() - chrono::Duration::minutes(5);
    assert_eq!(
        delay_until_usage_limit_reset(resets_at),
        Some(Duration::from_secs(0))
    );
}

#[tokio::test]
async fn usage_limit_wait_can_be_cancelled() {
    let (session, turn_context) = make_session_and_context().await;
    let cancellation = tokio_util::sync::CancellationToken::new();
    cancellation.cancel();
    let error = CodexErr::UsageLimitReached(UsageLimitReachedError {
        plan_type: None,
        resets_at: Some(Utc::now() + chrono::Duration::hours(1)),
        limit_window_minutes: None,
        rate_limits: None,
        promo_message: None,
        rate_limit_reached_type: None,
    });
    let result = tokio::time::timeout(
        Duration::from_secs(1),
        super::wait_for_usage_limit_reset_if_applicable(
            &session,
            &turn_context,
            error,
            &cancellation,
        ),
    )
    .await
    .expect("cancelled wait should finish immediately");
    assert!(matches!(
        result.unwrap_err().details(),
        codex_protocol::error::CodexErrorDetails::TurnAborted
    ));
}

#[test]
fn server_overload_retry_starts_with_five_second_delay() {
    let state = ResponsesStreamRetryState::default();
    assert_eq!(state.server_overload_attempts, 0);
    assert_eq!(state.server_overload_retry_delay, Duration::from_secs(5));
}

#[tokio::test]
async fn server_overload_wait_rejects_non_overload_errors() {
    let (session, turn_context) = make_session_and_context().await;
    let mut state = ResponsesStreamRetryState::default();
    let result = super::wait_for_server_overload_retry(
        &mut state,
        &session,
        &turn_context,
        CodexErr::InternalServerError,
    )
    .await;
    assert!(matches!(
        result.unwrap_err().details(),
        codex_protocol::error::CodexErrorDetails::InternalServerError
    ));
    assert_eq!(state.server_overload_attempts, 0);
    assert_eq!(state.server_overload_retry_delay, Duration::from_secs(5));
}

/// Capacity waits grow without a bound and honor a server-advised deadline when present.
#[tokio::test]
async fn server_overload_wait_backs_off_exponentially_and_honors_server_advice() {
    let (session, turn_context) = make_session_and_context().await;
    let mut state = ResponsesStreamRetryState::default();
    tokio::time::pause();

    for (attempt, delay_secs) in [(1, 5), (2, 10), (3, 20), (4, 40), (5, 80), (6, 160)] {
        {
            let wait = super::wait_for_server_overload_retry(
                &mut state,
                &session,
                &turn_context,
                CodexErr::ServerOverloaded,
            );
            tokio::pin!(wait);
            assert!(futures::poll!(&mut wait).is_pending());
            tokio::time::advance(Duration::from_secs(delay_secs)).await;
            wait.await.expect("capacity wait should allow a retry");
        }
        assert_eq!(state.server_overload_attempts, attempt);
        assert_eq!(
            state.server_overload_retry_delay,
            Duration::from_secs(delay_secs * 2).min(super::MAX_SERVER_OVERLOAD_RETRY_DELAY)
        );
    }
    assert_eq!(
        state.server_overload_retry_delay,
        super::MAX_SERVER_OVERLOAD_RETRY_DELAY
    );

    let advice = RetryAfter::from_delay(Duration::from_secs(30)).expect("retry deadline");
    super::wait_for_server_overload_retry(
        &mut state,
        &session,
        &turn_context,
        CodexErr::ServerOverloaded.with_retry_after(advice),
    )
    .await
    .expect("advised capacity wait should allow a retry");
    let resumed_at = Instant::now();
    assert!(
        (advice.deadline()..=advice.deadline() + Duration::from_millis(1)).contains(&resumed_at),
        "advised capacity wait resumed at {resumed_at:?}, expected {advice:?}"
    );
    // Server advice owns the pacing while the local backoff stays pinned at its cap.
    assert_eq!(
        state.server_overload_retry_delay,
        super::MAX_SERVER_OVERLOAD_RETRY_DELAY
    );
}

// Debug builds also notify on short reconnects. Exercise the release decision directly.
#[tokio::test(start_paused = true)]
async fn first_websocket_retry_notice_requires_a_long_server_delay() {
    let limit = |status| {
        CodexErr::RetryLimit(RetryLimitReachedError {
            status,
            request_id: None,
        })
    };
    let delay = Duration::from_secs(10);
    let deadline = RetryAfter::from_delay(delay).expect("valid deadline");
    let err = limit(StatusCode::TOO_MANY_REQUESTS);
    assert!(!should_report_first_websocket_retry(&err, delay));
    let err = err.with_retry_after(deadline);
    assert!(should_report_first_websocket_retry(&err, delay));
    assert!(should_report_first_websocket_retry(
        &CodexErr::ServerOverloaded.with_retry_after(deadline),
        delay
    ));
    for other in [
        limit(StatusCode::SERVICE_UNAVAILABLE),
        CodexErr::QuotaExceeded,
    ] {
        assert!(!should_report_first_websocket_retry(
            &other.with_retry_after(deadline),
            delay
        ));
    }
    tokio::time::advance(Duration::from_millis(1)).await;
    assert!(!should_report_first_websocket_retry(
        &err,
        err.retry_delay(/*retry_count*/ 1).expect("server advice")
    ));
}

#[test_case::test_case(ResponsesStreamRequest::Sampling; "sampling")]
#[test_case::test_case(ResponsesStreamRequest::LocalCompaction(CompactionPhase::PreTurn); "local compaction")]
#[tokio::test]
async fn retry_logs_context_without_provider_details(request: ResponsesStreamRequest) {
    let (_session, turn_context) = make_session_and_context().await;
    let buffer: &'static std::sync::Mutex<Vec<u8>> =
        Box::leak(Box::new(std::sync::Mutex::new(Vec::new())));
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::WARN)
        .with_writer(MockWriter::new(buffer))
        .finish();
    let _subscriber_guard = tracing::subscriber::set_default(subscriber);

    let err = CodexErr::UnexpectedStatus(UnexpectedResponseError {
        status: StatusCode::BAD_GATEWAY,
        body: "private response body".into(),
        user_message: None,
        url: Some("https://provider.test/responses?api_key=private-key".into()),
        cf_ray: None,
        request_id: None,
        identity_authorization_error: None,
        identity_error_code: None,
    });
    log_retry(
        request,
        &turn_context,
        &err,
        /*retries*/ 2,
        /*max_retries*/ 5,
        Duration::from_secs(1),
    );

    let logs = String::from_utf8(
        buffer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone(),
    )
    .expect("retry log should be valid utf-8");
    assert!(logs.contains(&format!("request={request:?}")));
    assert!(logs.contains(&format!("turn_id={}", turn_context.sub_id)));
    assert!(logs.contains("retries=2"));
    assert!(logs.contains("max_retries=5"));
    assert!(logs.contains("delay=1s"));
    assert!(logs.contains("error_kind=\"unexpected_status\""));
    assert!(logs.contains("http_status_code=502"));
    assert!(!logs.contains("private-key"));
    assert!(!logs.contains("private response body"));
}

#[tokio::test]
async fn websocket_recovery_waits_for_server_deadline_and_next_request() {
    let (session, turn) = make_session_and_context().await;
    let client = &session.services.model_client;
    let mut stream = client.new_session();
    tokio::time::pause();
    let advice = RetryAfter::from_delay(Duration::from_mins(10)).expect("retry deadline");
    let error = CodexErr::ServerOverloaded.with_retry_after(advice);
    assert!(stream.try_switch_fallback_transport(&turn.session_telemetry, &error));

    tokio::time::advance(Duration::from_mins(5)).await;
    client.retry_websocket_at_request_start();
    assert!(!client.responses_websocket_enabled());

    tokio::time::advance(Duration::from_mins(5)).await;
    // A 426 on the HTTP POST is not a WebSocket handshake rejection.
    let http_error = CodexErr::UnexpectedStatus(UnexpectedResponseError {
        status: StatusCode::UPGRADE_REQUIRED,
        body: String::new(),
        user_message: None,
        url: None,
        cf_ray: None,
        request_id: None,
        identity_authorization_error: None,
        identity_error_code: None,
    });
    assert!(!stream.try_switch_fallback_transport(&turn.session_telemetry, &http_error));
    assert!(!client.responses_websocket_enabled());
    client.retry_websocket_at_request_start();
    assert!(client.responses_websocket_enabled());
}

/// Time spent reporting a retry must count toward the server's original deadline.
#[tokio::test]
#[expect(
    clippy::await_holding_invalid_type,
    reason = "test holds the event-delivery lock to delay notification while virtual time advances"
)]
async fn stream_retry_preserves_deadline_across_delayed_notification() {
    let (mut session, turn_context) = make_session_and_context().await;
    let step_context = StepContext::for_test(Arc::new(turn_context));
    session.realtime_history = Some(Mutex::new(RealtimeHistoryState::default()));
    let mut client_session = session.services.model_client.new_session();
    // The second retry emits a notification even when release builds hide the first.
    let mut retry_state = ResponsesStreamRetryState {
        retries: 1,
        ..Default::default()
    };

    tokio::time::pause();
    let advice = RetryAfter::from_delay(Duration::from_secs(10)).expect("retry deadline");
    tokio::time::advance(Duration::from_secs(4)).await;

    // Hold the event-delivery lock so reporting the error consumes part of the deadline.
    let history_guard = session.realtime_history.as_ref().unwrap().lock().await;
    let retry = handle_response_stream_error(
        &mut retry_state,
        CodexErr::InternalServerError.with_retry_after(advice),
        &mut client_session,
        &session,
        &step_context,
        ResponsesStreamRequest::Sampling,
    );
    tokio::pin!(retry);
    assert!(futures::poll!(&mut retry).is_pending());
    tokio::time::advance(Duration::from_secs(4)).await;
    drop(history_guard);

    assert!(futures::poll!(&mut retry).is_pending());
    tokio::time::advance(Duration::from_secs(1)).await;
    assert!(futures::poll!(&mut retry).is_pending());
    retry.await.expect("retry should be allowed");
    // Tokio rounds timer deadlines up to the next millisecond.
    let resumed_at = Instant::now();
    assert!(
        (advice.deadline()..=advice.deadline() + Duration::from_millis(1)).contains(&resumed_at),
        "retry resumed at {resumed_at:?}, expected {advice:?}"
    );
}
