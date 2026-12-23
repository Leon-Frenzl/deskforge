use crate::app_sync;
use crate::config::{AppConfig, discover_widgets};
use crate::win_desktop;
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024; // 2 MB rotation threshold
const MAX_EXPORT_LOG_BYTES: usize = 256 * 1024; // Last 256 KB in diagnostic export

static LOG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static LOG_ROOT: OnceLock<PathBuf> = OnceLock::new();

fn lock_log() -> &'static Mutex<()> {
    LOG_LOCK.get_or_init(|| Mutex::new(()))
}

/// Formats the current UTC timestamp as RFC 3339 with milliseconds (`YYYY-MM-DDTHH:MM:SS.sssZ`)
/// without external crate dependencies.
pub fn utc_rfc3339_now() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let total_secs = dur.as_secs() as i64;
    let millis = dur.subsec_millis();
    let days = total_secs.div_euclid(86_400);
    let rem = total_secs.rem_euclid(86_400);
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;

    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        year, m, d, hour, minute, second, millis
    )
}

/// Escapes string values for canonical ordered `logfmt` with CWE-117 log-injection protection.
// [SECURITY-HYPOTHESIS] CWE-117 (Improper Output Neutralization for Logs):
// Unescaped newlines, carriage returns, or control characters in panic payloads or error strings
// could forge fake log entries or corrupt single-line logfmt parsers.
// [SECURITY-VERIFIED] Escapes `"`, `\`, `\n`, `\r`, `\t`, and all control chars `< 0x20` / `0x7F`.
pub fn escape_logfmt_str(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7F => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

fn format_attr_val(val: &str) -> String {
    if !val.is_empty()
        && val
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'/' | b':'))
    {
        val.to_string()
    } else {
        format!("\"{}\"", escape_logfmt_str(val))
    }
}

/// Builds a canonical single-line ordered `logfmt` entry:
/// `ts=<RFC3339_UTC> lvl=<LEVEL> code=<CODE> trace=<TRACE> src=<SRC> msg="<TEXT>" [k=v ...]`
pub fn format_logfmt_line(
    lvl: &str,
    code: &str,
    trace: &str,
    src: &str,
    msg: &str,
    attrs: &[(&str, &str)],
) -> String {
    let mut line = format!(
        "ts={} lvl={} code={} trace={} src={} msg=\"{}\"",
        utc_rfc3339_now(),
        lvl,
        code,
        trace,
        src,
        escape_logfmt_str(msg),
    );
    for (k, v) in attrs {
        line.push(' ');
        line.push_str(k);
        line.push('=');
        line.push_str(&format_attr_val(v));
    }
    line.push('\n');
    line
}

fn write_log_line_at(log_path: &Path, line: &str, max_bytes: u64) {
    let _guard = lock_log().lock();
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(log_path)
        && meta.len() >= max_bytes {
            let rotated = log_path.with_extension("log.1");
            let _ = fs::remove_file(&rotated);
            let _ = fs::rename(log_path, &rotated);
        }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = file.write_all(line.as_bytes());
        let _ = file.flush();
    }
}

pub fn log_file_path(app_root: &Path) -> PathBuf {
    app_root.join("logs").join("deskforge.log")
}

pub fn log_event(lvl: &str, code: &str, src: &str, msg: &str, attrs: &[(&str, &str)]) {
    let Some(root) = LOG_ROOT.get() else {
        return;
    };
    let line = format_logfmt_line(lvl, code, "none", src, msg, attrs);
    write_log_line_at(&log_file_path(root), &line, MAX_LOG_BYTES);
}

/// Initializes structured file logging and installs a global panic hook that records
/// crashes to `<app_root>/logs/deskforge.log` before terminating.
pub fn init_logging_and_panic_hook(app_root: PathBuf) {
    let _ = LOG_ROOT.set(app_root.clone());
    let ver = env!("CARGO_PKG_VERSION");
    log_event(
        "INFO",
        "APP_START",
        "core.main",
        "DeskForge started",
        &[("version", ver), ("os", std::env::consts::OS), ("arch", std::env::consts::ARCH)],
    );

    let prev = std::panic::take_hook();
    let panic_root = app_root;
    std::panic::set_hook(Box::new(move |info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        let line = format_logfmt_line(
            "FATAL",
            "ERR_UNHANDLED_PANIC",
            "none",
            "core.panic",
            "Unhandled application panic",
            &[("location", &loc), ("detail", &payload)],
        );
        write_log_line_at(&log_file_path(&panic_root), &line, MAX_LOG_BYTES);
        prev(info);
    }));
}

/// Exports a privacy-safe diagnostic archive (`exports/deskforge-diag.zip`) containing
/// version, monitor geometry, sync adapter states, widget metadata (never `data.json`),
/// and the tail of `logs/deskforge.log`.
// [SECURITY-HYPOTHESIS] CWE-200 (Exposure of Sensitive Information):
// Diagnostic archives shared on public GitHub issues could leak user widget storage (`data.json`),
// environment variables, or local tokens if raw config/widget directories were bundled.
// [SECURITY-VERIFIED] Constructs an explicit allowlisted JSON report from non-sensitive metadata
// only; never reads `data.json`, environment variables, or clipboard content.
pub fn export_diagnostics_bundle(
    app_root: &Path,
    widgets_root: &Path,
    cfg: &AppConfig,
) -> Result<PathBuf, String> {
    let exports_dir = app_root.join("exports");
    fs::create_dir_all(&exports_dir).map_err(|e| e.to_string())?;
    let out_path = exports_dir.join("deskforge-diag.zip");

    let monitors: Vec<serde_json::Value> = win_desktop::list_monitors()
        .into_iter()
        .map(|m| {
            json!({
                "index": m.index,
                "width": m.width,
                "height": m.height,
                "x": m.x,
                "y": m.y,
                "is_primary": m.is_primary,
            })
        })
        .collect();

    let widgets: Vec<serde_json::Value> = discover_widgets(widgets_root)
        .into_iter()
        .map(|(_, m)| {
            json!({
                "id": m.id,
                "enabled": m.enabled,
                "scale": m.scale,
                "width": m.width,
                "height": m.height,
                "monitor": m.monitor,
                "permissions": {
                    "system_stats": m.permissions.system_stats,
                    "http": m.permissions.http,
                    "storage": m.permissions.storage,
                    "shell_count": m.permissions.shell.len(),
                }
            })
        })
        .collect();

    let adapters = app_sync::adapter_statuses(app_root, &cfg.sync);
    let report = json!({
        "generated_at": utc_rfc3339_now(),
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "config": {
            "theme": cfg.theme,
            "grid_snap": cfg.grid_snap,
            "hide_taskbar": cfg.hide_taskbar,
            "font_family": cfg.font_family,
            "osd_enabled": cfg.osd_enabled,
            "window_opacity_enabled": cfg.window_opacity_enabled,
            "auto_wallpaper_profiles": cfg.auto_wallpaper_profiles,
            "lock_outside_edit": cfg.lock_outside_edit,
        },
        "monitors": monitors,
        "widgets": widgets,
        "sync_adapters": adapters,
    });
    let report_json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;

    let tmp_zip = exports_dir.join("deskforge-diag.zip.tmp");
    let file = fs::File::create(&tmp_zip).map_err(|e| e.to_string())?;
    let mut zw = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zw.start_file("system-report.json", opts)
        .map_err(|e| e.to_string())?;
    zw.write_all(report_json.as_bytes())
        .map_err(|e| e.to_string())?;

    let log_path = log_file_path(app_root);
    if let Ok(raw) = fs::read(&log_path) {
        let slice = if raw.len() > MAX_EXPORT_LOG_BYTES {
            &raw[raw.len() - MAX_EXPORT_LOG_BYTES..]
        } else {
            &raw[..]
        };
        zw.start_file("deskforge.log", opts)
            .map_err(|e| e.to_string())?;
        zw.write_all(slice).map_err(|e| e.to_string())?;
    }

    zw.finish().map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&out_path);
    fs::rename(&tmp_zip, &out_path).map_err(|e| e.to_string())?;
    log_event(
        "INFO",
        "DIAG_EXPORT_OK",
        "core.diagnostics",
        "Exported diagnostic bundle",
        &[],
    );
    Ok(out_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{WidgetManifest, WidgetPermissions, save_widget_manifest};

    #[test]
    fn logfmt_escapes_control_chars_and_preserves_canonical_order() {
        let line = format_logfmt_line(
            "ERROR",
            "ERR_TEST",
            "none",
            "core.test",
            "Line1\nLine2 \"quoted\" \x07",
            &[("port", "47321"), ("note", "a=b c")],
        );
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1);
        assert!(line.contains("lvl=ERROR code=ERR_TEST trace=none src=core.test msg=\"Line1\\nLine2 \\\"quoted\\\" \\x07\""));
        assert!(line.contains("port=47321"));
        assert!(line.contains("note=\"a=b c\""));
    }

    #[test]
    fn rotates_log_file_when_exceeding_max_bytes() {
        let tmp = std::env::temp_dir().join(format!("df-log-rot-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let lp = tmp.join("deskforge.log");
        write_log_line_at(&lp, &"a".repeat(200), 128);
        write_log_line_at(&lp, "second-line\n", 128);
        assert!(lp.with_extension("log.1").is_file());
        assert_eq!(fs::read_to_string(&lp).unwrap(), "second-line\n");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn diagnostics_bundle_excludes_data_json_and_contains_report() {
        let tmp = std::env::temp_dir().join(format!("df-diag-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let wdir = tmp.join("widgets").join("demo-widget");
        fs::create_dir_all(&wdir).unwrap();
        let m = WidgetManifest {
            id: "demo-widget".into(),
            name: "Demo".into(),
            x: 0,
            y: 0,
            width: 200,
            height: 100,
            scale: 1.0,
            enabled: true,
            locked: false,
            monitor: Some(0),
            permissions: WidgetPermissions::default(),
        };
        save_widget_manifest(&wdir, &m).unwrap();
        fs::write(wdir.join("index.html"), "<html></html>").unwrap();
        fs::write(wdir.join("data.json"), "{\"secret_note\":\"TOP_SECRET_PII\"}").unwrap();
        write_log_line_at(&log_file_path(&tmp), "ts=2026-01-01T00:00:00.000Z lvl=INFO code=TEST trace=none src=t msg=\"ok\"\n", MAX_LOG_BYTES);

        let cfg = AppConfig::default();
        let zip_path = export_diagnostics_bundle(&tmp, &tmp.join("widgets"), &cfg).unwrap();
        assert!(zip_path.is_file());

        let f = fs::File::open(&zip_path).unwrap();
        let mut archive = zip::ZipArchive::new(f).unwrap();
        let mut names = Vec::new();
        for i in 0..archive.len() {
            let mut e = archive.by_index(i).unwrap();
            names.push(e.name().unwrap().into_owned());
            let mut content = String::new();
            std::io::Read::read_to_string(&mut e, &mut content).unwrap();
            assert!(!content.contains("TOP_SECRET_PII"));
        }
        assert!(names.contains(&"system-report.json".to_string()));
        assert!(names.contains(&"deskforge.log".to_string()));
        assert!(!names.iter().any(|n| n.contains("data.json")));

        let _ = fs::remove_dir_all(&tmp);
    }
}
