//! wm-screen-narrate — describe the screen via Claude vision.
//!
//! CLI entry point. Subcommands: screenshot, describe, `read_text`, `find_in_image`.
#![allow(clippy::print_stdout, clippy::print_stderr, clippy::redundant_pub_crate)]

mod api;
mod budget;
mod capture;
mod config;
mod error;
mod janitor;
mod telemetry;

use capture::{Region, SCREENSHOT_DIR};
use clap::{Parser, Subcommand};
use config::{load_config, Config};
use std::process::ExitCode;

/// wm-screen-narrate: describe the screen via Claude vision.
#[derive(Parser)]
#[command(name = "wm-screen-narrate", version, about)]
struct Cli {
    /// Subcommand to run.
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Capture focused window (or region) and return PNG path.
    Screenshot {
        /// Region to capture: "screen", "x,y,w,h", or omit for focused window.
        #[arg(long)]
        region: Option<String>,
    },
    /// Capture screenshot and describe it via Claude vision.
    Describe {
        /// Prompt to send to Claude.
        #[arg(long)]
        prompt: String,
        /// Region to capture.
        #[arg(long)]
        region: Option<String>,
        /// Model to use (default: `claude-sonnet-4-5`).
        #[arg(long)]
        model: Option<String>,
    },
    /// OCR: read all visible text in the focused window.
    ReadText {
        /// Region to capture.
        #[arg(long)]
        region: Option<String>,
    },
    /// Find an element in the focused window image.
    FindInImage {
        /// What to find (e.g. "is there a play button?").
        #[arg(long)]
        prompt: String,
        /// Region to capture.
        #[arg(long)]
        region: Option<String>,
    },
}

fn resolve_region(
    region_arg: Option<&str>,
    allow_fullscreen_default: bool,
) -> Result<Region, error::NarrateError> {
    region_arg.map_or(
        if allow_fullscreen_default {
            Ok(Region::FullScreen)
        } else {
            Ok(Region::FocusedWindow)
        },
        capture::parse_region,
    )
}

/// Require `ANTHROPIC_API_KEY`; return the key or an error.
fn require_api_key() -> Result<String, error::NarrateError> {
    std::env::var("ANTHROPIC_API_KEY")
        .map_err(|_| error::NarrateError::Other("ANTHROPIC_API_KEY not set".to_owned()))
}

/// Check budget; print `budget_exceeded` JSON and return `false` if over limit.
fn check_budget(cfg: &Config) -> Result<bool, Box<dyn std::error::Error>> {
    match budget::check_and_increment(cfg.daily_limit)? {
        budget::BudgetCheckResult::Exceeded { used, limit } => {
            let out = serde_json::json!({
                "error": "budget_exceeded",
                "used": used,
                "limit": limit
            });
            println!("{out}");
            Ok(false)
        }
        budget::BudgetCheckResult::Allowed { .. } => Ok(true),
    }
}

/// Capture a screenshot for the given region arg and config.
fn do_capture(
    region_arg: Option<&str>,
    cfg: &Config,
) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let reg = resolve_region(region_arg, cfg.allow_fullscreen_default)?;
    let path = capture::screenshot_path()?;
    capture::capture_region(&reg, &path)?;
    Ok(path)
}

fn cmd_screenshot(
    region: Option<&str>,
    cfg: &Config,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = do_capture(region, cfg)?;
    let out = serde_json::json!({ "path": path.to_string_lossy() });
    println!("{out}");
    Ok(())
}

fn cmd_describe(
    prompt: &str,
    region: Option<&str>,
    model: Option<&str>,
    cfg: &Config,
) -> Result<(), Box<dyn std::error::Error>> {
    let api_key = require_api_key()?;
    if !check_budget(cfg)? {
        return Ok(());
    }
    let path = do_capture(region, cfg)?;
    let chosen_model = model.unwrap_or(&cfg.default_model);
    let request = api::build_vision_request(&path, prompt, None, chosen_model)?;
    let result = api::send_vision_request(&request, &api_key)?;
    let entry = telemetry::TelemetryEntry::new(
        result.model.clone(),
        result.tokens_in,
        result.tokens_out,
        result.latency_ms,
        "describe".to_owned(),
    );
    let _ = telemetry::append_entry(&entry);
    let out = serde_json::json!({
        "text": result.text,
        "model": result.model,
        "latency_ms": result.latency_ms
    });
    println!("{out}");
    Ok(())
}

fn cmd_read_text(
    region: Option<&str>,
    cfg: &Config,
) -> Result<(), Box<dyn std::error::Error>> {
    let api_key = require_api_key()?;
    if !check_budget(cfg)? {
        return Ok(());
    }
    let path = do_capture(region, cfg)?;
    let request = api::build_vision_request(
        &path,
        "Read and transcribe all visible text in this image.",
        Some(api::OCR_SYSTEM_PROMPT),
        &cfg.default_model,
    )?;
    let result = api::send_vision_request(&request, &api_key)?;
    let entry = telemetry::TelemetryEntry::new(
        result.model.clone(),
        result.tokens_in,
        result.tokens_out,
        result.latency_ms,
        "read_text".to_owned(),
    );
    let _ = telemetry::append_entry(&entry);
    let out = serde_json::json!({ "text": result.text });
    println!("{out}");
    Ok(())
}

fn cmd_find_in_image(
    prompt: &str,
    region: Option<&str>,
    cfg: &Config,
) -> Result<(), Box<dyn std::error::Error>> {
    let api_key = require_api_key()?;
    if !check_budget(cfg)? {
        return Ok(());
    }
    let path = do_capture(region, cfg)?;
    let request = api::build_vision_request(
        &path,
        prompt,
        Some(api::FIND_SYSTEM_PROMPT),
        &cfg.default_model,
    )?;
    let result = api::send_vision_request(&request, &api_key)?;
    let entry = telemetry::TelemetryEntry::new(
        result.model.clone(),
        result.tokens_in,
        result.tokens_out,
        result.latency_ms,
        "find_in_image".to_owned(),
    );
    let _ = telemetry::append_entry(&entry);
    // Parse the JSON response from Claude.
    let parsed: serde_json::Value = serde_json::from_str(result.text.trim()).unwrap_or_else(|_| {
        serde_json::json!({
            "found": false,
            "where_natural_language": result.text.trim()
        })
    });
    println!("{parsed}");
    Ok(())
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let cfg = load_config()?;

    // Run janitor on every invocation (best-effort, non-fatal).
    let _ = janitor::reap_old_screenshots(SCREENSHOT_DIR, cfg.screenshot_ttl_secs);

    match cli.command {
        Cmd::Screenshot { region } => cmd_screenshot(region.as_deref(), &cfg),
        Cmd::Describe { prompt, region, model } => {
            cmd_describe(&prompt, region.as_deref(), model.as_deref(), &cfg)
        }
        Cmd::ReadText { region } => cmd_read_text(region.as_deref(), &cfg),
        Cmd::FindInImage { prompt, region } => cmd_find_in_image(&prompt, region.as_deref(), &cfg),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
