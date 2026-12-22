use crate::config::{discover_widgets, save_widget_manifest};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct LayoutPresetInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
}

pub fn all_presets() -> Vec<LayoutPresetInfo> {
    vec![
        LayoutPresetInfo {
            id: "dual_wing",
            name: "Dual-Wing Studio",
            description: "Links Uhr & Telemetrie, rechts Wetter & Media — Mitte komplett frei",
        },
        LayoutPresetInfo {
            id: "editorial_center",
            name: "Editorial Center",
            description: "Uhr zentriert oben, Wetter & Media flankierend",
        },
        LayoutPresetInfo {
            id: "left_rail",
            name: "Telemetry Rail",
            description: "Kompakte Spalte links, Media & Wetter oben rechts",
        },
        LayoutPresetInfo {
            id: "minimal",
            name: "Minimal Zen",
            description: "Nur Uhr, Wetter & Media — maximale Ruhe auf dem Wallpaper",
        },
    ]
}

/// Snaps a coordinate to the nearest multiple of `grid` pixels (0 disables snapping).
pub fn snap_coord(value: i32, grid: u32) -> i32 {
    if grid <= 1 {
        return value;
    }
    let g = grid as i32;
    let rem = value.rem_euclid(g);
    if rem * 2 >= g {
        value + (g - rem)
    } else {
        value - rem
    }
}

/// Magnetically snaps `(x, y)` of a `(w, h)` widget to neighboring widget edges or centers
/// within `threshold` pixels, falling back to `snap_coord(..., grid)` on each axis independently.
pub fn snap_to_neighbors(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    neighbors: &[(i32, i32, i32, i32)],
    grid: u32,
    threshold: i32,
) -> (i32, i32) {
    let mut best_x = None;
    let mut best_dx = threshold + 1;
    let mut best_y = None;
    let mut best_dy = threshold + 1;

    for &(nx, ny, nw, nh) in neighbors {
        // Horizontal alignment candidates: left-to-left, right-to-right, center-to-center
        let x_cands = [
            nx,                  // left flush with neighbor left
            nx + nw - w,         // right flush with neighbor right
            nx + (nw - w) / 2,   // horizontally centered with neighbor
        ];
        for cand in x_cands {
            let d = (x - cand).abs();
            if d < best_dx {
                best_dx = d;
                best_x = Some(cand);
            }
        }
        // Vertical alignment candidates: top-to-top, bottom-to-bottom, center-to-center
        let y_cands = [
            ny,
            ny + nh - h,
            ny + (nh - h) / 2,
        ];
        for cand in y_cands {
            let d = (y - cand).abs();
            if d < best_dy {
                best_dy = d;
                best_y = Some(cand);
            }
        }
    }

    let final_x = best_x.unwrap_or_else(|| snap_coord(x, grid));
    let final_y = best_y.unwrap_or_else(|| snap_coord(y, grid));
    (final_x, final_y)
}

/// Applies a named layout preset across existing widgets in `widgets_root`,
/// computing responsive, grid-aligned positions for `(screen_w, screen_h)`.
pub fn apply_preset(
    preset_id: &str,
    widgets_root: &Path,
    screen_w: i32,
    screen_h: i32,
    grid: u32,
) -> Result<(), String> {
    let sw = screen_w.max(1280);
    let sh = screen_h.max(720);
    let margin = snap_coord(48, grid.max(16));
    let gap = 24;

    let mut widgets = discover_widgets(widgets_root);
    if widgets.is_empty() {
        return Ok(());
    }

    for (dir, manifest) in &mut widgets {
        let w = manifest.width as i32;
        let h = manifest.height as i32;

        match preset_id {
            "dual_wing" => {
                manifest.enabled = true;
                match manifest.id.as_str() {
                    "clock-glass" => {
                        manifest.x = snap_coord(margin, grid);
                        manifest.y = snap_coord(margin, grid);
                    }
                    "system-monitor" => {
                        manifest.x = snap_coord(margin, grid);
                        manifest.y = snap_coord(margin + 186 + gap, grid);
                    }
                    "focus-hud" => {
                        manifest.x = snap_coord(margin, grid);
                        manifest.y = snap_coord((sh - h - 72).max(margin + 460), grid);
                    }
                    "weather-hud" => {
                        manifest.x = snap_coord(sw - w - margin, grid);
                        manifest.y = snap_coord(margin, grid);
                    }
                    "media-visualizer" => {
                        manifest.x = snap_coord(sw - w - margin, grid);
                        manifest.y = snap_coord(margin + 216 + gap, grid);
                    }
                    _ => {
                        manifest.x = snap_coord(manifest.x, grid);
                        manifest.y = snap_coord(manifest.y, grid);
                    }
                }
            }
            "editorial_center" => {
                manifest.enabled = true;
                match manifest.id.as_str() {
                    "clock-glass" => {
                        manifest.x = snap_coord((sw - w) / 2, grid);
                        manifest.y = snap_coord(margin, grid);
                    }
                    "weather-hud" => {
                        manifest.x = snap_coord(margin, grid);
                        manifest.y = snap_coord(margin, grid);
                    }
                    "system-monitor" => {
                        manifest.x = snap_coord(margin, grid);
                        manifest.y = snap_coord(sh - h - 72, grid);
                    }
                    "media-visualizer" => {
                        manifest.x = snap_coord((sw - w) / 2, grid);
                        manifest.y = snap_coord(sh - h - 72, grid);
                    }
                    "focus-hud" => {
                        manifest.x = snap_coord(sw - w - margin, grid);
                        manifest.y = snap_coord(sh - h - 72, grid);
                    }
                    _ => {
                        manifest.x = snap_coord(manifest.x, grid);
                        manifest.y = snap_coord(manifest.y, grid);
                    }
                }
            }
            "left_rail" => {
                manifest.enabled = true;
                match manifest.id.as_str() {
                    "clock-glass" => {
                        manifest.x = snap_coord(margin, grid);
                        manifest.y = snap_coord(margin, grid);
                    }
                    "system-monitor" => {
                        manifest.x = snap_coord(margin, grid);
                        manifest.y = snap_coord(margin + 186 + gap, grid);
                    }
                    "focus-hud" => {
                        manifest.x = snap_coord(margin, grid);
                        manifest.y = snap_coord(margin + 186 + gap + 246 + gap, grid);
                    }
                    "weather-hud" => {
                        manifest.x = snap_coord(sw - w - margin, grid);
                        manifest.y = snap_coord(margin, grid);
                    }
                    "media-visualizer" => {
                        manifest.x = snap_coord(sw - w - margin, grid);
                        manifest.y = snap_coord(sh - h - 72, grid);
                    }
                    _ => {
                        manifest.x = snap_coord(manifest.x, grid);
                        manifest.y = snap_coord(manifest.y, grid);
                    }
                }
            }
            "minimal" => match manifest.id.as_str() {
                "clock-glass" => {
                    manifest.enabled = true;
                    manifest.x = snap_coord((sw - w) / 2, grid);
                    manifest.y = snap_coord(margin + 24, grid);
                }
                "weather-hud" => {
                    manifest.enabled = true;
                    manifest.x = snap_coord(sw - w - margin, grid);
                    manifest.y = snap_coord(margin, grid);
                }
                "media-visualizer" => {
                    manifest.enabled = true;
                    manifest.x = snap_coord(margin, grid);
                    manifest.y = snap_coord(sh - h - 72, grid);
                }
                "system-monitor" | "focus-hud" => {
                    manifest.enabled = false;
                }
                _ => {
                    manifest.x = snap_coord(manifest.x, grid);
                    manifest.y = snap_coord(manifest.y, grid);
                }
            },
            _ => return Err(format!("Unbekanntes Layout-Preset '{}'", preset_id)),
        }

        save_widget_manifest(dir, manifest)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_coord_rounds_nearest_and_handles_zero() {
        assert_eq!(snap_coord(47, 16), 48);
        assert_eq!(snap_coord(41, 16), 48);
        assert_eq!(snap_coord(39, 16), 32);
        assert_eq!(snap_coord(40, 16), 48);
        assert_eq!(snap_coord(47, 0), 47);
        assert_eq!(snap_coord(-10, 16), -16);
    }
}
