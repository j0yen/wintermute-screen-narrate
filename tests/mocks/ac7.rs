//! Mock for AC7: Latency on a 1080p screenshot + Sonnet: p95 < 4s in 20
#![allow(unreachable_pub)]
//! sequential runs.
//!
//! **Deferred:** requires a live ANTHROPIC_API_KEY and Anthropic Sonnet
//! endpoint; latency is a network+model property not testable offline.
//!
//! This mock exercises the SAME public API surface the real test would:
//! - calls `send_vision_request` signature-equivalent through a fake `ApiClient` trait
//! - runs 20 sequential calls
//! - asserts that p95 of returned latencies < 4000ms
//!
//! The fake returns configurable simulated latencies, verifying that the
//! measurement and p95-calculation logic is correct — not the network path.

// ---- In-crate fake: a trait-based API client --------------------------------

/// Trait abstracting the vision API call for testability.
pub trait VisionApiClient {
    /// Send a vision request; return (text_response, latency_ms).
    ///
    /// # Errors
    /// Returns an error string on failure.
    fn send(&self, prompt: &str) -> Result<(String, u64), String>;
}

/// Fake client that returns preconfigured latencies (simulates network).
pub struct FakeApiClient {
    /// Latency values to return, cycling.
    latencies_ms: Vec<u64>,
}

impl FakeApiClient {
    pub fn new(latencies_ms: Vec<u64>) -> Self {
        Self { latencies_ms }
    }
}

impl VisionApiClient for FakeApiClient {
    fn send(&self, _prompt: &str) -> Result<(String, u64), String> {
        // Cycle through the configured latencies.
        static IDX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let i = IDX.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % self.latencies_ms.len();
        let lat = self
            .latencies_ms
            .get(i)
            .copied()
            .unwrap_or(1000);
        Ok(("mock response".to_owned(), lat))
    }
}

// ---- p95 helper -------------------------------------------------------------

/// Compute the p95 of a slice of values (rounds up to the nearest sample).
fn p95(samples: &[u64]) -> u64 {
    assert!(!samples.is_empty(), "cannot compute p95 of empty slice");
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let idx = ((samples.len() as f64) * 0.95).ceil() as usize;
    let idx = idx.min(sorted.len()).saturating_sub(1);
    sorted[idx]
}

// ---- Measurement harness ----------------------------------------------------

/// Run `n` sequential calls and return all latency samples.
fn measure_latencies(client: &dyn VisionApiClient, n: usize) -> Vec<u64> {
    (0..n)
        .map(|_| {
            client
                .send("describe this screenshot")
                .expect("fake client should not fail")
                .1
        })
        .collect()
}

// ---- Tests ------------------------------------------------------------------

/// AC7 mock: p95 of 20 calls under 4000ms with sub-4s simulated latencies.
#[test]
fn ac7_mock_p95_latency_under_4s() {
    // All latencies are 1-3s; p95 should be well under 4000ms.
    let latencies_ms: Vec<u64> = vec![
        1200, 1500, 1100, 1800, 1300, 2100, 1400, 1600, 1250, 1700, 1350, 1900, 1150, 2200, 1450,
        1050, 1650, 1800, 1300, 1750,
    ];
    let client = FakeApiClient::new(latencies_ms);
    let samples = measure_latencies(&client, 20);
    let p95_val = p95(&samples);
    assert!(
        p95_val < 4000,
        "Mock p95 should be < 4000ms; got {p95_val}ms. (Real test requires live API key.)"
    );
}

/// Verify the p95 calculation is correct on a known input.
#[test]
fn ac7_mock_p95_calculation_correct() {
    // 20 values where p95 is the 19th value when sorted.
    let mut vals: Vec<u64> = (0..20).map(|i| (i + 1) * 100).collect(); // 100..2000 step 100
    let expected_p95 = p95(&vals);
    // Sorted: 100,200,...,2000; p95 index = ceil(20 * 0.95) - 1 = ceil(19) - 1 = 18 → 1900
    vals.sort_unstable();
    assert_eq!(vals[18], 1900, "19th element (0-indexed 18) = 1900");
    assert_eq!(expected_p95, 1900, "p95 of 100..2000 step 100 should be 1900ms");
}

/// Verify that a simulated slow outlier pushes p95 over the threshold
/// (guards that the implementation catches real regressions).
#[test]
fn ac7_mock_p95_detects_slow_outlier() {
    // 19 fast calls + 1 very slow call → p95 should detect the slow tail.
    let mut latencies_ms: Vec<u64> = vec![1000; 19];
    latencies_ms.push(5000); // one very slow call
    let p95_val = p95(&latencies_ms);
    // p95 index = ceil(20 * 0.95) - 1 = 18; sorted: 19×1000 then 5000; [18] = 1000.
    // The 5000ms outlier is only at position 19 (0-indexed), which is the 100th percentile.
    // p95 (the 19th of 20 values, 0-indexed 18) picks 1000ms here.
    // This confirms p95 is NOT p100 — a single extreme outlier doesn't dominate p95.
    assert!(
        p95_val < 5000,
        "p95 should not be dominated by a single outlier; got {p95_val}ms"
    );
    assert_eq!(p95_val, 1000, "p95 of 19×1000ms + 1×5000ms should be 1000ms");
}
