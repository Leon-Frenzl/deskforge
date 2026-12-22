use crate::win_desktop::{MonitorRect, get_wallpaper_for_monitor};
use image::imageops::FilterType;
use image::{GenericImageView, GrayImage, ImageFormat, Luma, Rgba, RgbaImage};
use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;
use serde::Serialize;
use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const BIREFNET_MODEL_URL: &str =
    "https://huggingface.co/onnx-community/BiRefNet_lite-ONNX/resolve/main/onnx/model.onnx";
const BIREFNET_MODEL_FILE: &str = "birefnet-lite.onnx";
const MODEL_INPUT_SIZE: u32 = 1024;

#[derive(Debug, Serialize)]
pub struct DepthMaskSnapshot {
    pub mask_url: String,
    pub source: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub type DepthMaskStore = Arc<Mutex<std::collections::HashMap<String, Vec<u8>>>>;

struct CachedWallpaper {
    path: PathBuf,
    mtime: Option<SystemTime>,
    screen_w: u32,
    screen_h: u32,
    image: RgbaImage,
}

struct CachedSaliency {
    wp_key: String,
    screen_w: u32,
    screen_h: u32,
    /// Full-resolution 0..=255 Guided-Filter-refined alpha matte from BiRefNet_lite
    alpha_map: GrayImage,
    /// Full-resolution foreground-decontaminated RGB image (strips background halo from hair edges)
    decontaminated_fg: RgbaImage,
}

struct CachedMask {
    key: String,
    screen_w: u32,
    screen_h: u32,
    image: RgbaImage,
}

pub struct DepthService {
    models_dir: PathBuf,
    cache_dir: PathBuf,
    wp_cache: Option<CachedWallpaper>,
    ai_saliency_cache: Option<CachedSaliency>,
    mask_cache: Option<CachedMask>,
    onnx_env: Option<Environment>,
}

pub type SharedDepthService = Arc<Mutex<DepthService>>;

impl DepthService {
    pub fn new(app_root: &Path) -> Self {
        Self {
            models_dir: app_root.join("models"),
            cache_dir: app_root.join("cache"),
            wp_cache: None,
            ai_saliency_cache: None,
            mask_cache: None,
            onnx_env: None,
        }
    }

    /// Drops uncompressed full-monitor RGBA bitmaps (~60-70 MB) once the user is done
    /// adjusting the depth clock; subsequent requests reload fast from the PNG disk cache.
    pub fn release_in_memory_caches(&mut self) {
        self.wp_cache = None;
        self.ai_saliency_cache = None;
        self.mask_cache = None;
        crate::win_desktop::trim_working_set();
    }

    fn disk_cache_paths(&self, wp_key: &str, sw: u32, sh: u32) -> (PathBuf, PathBuf) {
        let mut h = DefaultHasher::new();
        "depth_v1".hash(&mut h);
        wp_key.hash(&mut h);
        sw.hash(&mut h);
        sh.hash(&mut h);
        let tag = format!("depth_v1_{:016x}", h.finish());
        (
            self.cache_dir.join(format!("{}.alpha.png", tag)),
            self.cache_dir.join(format!("{}.fg.png", tag)),
        )
    }

    fn load_saliency_disk_cache(
        &self,
        wp_key: &str,
        sw: u32,
        sh: u32,
    ) -> Option<(RgbaImage, GrayImage)> {
        let (alpha_path, fg_path) = self.disk_cache_paths(wp_key, sw, sh);
        if !alpha_path.is_file() || !fg_path.is_file() {
            return None;
        }
        let alpha = image::open(&alpha_path).ok()?.to_luma8();
        let fg = image::open(&fg_path).ok()?.to_rgba8();
        if alpha.dimensions() != (sw, sh) || fg.dimensions() != (sw, sh) {
            return None;
        }
        Some((fg, alpha))
    }

    fn save_saliency_disk_cache(
        &self,
        wp_key: &str,
        sw: u32,
        sh: u32,
        fg: &RgbaImage,
        alpha: &GrayImage,
    ) {
        if std::fs::create_dir_all(&self.cache_dir).is_err() {
            return;
        }
        let (alpha_path, fg_path) = self.disk_cache_paths(wp_key, sw, sh);
        let alpha_tmp = alpha_path.with_extension("png.part");
        let fg_tmp = fg_path.with_extension("png.part");
        if alpha.save_with_format(&alpha_tmp, ImageFormat::Png).is_ok()
            && fg.save_with_format(&fg_tmp, ImageFormat::Png).is_ok()
        {
            let _ = std::fs::rename(&alpha_tmp, &alpha_path);
            let _ = std::fs::rename(&fg_tmp, &fg_path);
        } else {
            let _ = std::fs::remove_file(&alpha_tmp);
            let _ = std::fs::remove_file(&fg_tmp);
        }
        // Prune old cache pairs beyond 4 most recent wallpapers
        if let Ok(entries) = std::fs::read_dir(&self.cache_dir) {
            let mut alphas: Vec<(SystemTime, PathBuf)> = entries
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    let name = p.file_name()?.to_str()?;
                    if name.starts_with("depth_v1_") && name.ends_with(".alpha.png") {
                        let mtime = e.metadata().ok()?.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                        Some((mtime, p))
                    } else {
                        None
                    }
                })
                .collect();
            if alphas.len() > 12 {
                alphas.sort_by(|a, b| b.0.cmp(&a.0));
                for (_, old_alpha) in alphas.into_iter().skip(12) {
                    let old_fg = old_alpha
                        .to_string_lossy()
                        .replace(".alpha.png", ".fg.png");
                    let _ = std::fs::remove_file(&old_alpha);
                    let _ = std::fs::remove_file(&old_fg);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_mask_crop_png(
        &mut self,
        widget_dir: &Path,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        monitor: &MonitorRect,
        mode: &str,
        sensitivity: u32,
    ) -> Result<(Vec<u8>, String, u32, u32), String> {
        let sw = monitor.width.max(1);
        let sh = monitor.height.max(1);
        // Convert virtual desktop coordinates into monitor-local pixel coordinates
        let local_x = x - monitor.x;
        let local_y = y - monitor.y;
        let custom_path = widget_dir.join("foreground.png");

        let (full_mask, source) = if custom_path.is_file() {
            let mtime = std::fs::metadata(&custom_path)
                .ok()
                .and_then(|m| m.modified().ok());
            let key = format!("custom:{}:{:?}", custom_path.display(), mtime);
            let needs = self
                .mask_cache
                .as_ref()
                .map(|c| c.key != key || c.screen_w != sw || c.screen_h != sh)
                .unwrap_or(true);
            if needs {
                let img = image::ImageReader::open(&custom_path)
                    .map_err(|e| format!("foreground.png error: {}", e))?
                    .with_guessed_format()
                    .map_err(|e| e.to_string())?
                    .decode()
                    .map_err(|e| format!("foreground.png decode error: {}", e))?
                    .to_rgba8();
                let fitted = resize_fill(&img, sw, sh);
                self.mask_cache = Some(CachedMask {
                    key,
                    screen_w: sw,
                    screen_h: sh,
                    image: fitted,
                });
            }
            (&self.mask_cache.as_ref().unwrap().image, "custom".to_string())
        } else {
            let wp_path = get_wallpaper_for_monitor(monitor)?;
            let mtime = std::fs::metadata(&wp_path)
                .ok()
                .and_then(|m| m.modified().ok());
            let sens = sensitivity.clamp(10, 90);

            let wp_needs = self
                .wp_cache
                .as_ref()
                .map(|c| {
                    c.path != wp_path || c.mtime != mtime || c.screen_w != sw || c.screen_h != sh
                })
                .unwrap_or(true);

            if wp_needs {
                let dyn_img = image::ImageReader::open(&wp_path)
                    .map_err(|e| format!("Wallpaper konnte nicht geöffnet werden: {}", e))?
                    .with_guessed_format()
                    .map_err(|e| format!("Wallpaper-Format unbekannt: {}", e))?
                    .decode()
                    .map_err(|e| format!("Wallpaper konnte nicht dekodiert werden: {}", e))?;
                let fitted = resize_fill(&dyn_img.to_rgba8(), sw, sh);
                self.wp_cache = Some(CachedWallpaper {
                    path: wp_path.clone(),
                    mtime,
                    screen_w: sw,
                    screen_h: sh,
                    image: fitted,
                });
            }

            let wp_key = crate::profiles::hash_file_content(&wp_path)
                .unwrap_or_else(|| format!("{}:{:?}", wp_path.display(), mtime));
            let use_ai = mode == "ai";
            let mask_key = format!(
                "{}:{}:{}",
                if use_ai { "birefnet" } else { "fast" },
                wp_key,
                sens
            );
            let mask_needs = self
                .mask_cache
                .as_ref()
                .map(|c| c.key != mask_key || c.screen_w != sw || c.screen_h != sh)
                .unwrap_or(true);

            if mask_needs {
                if use_ai {
                    let saliency_needs = self
                        .ai_saliency_cache
                        .as_ref()
                        .map(|c| c.wp_key != wp_key || c.screen_w != sw || c.screen_h != sh)
                        .unwrap_or(true);

                    if saliency_needs {
                        let (decontaminated_fg, clean_alpha) = if let Some(hit) =
                            self.load_saliency_disk_cache(&wp_key, sw, sh)
                        {
                            hit
                        } else {
                            let wp_clone = self.wp_cache.as_ref().unwrap().image.clone();
                            let raw_alpha = self.run_birefnet_inference(&wp_clone, sw, sh)?;
                            let (fg, alpha) =
                                refine_foreground_and_alpha(&wp_clone, &raw_alpha, 8);
                            self.save_saliency_disk_cache(&wp_key, sw, sh, &fg, &alpha);
                            (fg, alpha)
                        };
                        self.ai_saliency_cache = Some(CachedSaliency {
                            wp_key: wp_key.clone(),
                            screen_w: sw,
                            screen_h: sh,
                            alpha_map: clean_alpha,
                            decontaminated_fg,
                        });
                    }

                    let cached = self.ai_saliency_cache.as_ref().unwrap();
                    let composited =
                        compose_alpha_matte(&cached.decontaminated_fg, &cached.alpha_map, sens);
                    self.mask_cache = Some(CachedMask {
                        key: mask_key,
                        screen_w: sw,
                        screen_h: sh,
                        image: composited,
                    });
                } else {
                    let wp_img = &self.wp_cache.as_ref().unwrap().image;
                    let computed = build_fast_foreground_mask(wp_img, sens);
                    self.mask_cache = Some(CachedMask {
                        key: mask_key,
                        screen_w: sw,
                        screen_h: sh,
                        image: computed,
                    });
                }
            }

            (
                &self.mask_cache.as_ref().unwrap().image,
                if use_ai { "ai" } else { "fast" }.to_string(),
            )
        };

        let cw = width.clamp(1, sw);
        let ch = height.clamp(1, sh);
        let mut crop = RgbaImage::from_pixel(cw, ch, Rgba([0, 0, 0, 0]));
        let mw = full_mask.width() as i32;
        let mh = full_mask.height() as i32;

        for dy in 0..ch as i32 {
            let sy = local_y + dy;
            if sy < 0 || sy >= mh {
                continue;
            }
            for dx in 0..cw as i32 {
                let sx = local_x + dx;
                if sx < 0 || sx >= mw {
                    continue;
                }
                let px = *full_mask.get_pixel(sx as u32, sy as u32);
                if px.0[3] > 0 {
                    crop.put_pixel(dx as u32, dy as u32, px);
                }
            }
        }

        let mut png_bytes = Vec::new();
        crop.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .map_err(|e| e.to_string())?;

        Ok((png_bytes, source, cw, ch))
    }

    fn ensure_model_downloaded(&self) -> Result<PathBuf, String> {
        let model_path = self.models_dir.join(BIREFNET_MODEL_FILE);
        if model_path.is_file() {
            if let Ok(meta) = std::fs::metadata(&model_path) {
                if meta.len() > 50 * 1024 * 1024 {
                    return Ok(model_path);
                }
            }
        }

        std::fs::create_dir_all(&self.models_dir).map_err(|e| e.to_string())?;
        println!(
            "[deskforge] Downloading BiRefNet_lite ONNX model (213 MB) to {} ...",
            model_path.display()
        );

        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(600))
            .user_agent("DeskForge/0.1")
            .build()
            .map_err(|e| e.to_string())?;

        let resp = client
            .get(BIREFNET_MODEL_URL)
            .send()
            .map_err(|e| format!("BiRefNet Download fehlgeschlagen: {}", e))?;
        if !resp.status().is_success() {
            return Err(format!("BiRefNet Download HTTP {}", resp.status()));
        }
        let bytes = resp
            .bytes()
            .map_err(|e| format!("BiRefNet konnte nicht gelesen werden: {}", e))?;

        let tmp_path = self.models_dir.join(format!("{}.part", BIREFNET_MODEL_FILE));
        std::fs::write(&tmp_path, &bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp_path, &model_path).map_err(|e| e.to_string())?;
        println!("[deskforge] BiRefNet_lite model ready.");
        Ok(model_path)
    }

    fn run_birefnet_inference(
        &mut self,
        wp: &RgbaImage,
        target_w: u32,
        target_h: u32,
    ) -> Result<GrayImage, String> {
        let model_path = self.ensure_model_downloaded()?;
        if self.onnx_env.is_none() {
            let env = ort::init()
                .with_name("deskforge")
                .build()
                .map_err(|e| format!("ONNX init error: {}", e))?;
            self.onnx_env = Some(env);
        }

        let size = MODEL_INPUT_SIZE as usize;
        // Aspect-preserving letterbox with edge replication into 1024x1024
        let (wp_w, wp_h) = wp.dimensions();
        let scale =
            (MODEL_INPUT_SIZE as f64 / wp_w as f64).min(MODEL_INPUT_SIZE as f64 / wp_h as f64);
        let fit_w = ((wp_w as f64 * scale).round() as u32).clamp(1, MODEL_INPUT_SIZE);
        let fit_h = ((wp_h as f64 * scale).round() as u32).clamp(1, MODEL_INPUT_SIZE);
        let pad_x = (MODEL_INPUT_SIZE - fit_w) / 2;
        let pad_y = (MODEL_INPUT_SIZE - fit_h) / 2;

        let fitted = image::imageops::resize(wp, fit_w, fit_h, FilterType::CatmullRom);
        let mut letterboxed = RgbaImage::new(MODEL_INPUT_SIZE, MODEL_INPUT_SIZE);
        for y in 0..MODEL_INPUT_SIZE {
            let sy = y.saturating_sub(pad_y).min(fit_h - 1);
            for x in 0..MODEL_INPUT_SIZE {
                let sx = x.saturating_sub(pad_x).min(fit_w - 1);
                letterboxed.put_pixel(x, y, *fitted.get_pixel(sx, sy));
            }
        }

        // ImageNet normalization required by BiRefNet_lite: mean=[0.485,0.456,0.406], std=[0.229,0.224,0.225]
        let plane = size * size;
        let mut input = vec![0.0f32; 3 * plane];
        for y in 0..size {
            for x in 0..size {
                let [r, g, b, _] = letterboxed.get_pixel(x as u32, y as u32).0;
                let idx = y * size + x;
                input[idx] = (r as f32 / 255.0 - 0.485) / 0.229;
                input[plane + idx] = (g as f32 / 255.0 - 0.456) / 0.224;
                input[2 * plane + idx] = (b as f32 / 255.0 - 0.406) / 0.225;
            }
        }
        drop(letterboxed);
        drop(fitted);

        // Run ONNX session in a tight scope and drop immediately afterwards to free ~450 MB RAM
        let cropped_mask = {
            let env = self.onnx_env.as_ref().unwrap();
            let threads = std::thread::available_parallelism()
                .map(|n| n.get().min(8))
                .unwrap_or(4);
            let mut session = Session::builder(env)
                .map_err(|e| format!("ONNX Session builder error: {}", e))?
                .with_intra_threads(threads)
                .map_err(|e| format!("ONNX threads error: {}", e))?
                .commit_from_file(&model_path)
                .map_err(|e| format!("ONNX model load error: {}", e))?;

            let input_tensor = Tensor::from_array(([1usize, 3, size, size], input))
                .map_err(|e| format!("ONNX tensor error: {}", e))?;

            let outputs = session
                .run(ort::inputs![input_tensor])
                .map_err(|e| format!("ONNX inference error: {}", e))?;

            let out_idx = outputs.len().saturating_sub(1);
            let (_shape, out_data) = outputs[out_idx]
                .try_extract_tensor::<f32>()
                .map_err(|e| format!("ONNX output extract error: {}", e))?;

            if out_data.len() < plane {
                return Err("Unerwartete BiRefNet-Ausgabegröße".into());
            }

            // Auto-detect logits vs post-sigmoid probabilities
            let mut min_v = f32::INFINITY;
            let mut max_v = f32::NEG_INFINITY;
            for y in pad_y..(pad_y + fit_h) {
                for x in pad_x..(pad_x + fit_w) {
                    let v = out_data[y as usize * size + x as usize];
                    if v < min_v {
                        min_v = v;
                    }
                    if v > max_v {
                        max_v = v;
                    }
                }
            }
            let needs_sigmoid = min_v < -0.05 || max_v > 1.05;

            let mut mask = GrayImage::new(fit_w, fit_h);
            for y in 0..fit_h {
                for x in 0..fit_w {
                    let raw = out_data[(y + pad_y) as usize * size + (x + pad_x) as usize];
                    let prob = if needs_sigmoid {
                        1.0 / (1.0 + (-raw).exp())
                    } else {
                        raw
                    }
                    .clamp(0.0, 1.0);
                    mask.put_pixel(x, y, Luma([(prob * 255.0).round() as u8]));
                }
            }
            mask
        };

        // Immediately return freed ONNX runtime pages to Windows
        crate::win_desktop::trim_working_set();

        let upscaled = image::imageops::resize(
            &cropped_mask,
            target_w,
            target_h,
            FilterType::CatmullRom,
        );

        // Edge-preserving Guided Filter on full monitor resolution
        Ok(guided_filter_refine(wp, &upscaled, 6, 0.0008))
    }
}

/// Fast Foreground Color Decontamination + Background-Aware Halo Suppression:
/// 1. Estimates local pure foreground `F` from confident foreground pixels (`alpha^3`)
///    and local pure background `B` from confident background pixels (`(1-alpha)^3`).
/// 2. Suppresses residual alpha on semi-transparent halo pixels whose color matches `B`
///    (erases the gray glow between hair strands while keeping real hair strands razor-sharp).
/// 3. Replaces mixed edge RGB with clean `F` so dark hair over bright clock digits has zero gray fringe.
fn refine_foreground_and_alpha(
    wp: &RgbaImage,
    alpha_map: &GrayImage,
    radius: usize,
) -> (RgbaImage, GrayImage) {
    let (w_u32, h_u32) = wp.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    let n = w * h;
    if n == 0 {
        return (wp.clone(), alpha_map.clone());
    }

    let mut fg_w = vec![0.0f32; n];
    let mut fg_r = vec![0.0f32; n];
    let mut fg_g = vec![0.0f32; n];
    let mut fg_b = vec![0.0f32; n];

    let mut bg_w = vec![0.0f32; n];
    let mut bg_r = vec![0.0f32; n];
    let mut bg_g = vec![0.0f32; n];
    let mut bg_b = vec![0.0f32; n];

    for y in 0..h_u32 {
        for x in 0..w_u32 {
            let idx = y as usize * w + x as usize;
            let a = alpha_map.get_pixel(x, y).0[0] as f32 / 255.0;
            let [r, g, b, _] = wp.get_pixel(x, y).0;

            let wf = a * a * a;
            fg_w[idx] = wf;
            fg_r[idx] = wf * r as f32;
            fg_g[idx] = wf * g as f32;
            fg_b[idx] = wf * b as f32;

            let inv = 1.0 - a;
            let wb = inv * inv * inv;
            bg_w[idx] = wb;
            bg_r[idx] = wb * r as f32;
            bg_g[idx] = wb * g as f32;
            bg_b[idx] = wb * b as f32;
        }
    }

    let s_fw = box_filter(&fg_w, w, h, radius);
    let s_fr = box_filter(&fg_r, w, h, radius);
    let s_fg = box_filter(&fg_g, w, h, radius);
    let s_fb = box_filter(&fg_b, w, h, radius);

    let bg_r_rad = radius + 6;
    let s_bw = box_filter(&bg_w, w, h, bg_r_rad);
    let s_br = box_filter(&bg_r, w, h, bg_r_rad);
    let s_bg = box_filter(&bg_g, w, h, bg_r_rad);
    let s_bb = box_filter(&bg_b, w, h, bg_r_rad);

    let mut out_fg = wp.clone();
    let mut out_alpha = alpha_map.clone();

    for y in 0..h_u32 {
        for x in 0..w_u32 {
            let idx = y as usize * w + x as usize;
            let mut a = alpha_map.get_pixel(x, y).0[0] as f32 / 255.0;
            if a <= 0.01 || a >= 0.97 {
                continue;
            }

            let [orig_r, orig_g, orig_b, _] = wp.get_pixel(x, y).0;

            // Suppress semi-transparent halo pixels that are actually background color `B`
            if a < 0.78 && s_bw[idx] > 1e-4 {
                let br = s_br[idx] / s_bw[idx];
                let bg = s_bg[idx] / s_bw[idx];
                let bb = s_bb[idx] / s_bw[idx];
                let dr = orig_r as f32 - br;
                let dg = orig_g as f32 - bg;
                let db = orig_b as f32 - bb;
                let dist_bg = (dr * dr * 0.30 + dg * dg * 0.59 + db * db * 0.11).sqrt();

                // Pixels within ~14 intensity units of local background are halo/glow, not hair
                if dist_bg < 16.0 {
                    let keep = ((dist_bg - 5.0) / 11.0).clamp(0.0, 1.0);
                    a *= keep * keep;
                }
            }

            out_alpha.put_pixel(x, y, Luma([(a * 255.0).round() as u8]));

            // Decontaminate RGB toward clean estimated foreground `F`
            if a > 0.02 && s_fw[idx] > 1e-4 {
                let fr = (s_fr[idx] / s_fw[idx]).clamp(0.0, 255.0);
                let fg = (s_fg[idx] / s_fw[idx]).clamp(0.0, 255.0);
                let fb = (s_fb[idx] / s_fw[idx]).clamp(0.0, 255.0);
                let blend = (1.0 - a).powf(0.7);
                let r = (orig_r as f32 * (1.0 - blend) + fr * blend).round() as u8;
                let g = (orig_g as f32 * (1.0 - blend) + fg * blend).round() as u8;
                let b = (orig_b as f32 * (1.0 - blend) + fb * blend).round() as u8;
                out_fg.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
    }

    (out_fg, out_alpha)
}

/// Composes the decontaminated foreground with a clean Black-Point / White-Point alpha curve
/// so low-alpha background mist drops cleanly to 0 while real hair/object edges stay crisp.
fn compose_alpha_matte(fg: &RgbaImage, alpha_map: &GrayImage, sensitivity: u32) -> RgbaImage {
    let (w, h) = fg.dimensions();
    // sens 50 -> black_pt = 0.16, white_pt = 0.88 (clean zero-glow matte)
    // Higher sens lowers black_pt slightly to keep finer wisps; lower sens tightens further
    let t = (sensitivity.clamp(10, 90) as f32 - 50.0) / 40.0; // -1.0 .. +1.0
    let black_pt = (0.16 - t * 0.10).clamp(0.05, 0.35);
    let white_pt = (0.88 - t * 0.08).clamp(0.72, 0.96);
    let span = (white_pt - black_pt).max(0.1);

    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let a_raw = alpha_map.get_pixel(x, y).0[0] as f32 / 255.0;
            if a_raw <= black_pt {
                out.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            } else if a_raw >= white_pt {
                let [r, g, b, _] = fg.get_pixel(x, y).0;
                out.put_pixel(x, y, Rgba([r, g, b, 255]));
            } else {
                let norm = ((a_raw - black_pt) / span).clamp(0.0, 1.0);
                let smooth = norm * norm * (3.0 - 2.0 * norm);
                let alpha = (smooth * 255.0).round() as u8;
                let [r, g, b, _] = fg.get_pixel(x, y).0;
                out.put_pixel(x, y, Rgba([r, g, b, alpha]));
            }
        }
    }
    out
}

/// Fast O(N) Box Filter using separable horizontal + vertical running sums.
fn box_filter(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut tmp = vec![0.0f32; w * h];
    let mut dst = vec![0.0f32; w * h];

    for y in 0..h {
        let row = y * w;
        let mut sum = 0.0f32;
        let init_end = r.min(w - 1);
        for x in 0..=init_end {
            sum += src[row + x];
        }
        for x in 0..w {
            let left = x.saturating_sub(r);
            let right = (x + r).min(w - 1);
            let count = (right - left + 1) as f32;
            tmp[row + x] = sum / count;

            if x + r + 1 < w {
                sum += src[row + x + r + 1];
            }
            if x >= r {
                sum -= src[row + x - r];
            }
        }
    }

    for x in 0..w {
        let mut sum = 0.0f32;
        let init_end = r.min(h - 1);
        for y in 0..=init_end {
            sum += tmp[y * w + x];
        }
        for y in 0..h {
            let top = y.saturating_sub(r);
            let bot = (y + r).min(h - 1);
            let count = (bot - top + 1) as f32;
            dst[y * w + x] = sum / count;

            if y + r + 1 < h {
                sum += tmp[(y + r + 1) * w + x];
            }
            if y >= r {
                sum -= tmp[(y - r) * w + x];
            }
        }
    }

    dst
}

/// Guided Image Filter (He, Sun, Tang) that transfers crisp edges from the full-res wallpaper
/// onto the upscaled CNN alpha matte.
fn guided_filter_refine(
    guide_rgba: &RgbaImage,
    mask: &GrayImage,
    radius: usize,
    eps: f32,
) -> GrayImage {
    let (w_u32, h_u32) = mask.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    let n = w * h;
    if n == 0 {
        return mask.clone();
    }

    let mut guide = vec![0.0f32; n];
    let mut p = vec![0.0f32; n];
    for y in 0..h_u32 {
        for x in 0..w_u32 {
            let idx = y as usize * w + x as usize;
            let [r, g, b, _] = guide_rgba.get_pixel(x, y).0;
            guide[idx] = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
            p[idx] = mask.get_pixel(x, y).0[0] as f32 / 255.0;
        }
    }

    let mean_i = box_filter(&guide, w, h, radius);
    let mean_p = box_filter(&p, w, h, radius);

    let mut ii = vec![0.0f32; n];
    let mut ip = vec![0.0f32; n];
    for i in 0..n {
        ii[i] = guide[i] * guide[i];
        ip[i] = guide[i] * p[i];
    }
    let corr_i = box_filter(&ii, w, h, radius);
    let corr_ip = box_filter(&ip, w, h, radius);

    let mut a = vec![0.0f32; n];
    let mut b = vec![0.0f32; n];
    for i in 0..n {
        let var_i = (corr_i[i] - mean_i[i] * mean_i[i]).max(0.0);
        let cov_ip = corr_ip[i] - mean_i[i] * mean_p[i];
        a[i] = cov_ip / (var_i + eps);
        b[i] = mean_p[i] - a[i] * mean_i[i];
    }

    let mean_a = box_filter(&a, w, h, radius);
    let mean_b = box_filter(&b, w, h, radius);

    let mut out = GrayImage::new(w_u32, h_u32);
    for y in 0..h_u32 {
        for x in 0..w_u32 {
            let idx = y as usize * w + x as usize;
            let q = (mean_a[idx] * guide[idx] + mean_b[idx]).clamp(0.0, 1.0);
            out.put_pixel(x, y, Luma([(q * 255.0).round() as u8]));
        }
    }
    out
}

/// Fast fallback: edge-aware sky/background flood-fill from the top border at full resolution.
fn build_fast_foreground_mask(wp: &RgbaImage, sensitivity: u32) -> RgbaImage {
    let (w, h) = wp.dimensions();
    let total = (w * h) as usize;

    let inv = (100 - sensitivity.clamp(5, 95)) as f32 / 100.0;
    let step_thresh = 5.0 + inv * 24.0;
    let seed_thresh = 22.0 + inv * 92.0;

    let mut is_bg = vec![false; total];
    let mut seed_rgb = vec![[0u8; 3]; total];
    let mut queue = VecDeque::<(u32, u32)>::new();

    for sx in 0..w {
        for sy in 0..2.min(h) {
            let idx = (sy * w + sx) as usize;
            let p = wp.get_pixel(sx, sy).0;
            is_bg[idx] = true;
            seed_rgb[idx] = [p[0], p[1], p[2]];
            queue.push_back((sx, sy));
        }
    }

    let color_dist = |a: [u8; 3], b: [u8; 3]| -> f32 {
        let dr = a[0] as f32 - b[0] as f32;
        let dg = a[1] as f32 - b[1] as f32;
        let db = a[2] as f32 - b[2] as f32;
        (dr * dr * 0.30 + dg * dg * 0.59 + db * db * 0.11).sqrt()
    };

    let dirs: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    while let Some((cx, cy)) = queue.pop_front() {
        let c_idx = (cy * w + cx) as usize;
        let cp = wp.get_pixel(cx, cy).0;
        let c_rgb = [cp[0], cp[1], cp[2]];
        let origin_rgb = seed_rgb[c_idx];

        for (dx, dy) in dirs {
            let nx = cx as i32 + dx;
            let ny = cy as i32 + dy;
            if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                continue;
            }
            let (ux, uy) = (nx as u32, ny as u32);
            let n_idx = (uy * w + ux) as usize;
            if is_bg[n_idx] {
                continue;
            }
            let np = wp.get_pixel(ux, uy).0;
            let n_rgb = [np[0], np[1], np[2]];

            if color_dist(c_rgb, n_rgb) <= step_thresh
                && color_dist(origin_rgb, n_rgb) <= seed_thresh
            {
                is_bg[n_idx] = true;
                seed_rgb[n_idx] = origin_rgb;
                queue.push_back((ux, uy));
            }
        }
    }

    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            if !is_bg[idx] {
                let p = wp.get_pixel(x, y).0;
                out.put_pixel(x, y, Rgba([p[0], p[1], p[2], 255]));
            } else {
                let mut fg_neighbors = 0u32;
                for (dx, dy) in dirs {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx >= 0
                        && ny >= 0
                        && nx < w as i32
                        && ny < h as i32
                        && !is_bg[(ny as u32 * w + nx as u32) as usize]
                    {
                        fg_neighbors += 1;
                    }
                }
                if fg_neighbors > 0 {
                    let p = wp.get_pixel(x, y).0;
                    let alpha = (fg_neighbors * 45).min(140) as u8;
                    out.put_pixel(x, y, Rgba([p[0], p[1], p[2], alpha]));
                } else {
                    out.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                }
            }
        }
    }
    out
}

fn resize_fill(src: &RgbaImage, target_w: u32, target_h: u32) -> RgbaImage {
    let (sw, sh) = src.dimensions();
    if sw == target_w && sh == target_h {
        return src.clone();
    }
    let scale = (target_w as f64 / sw as f64).max(target_h as f64 / sh as f64);
    let new_w = ((sw as f64 * scale).round() as u32).max(target_w);
    let new_h = ((sh as f64 * scale).round() as u32).max(target_h);
    let resized = image::imageops::resize(src, new_w, new_h, FilterType::Triangle);
    let ox = (new_w - target_w) / 2;
    let oy = (new_h - target_h) / 2;
    resized.view(ox, oy, target_w, target_h).to_image()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guided_filter_sharpens_soft_mask_to_guide_edge() {
        let mut guide = RgbaImage::new(32, 32);
        let mut soft_mask = GrayImage::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                let g = if x < 16 { 20 } else { 200 };
                guide.put_pixel(x, y, Rgba([g, g, g, 255]));
                let m = if x < 14 {
                    255
                } else if x < 19 {
                    180
                } else {
                    0
                };
                soft_mask.put_pixel(x, y, Luma([m]));
            }
        }
        let refined = guided_filter_refine(&guide, &soft_mask, 4, 0.0015);
        let left_val = refined.get_pixel(15, 16).0[0];
        let right_val = refined.get_pixel(17, 16).0[0];
        assert!(
            left_val > right_val + 80,
            "expected sharp edge drop: left={left_val}, right={right_val}"
        );
    }

    #[test]
    fn foreground_decontamination_strips_gray_halo() {
        // Dark foreground (10) on left, gray background (140) on right:
        // x=16 is a real mixed hair edge (75, alpha=128), x=17 is background halo (140, alpha=90)
        let mut wp = RgbaImage::new(32, 32);
        let mut alpha = GrayImage::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                if x < 16 {
                    wp.put_pixel(x, y, Rgba([10, 10, 10, 255]));
                    alpha.put_pixel(x, y, Luma([255]));
                } else if x == 16 {
                    wp.put_pixel(x, y, Rgba([75, 75, 75, 255]));
                    alpha.put_pixel(x, y, Luma([128]));
                } else if x == 17 {
                    wp.put_pixel(x, y, Rgba([140, 140, 140, 255]));
                    alpha.put_pixel(x, y, Luma([90]));
                } else {
                    wp.put_pixel(x, y, Rgba([140, 140, 140, 255]));
                    alpha.put_pixel(x, y, Luma([0]));
                }
            }
        }
        let (clean_fg, clean_alpha) = refine_foreground_and_alpha(&wp, &alpha, 5);
        // Real hair edge at x=16 is decontaminated toward foreground (10)
        assert!(clean_fg.get_pixel(16, 16).0[0] < 45);
        // Pure background halo at x=17 is suppressed to alpha == 0
        assert_eq!(clean_alpha.get_pixel(17, 16).0[0], 0);
    }
}
