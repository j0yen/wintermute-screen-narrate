//! Screen capture logic using xdotool + scrot (or grim for Wayland).

use crate::error::NarrateError;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// Region to capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Region {
    /// Capture the focused window (default).
    FocusedWindow,
    /// Capture the full screen (requires explicit opt-in).
    FullScreen,
    /// Capture a specific geometry.
    Geometry {
        /// X offset in pixels.
        x: i32,
        /// Y offset in pixels.
        y: i32,
        /// Width in pixels.
        w: u32,
        /// Height in pixels.
        h: u32,
    },
}

/// Window geometry returned by xdotool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WindowGeometry {
    /// X position.
    pub(crate) x: i32,
    /// Y position.
    pub(crate) y: i32,
    /// Width.
    pub(crate) w: u32,
    /// Height.
    pub(crate) h: u32,
}

/// Parse a region string like "x,y,w,h" or "screen".
///
/// # Errors
/// Returns error if the string cannot be parsed as geometry.
pub(crate) fn parse_region(input: &str) -> Result<Region, NarrateError> {
    if input == "screen" {
        return Ok(Region::FullScreen);
    }
    let parts: Vec<&str> = input.split(',').collect();
    if parts.len() != 4 {
        return Err(NarrateError::Other(format!(
            "region must be 'screen' or 'x,y,w,h', got: {input}"
        )));
    }
    let parse_coord = |value: &str, name: &str| -> Result<i64, NarrateError> {
        value
            .trim()
            .parse::<i64>()
            .map_err(|_| NarrateError::Other(format!("invalid {name} in region: {value}")))
    };
    let px = parts.first().copied().unwrap_or("");
    let py = parts.get(1).copied().unwrap_or("");
    let pw = parts.get(2).copied().unwrap_or("");
    let ph = parts.get(3).copied().unwrap_or("");
    let coord_x = parse_coord(px, "x")?;
    let coord_y = parse_coord(py, "y")?;
    let coord_w = parse_coord(pw, "w")?;
    let coord_h = parse_coord(ph, "h")?;
    if coord_w <= 0 || coord_h <= 0 {
        return Err(NarrateError::Other(format!(
            "region w and h must be positive, got w={coord_w} h={coord_h}"
        )));
    }
    let geo_x = i32::try_from(coord_x)
        .map_err(|_| NarrateError::Other(format!("x value out of range: {coord_x}")))?;
    let geo_y = i32::try_from(coord_y)
        .map_err(|_| NarrateError::Other(format!("y value out of range: {coord_y}")))?;
    let geo_w = u32::try_from(coord_w)
        .map_err(|_| NarrateError::Other(format!("w value out of range: {coord_w}")))?;
    let geo_h = u32::try_from(coord_h)
        .map_err(|_| NarrateError::Other(format!("h value out of range: {coord_h}")))?;
    Ok(Region::Geometry {
        x: geo_x,
        y: geo_y,
        w: geo_w,
        h: geo_h,
    })
}

/// Directory for temporary screenshots.
pub(crate) const SCREENSHOT_DIR: &str = "/tmp/wm-screen-shots";

/// Returns the output path for a new screenshot.
///
/// # Errors
/// Returns error if the timestamp cannot be obtained or directory creation fails.
pub(crate) fn screenshot_path() -> Result<PathBuf, NarrateError> {
    std::fs::create_dir_all(SCREENSHOT_DIR)?;
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| NarrateError::Other(format!("system time error: {e}")))?
        .as_micros();
    Ok(PathBuf::from(format!("{SCREENSHOT_DIR}/{ts}.png")))
}

/// Get focused window geometry via xdotool.
///
/// # Errors
/// Returns error if xdotool is not found or fails.
pub(crate) fn get_focused_window_geometry() -> Result<WindowGeometry, NarrateError> {
    // Check xdotool is available
    which_binary("xdotool")?;

    // Get active window ID
    let id_out = Command::new("xdotool")
        .args(["getactivewindow"])
        .output()
        .map_err(|e| NarrateError::CaptureFailed(format!("xdotool getactivewindow: {e}")))?;

    if !id_out.status.success() {
        return Err(NarrateError::CaptureFailed(
            "xdotool getactivewindow failed — no focused window?".to_owned(),
        ));
    }
    let window_id = String::from_utf8_lossy(&id_out.stdout).trim().to_owned();

    // Get window geometry
    let geom_out = Command::new("xdotool")
        .args(["getwindowgeometry", "--shell", &window_id])
        .output()
        .map_err(|e| NarrateError::CaptureFailed(format!("xdotool getwindowgeometry: {e}")))?;

    if !geom_out.status.success() {
        return Err(NarrateError::CaptureFailed(
            "xdotool getwindowgeometry failed".to_owned(),
        ));
    }
    parse_xdotool_geometry(&String::from_utf8_lossy(&geom_out.stdout))
}

/// Parse xdotool --shell geometry output.
///
/// Expected format:
/// ```text
/// X=100
/// Y=200
/// WIDTH=800
/// HEIGHT=600
/// ```
///
/// # Errors
/// Returns error if the output cannot be parsed.
pub(crate) fn parse_xdotool_geometry(output: &str) -> Result<WindowGeometry, NarrateError> {
    let mut gx: Option<i32> = None;
    let mut gy: Option<i32> = None;
    let mut gw: Option<u32> = None;
    let mut gh: Option<u32> = None;

    for line in output.lines() {
        let line = line.trim();
        if let Some(val) = line.strip_prefix("X=") {
            gx = val.parse().ok();
        } else if let Some(val) = line.strip_prefix("Y=") {
            gy = val.parse().ok();
        } else if let Some(val) = line.strip_prefix("WIDTH=") {
            gw = val.parse().ok();
        } else if let Some(val) = line.strip_prefix("HEIGHT=") {
            gh = val.parse().ok();
        }
    }

    match (gx, gy, gw, gh) {
        (Some(x), Some(y), Some(w), Some(h)) => Ok(WindowGeometry { x, y, w, h }),
        _ => Err(NarrateError::CaptureFailed(format!(
            "could not parse xdotool geometry from: {output}"
        ))),
    }
}

/// Check that a binary is available on PATH.
///
/// # Errors
/// Returns [`NarrateError::BinaryNotFound`] if the binary is absent.
pub(crate) fn which_binary(name: &str) -> Result<(), NarrateError> {
    let status = Command::new("which")
        .arg(name)
        .output()
        .map_err(|e| NarrateError::Other(format!("which failed: {e}")))?;
    if status.status.success() {
        Ok(())
    } else {
        Err(NarrateError::BinaryNotFound {
            name: name.to_owned(),
        })
    }
}

/// Detect which capture binary is available (grim preferred, scrot fallback).
///
/// # Errors
/// Returns error if neither grim nor scrot is found on PATH.
pub(crate) fn detect_capture_binary() -> Result<&'static str, NarrateError> {
    if which_binary("grim").is_ok() {
        return Ok("grim");
    }
    if which_binary("scrot").is_ok() {
        return Ok("scrot");
    }
    Err(NarrateError::BinaryNotFound {
        name: "scrot (or grim)".to_owned(),
    })
}

/// Capture a screenshot of the given region to `output_path`.
///
/// Uses scrot for X11 geometry capture or grim if available.
///
/// # Errors
/// Returns error if capture binary is unavailable or capture fails.
pub(crate) fn capture_region(region: &Region, output_path: &Path) -> Result<(), NarrateError> {
    let capture_bin = detect_capture_binary()?;

    match region {
        Region::FullScreen => capture_fullscreen(capture_bin, output_path),
        Region::FocusedWindow => {
            let geom = get_focused_window_geometry()?;
            capture_geometry(
                capture_bin,
                CaptureGeom {
                    x: geom.x,
                    y: geom.y,
                    w: geom.w,
                    h: geom.h,
                },
                output_path,
            )
        }
        Region::Geometry { x, y, w, h } => {
            capture_geometry(capture_bin, CaptureGeom { x: *x, y: *y, w: *w, h: *h }, output_path)
        }
    }
}

fn capture_fullscreen(bin: &str, output: &Path) -> Result<(), NarrateError> {
    let status = if bin == "grim" {
        Command::new("grim")
            .arg(output)
            .status()
            .map_err(|e| NarrateError::CaptureFailed(format!("grim: {e}")))?
    } else {
        Command::new("scrot")
            .arg(output)
            .status()
            .map_err(|e| NarrateError::CaptureFailed(format!("scrot: {e}")))?
    };
    if status.success() {
        Ok(())
    } else {
        Err(NarrateError::CaptureFailed(
            "full-screen capture failed".to_owned(),
        ))
    }
}

/// Geometry struct to pass to capture functions, avoiding too-many-args.
#[derive(Clone, Copy)]
struct CaptureGeom {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
}

fn capture_geometry(bin: &str, geom: CaptureGeom, output: &Path) -> Result<(), NarrateError> {
    let CaptureGeom { x, y, w, h } = geom;
    let status = if bin == "grim" {
        // grim -g "x,y wxh"
        let geometry = format!("{x},{y} {w}x{h}");
        Command::new("grim")
            .args(["-g", &geometry, output.to_str().unwrap_or_default()])
            .status()
            .map_err(|e| NarrateError::CaptureFailed(format!("grim: {e}")))?
    } else {
        // scrot -a x,y,w,h output.png
        let area = format!("{x},{y},{w},{h}");
        Command::new("scrot")
            .args(["-a", &area, output.to_str().unwrap_or_default()])
            .status()
            .map_err(|e| NarrateError::CaptureFailed(format!("scrot: {e}")))?
    };
    if status.success() {
        Ok(())
    } else {
        Err(NarrateError::CaptureFailed(format!(
            "geometry capture failed: {x},{y},{w},{h}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_region_screen() {
        assert_eq!(parse_region("screen").unwrap(), Region::FullScreen);
    }

    #[test]
    fn parse_region_geometry() {
        let r = parse_region("10,20,800,600").unwrap();
        assert_eq!(
            r,
            Region::Geometry {
                x: 10,
                y: 20,
                w: 800,
                h: 600
            }
        );
    }

    #[test]
    fn parse_region_invalid() {
        assert!(parse_region("not-valid").is_err());
        assert!(parse_region("10,20,0,600").is_err()); // zero width
        assert!(parse_region("10,20,800").is_err()); // missing field
    }

    #[test]
    fn parse_xdotool_output() {
        let output = "SCREEN=0\nX=100\nY=200\nWIDTH=800\nHEIGHT=600\nMAP_STATE=IsViewable\n";
        let geom = parse_xdotool_geometry(output).unwrap();
        assert_eq!(geom.x, 100);
        assert_eq!(geom.y, 200);
        assert_eq!(geom.w, 800);
        assert_eq!(geom.h, 600);
    }

    #[test]
    fn parse_xdotool_missing_fields() {
        let output = "X=100\nY=200\n"; // missing WIDTH and HEIGHT
        assert!(parse_xdotool_geometry(output).is_err());
    }
}
