//! Safe custom-pet import and image normalization.

use crate::settings::{pets_dir, CustomPet, STATE_KEYS};
use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_PET_DIMENSION: u32 = 256;
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

pub fn is_safe_pet_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

pub fn allow_upload_mime(mime: &str) -> bool {
    matches!(
        mime,
        "image/png" | "image/jpeg" | "image/webp" | "image/gif"
    )
}

pub fn decode_data_base64(input: &str) -> Result<Vec<u8>> {
    let payload = input
        .split_once(',')
        .map(|(_, payload)| payload)
        .unwrap_or(input)
        .trim();
    let bytes = BASE64
        .decode(payload)
        .map_err(|_| anyhow!("图片数据不是有效的 Base64"))?;
    if bytes.is_empty() {
        bail!("图片为空");
    }
    if bytes.len() > MAX_UPLOAD_BYTES {
        bail!("图片不能超过 10MB");
    }
    Ok(bytes)
}

fn new_pet_id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let mut hash = now ^ ((seq as u128) << 17) ^ (std::process::id() as u128);
    hash ^= hash >> 33;
    hash = hash.wrapping_mul(0xff51afd7ed558ccd);
    hash ^= hash >> 33;
    format!("pet-{:012x}", hash & 0xffff_ffff_ffff)
}

fn clean_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "我的宠物".to_string();
    }
    trimmed.chars().take(40).collect()
}

fn is_background_pixel(image: &RgbaImage, x: u32, y: u32, reference: [i32; 3]) -> bool {
    let pixel = image.get_pixel(x, y);
    let dr = pixel[0] as i32 - reference[0];
    let dg = pixel[1] as i32 - reference[1];
    let db = pixel[2] as i32 - reference[2];
    dr * dr + dg * dg + db * db <= 42 * 42
}

/// Remove a contiguous solid-colored region connected to the image border.
pub fn remove_solid_background(image: &mut RgbaImage) {
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return;
    }
    let mut samples = Vec::new();
    for (x, y) in [
        (0, 0),
        (width.saturating_sub(1), 0),
        (0, height.saturating_sub(1)),
        (width.saturating_sub(1), height.saturating_sub(1)),
    ] {
        let pixel = image.get_pixel(x, y).0;
        if pixel[3] > 16 {
            samples.push([pixel[0] as i32, pixel[1] as i32, pixel[2] as i32]);
        }
    }
    if samples.is_empty() {
        return;
    }
    let reference = [
        samples.iter().map(|p| p[0]).sum::<i32>() / samples.len() as i32,
        samples.iter().map(|p| p[1]).sum::<i32>() / samples.len() as i32,
        samples.iter().map(|p| p[2]).sum::<i32>() / samples.len() as i32,
    ];

    let mut visited = vec![false; (width * height) as usize];
    let mut queue: VecDeque<(u32, u32)> = VecDeque::new();
    for x in 0..width {
        for y in [0, height - 1] {
            let index = (y * width + x) as usize;
            if !visited[index] && is_background_pixel(image, x, y, reference) {
                visited[index] = true;
                queue.push_back((x, y));
            }
        }
    }
    for y in 0..height {
        for x in [0, width - 1] {
            let index = (y * width + x) as usize;
            if !visited[index] && is_background_pixel(image, x, y, reference) {
                visited[index] = true;
                queue.push_back((x, y));
            }
        }
    }
    while let Some((x, y)) = queue.pop_front() {
        image.get_pixel_mut(x, y).0[3] = 0;
        let mut neighbors = Vec::with_capacity(4);
        if x > 0 {
            neighbors.push((x - 1, y));
        }
        if x + 1 < width {
            neighbors.push((x + 1, y));
        }
        if y > 0 {
            neighbors.push((x, y - 1));
        }
        if y + 1 < height {
            neighbors.push((x, y + 1));
        }
        for (nx, ny) in neighbors {
            let index = (ny * width + nx) as usize;
            if !visited[index] && is_background_pixel(image, nx, ny, reference) {
                visited[index] = true;
                queue.push_back((nx, ny));
            }
        }
    }
}

pub fn trim_transparent(image: &RgbaImage) -> Result<RgbaImage> {
    let (width, height) = image.dimensions();
    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut found = false;
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel[3] > 0 {
            found = true;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    if !found {
        bail!("图片是空的，没有可见像素");
    }
    Ok(imageops_crop(image, min_x, min_y, max_x - min_x + 1, max_y - min_y + 1))
}

fn imageops_crop(image: &RgbaImage, x: u32, y: u32, width: u32, height: u32) -> RgbaImage {
    image::imageops::crop_imm(image, x, y, width, height).to_image()
}

fn fit_within(image: RgbaImage, max_dimension: u32) -> RgbaImage {
    let (width, height) = image.dimensions();
    if width <= max_dimension && height <= max_dimension {
        return image;
    }
    let scale = (max_dimension as f64 / width.max(height) as f64).min(1.0);
    let target_width = ((width as f64 * scale).round() as u32).clamp(1, max_dimension);
    let target_height = ((height as f64 * scale).round() as u32).clamp(1, max_dimension);
    image::imageops::resize(&image, target_width, target_height, FilterType::Lanczos3)
}

fn encode_png(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(image.clone())
        .write_to(&mut cursor, ImageFormat::Png)
        .context("PNG 编码失败")?;
    Ok(cursor.into_inner())
}

fn prepare_raster(bytes: &[u8], remove_background: bool) -> Result<Vec<u8>> {
    let decoded = image::load_from_memory(bytes).map_err(|_| anyhow!("无法读取图片，请上传 PNG、JPG 或 WebP"))?;
    let mut rgba = decoded.to_rgba8();
    if remove_background {
        remove_solid_background(&mut rgba);
    }
    let trimmed = trim_transparent(&rgba)?;
    let resized = fit_within(trimmed, MAX_PET_DIMENSION);
    encode_png(&resized)
}

/// Normalize an upload and return the persisted pet. GIFs are stored byte-for-byte.
pub fn import_pet(
    data_dir: &Path,
    data_base64: &str,
    _file_name: &str,
    name: &str,
    remove_bg: bool,
) -> Result<(CustomPet, Vec<u8>)> {
    let input = decode_data_base64(data_base64)?;
    let format = image::guess_format(&input).map_err(|_| anyhow!("无法识别图片格式"))?;
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif
    ) {
        bail!("仅支持 PNG、JPG、WebP 和 GIF 图片");
    }
    let (output, ext) = if format == ImageFormat::Gif {
        (input, "gif")
    } else {
        (prepare_raster(&input, remove_bg)?, "png")
    };
    let id = new_pet_id();
    let mut pet = CustomPet::new(id.clone(), clean_name(name), ext);
    for state in STATE_KEYS {
        pet.anims
            .insert(state.to_string(), crate::settings::default_anim(state).to_string());
    }
    let dir = pets_dir(data_dir);
    fs::create_dir_all(&dir).with_context(|| format!("无法创建宠物目录 {}", dir.display()))?;
    let path = dir.join(format!("{id}.{ext}"));
    fs::write(&path, &output).with_context(|| format!("无法保存宠物图片 {}", path.display()))?;
    Ok((pet, output))
}

pub fn pet_file_path(data_dir: &Path, id: &str, ext: &str) -> Result<std::path::PathBuf> {
    if !is_safe_pet_id(id) {
        bail!("无效的宠物 id");
    }
    let ext = if ext == "gif" { "gif" } else { "png" };
    Ok(pets_dir(data_dir).join(format!("{id}.{ext}")))
}

pub fn delete_pet_files(data_dir: &Path, id: &str) -> Result<()> {
    if !is_safe_pet_id(id) {
        bail!("无效的宠物 id");
    }
    for ext in ["png", "gif"] {
        let path = pet_file_path(data_dir, id, ext)?;
        if path.exists() {
            fs::remove_file(&path)
                .with_context(|| format!("无法删除宠物图片 {}", path.display()))?;
        }
    }
    Ok(())
}

pub fn image_data_url(data_dir: &Path, id: &str, ext: &str) -> Result<String> {
    let path = pet_file_path(data_dir, id, ext)?;
    let bytes = fs::read(&path).with_context(|| format!("无法读取宠物图片 {}", path.display()))?;
    let mime = if ext == "gif" { "image/gif" } else { "image/png" };
    Ok(format!("data:{mime};base64,{}", BASE64.encode(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let n = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("vibe-pet-pets-test-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_image(width: u32, height: u32) -> RgbaImage {
        let mut image = RgbaImage::new(width, height);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            let subject = x >= width / 4 && x < width * 3 / 4 && y >= height / 4 && y < height * 3 / 4;
            *pixel = if subject {
                Rgba([20, 130, 240, 255])
            } else {
                Rgba([255, 255, 255, 255])
            };
        }
        image
    }

    fn encode(image: &RgbaImage, format: ImageFormat) -> Vec<u8> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(image.clone()).write_to(&mut cursor, format).unwrap();
        cursor.into_inner()
    }

    #[test]
    fn safe_ids_are_strict() {
        assert!(is_safe_pet_id("pet-19b2c3d4e5f"));
        assert!(is_safe_pet_id("A_1"));
        assert!(!is_safe_pet_id(""));
        assert!(!is_safe_pet_id("../etc/passwd"));
        assert!(!is_safe_pet_id("a/b"));
        assert!(!is_safe_pet_id("a.b"));
        assert!(!is_safe_pet_id(&"a".repeat(65)));
    }

    #[test]
    fn supported_upload_mimes_are_exact() {
        for mime in ["image/png", "image/jpeg", "image/webp", "image/gif"] {
            assert!(allow_upload_mime(mime));
        }
        assert!(!allow_upload_mime("image/svg+xml"));
        assert!(!allow_upload_mime("text/plain"));
    }

    #[test]
    fn base64_accepts_data_urls_and_rejects_garbage() {
        let encoded = BASE64.encode(b"hello");
        assert_eq!(decode_data_base64(&encoded).unwrap(), b"hello");
        assert_eq!(
            decode_data_base64(&format!("data:image/png;base64,{encoded}")).unwrap(),
            b"hello"
        );
        assert!(decode_data_base64("not base64!!").is_err());
        assert!(decode_data_base64("").is_err());
    }

    #[test]
    fn oversized_payload_is_rejected_before_decode() {
        let huge = "A".repeat((MAX_UPLOAD_BYTES / 3 + 2) * 4);
        assert!(decode_data_base64(&huge).is_err());
    }

    #[test]
    fn solid_background_flood_fills_from_edges() {
        let mut image = sample_image(20, 20);
        remove_solid_background(&mut image);
        assert_eq!(image.get_pixel(0, 0).0[3], 0);
        assert_eq!(image.get_pixel(19, 19).0[3], 0);
        assert_eq!(image.get_pixel(10, 10).0[3], 255);
    }

    #[test]
    fn enclosed_background_is_not_removed() {
        let mut image = RgbaImage::from_pixel(9, 9, Rgba([255, 0, 0, 255]));
        for x in 2..7 {
            for y in 2..7 {
                *image.get_pixel_mut(x, y) = Rgba([255, 255, 255, 255]);
            }
        }
        remove_solid_background(&mut image);
        assert_eq!(image.get_pixel(4, 4).0[3], 255);
        assert_eq!(image.get_pixel(0, 0).0[3], 0);
    }

    #[test]
    fn trim_finds_the_visible_bounds() {
        let mut image = RgbaImage::new(10, 10);
        for x in 2..6 {
            for y in 3..8 {
                *image.get_pixel_mut(x, y) = Rgba([20, 30, 40, 255]);
            }
        }
        let out = trim_transparent(&image).unwrap();
        assert_eq!(out.dimensions(), (4, 5));
    }

    #[test]
    fn trim_rejects_fully_transparent_images() {
        let image = RgbaImage::new(4, 4);
        assert!(trim_transparent(&image).is_err());
    }

    #[test]
    fn oversized_images_fit_within_256_without_upscaling() {
        let large = sample_image(600, 300);
        let out = fit_within(large, 256);
        assert_eq!(out.dimensions(), (256, 128));
        let tiny = sample_image(20, 20);
        assert_eq!(fit_within(tiny, 256).dimensions(), (20, 20));
    }

    #[test]
    fn png_import_removes_background_trims_and_resizes() {
        let dir = temp_dir();
        let encoded = BASE64.encode(encode(&sample_image(80, 80), ImageFormat::Png));
        let (pet, bytes) = import_pet(&dir, &encoded, "x.png", "  团子  ", true).unwrap();
        assert_eq!(pet.name, "团子");
        assert_eq!(pet.ext, "png");
        assert_eq!(pet.speed, 1.0);
        assert_eq!(pet.anims.len(), STATE_KEYS.len());
        assert!(pet.id.starts_with("pet-"));
        let image = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (40, 40));
        assert_eq!(image.get_pixel(0, 0).0[3], 255);
        assert!(dir.join("pets").join(format!("{}.png", pet.id)).exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn import_without_background_removal_keeps_opaque_background() {
        let dir = temp_dir();
        let encoded = BASE64.encode(encode(&sample_image(20, 20), ImageFormat::Png));
        let (_, bytes) = import_pet(&dir, &encoded, "x.png", "", false).unwrap();
        let image = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (20, 20));
        assert_eq!(image.get_pixel(0, 0).0[3], 255);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn jpeg_and_webp_import_as_png() {
        for format in [ImageFormat::Jpeg, ImageFormat::WebP] {
            let dir = temp_dir();
            let mut image = sample_image(32, 32);
            if format == ImageFormat::Jpeg {
                for pixel in image.pixels_mut() {
                    pixel[3] = 255;
                }
            }
            let bytes = encode(&image, format);
            let encoded = BASE64.encode(bytes);
            let (pet, _) = import_pet(&dir, &encoded, "x", "pet", false).unwrap();
            assert_eq!(pet.ext, "png");
            fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn gif_is_stored_byte_for_byte_as_gif() {
        let dir = temp_dir();
        let gif = BASE64.decode("R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7").unwrap();
        let encoded = BASE64.encode(&gif);
        let (pet, output) = import_pet(&dir, &encoded, "x.gif", "动图", true).unwrap();
        assert_eq!(pet.ext, "gif");
        assert_eq!(output, gif);
        let stored = fs::read(pet_file_path(&dir, &pet.id, "gif").unwrap()).unwrap();
        assert_eq!(stored, gif);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unsupported_or_corrupt_data_is_rejected() {
        let dir = temp_dir();
        assert!(import_pet(&dir, &BASE64.encode(b"not an image"), "x.txt", "x", false).is_err());
        let dir2 = temp_dir();
        let bmp = b"BM\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00";
        assert!(import_pet(&dir2, &BASE64.encode(bmp), "x.bmp", "x", false).is_err());
        fs::remove_dir_all(&dir).unwrap();
        fs::remove_dir_all(&dir2).unwrap();
    }

    #[test]
    fn pet_ids_are_unique_and_well_formed() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..1000 {
            let id = new_pet_id();
            assert!(is_safe_pet_id(&id));
            assert_eq!(id.len(), 16);
            assert!(seen.insert(id));
        }
    }

    #[test]
    fn delete_removes_both_file_variants() {
        let dir = temp_dir();
        fs::create_dir_all(pets_dir(&dir)).unwrap();
        fs::write(pet_file_path(&dir, "pet-a", "png").unwrap(), b"png").unwrap();
        fs::write(pet_file_path(&dir, "pet-a", "gif").unwrap(), b"gif").unwrap();
        delete_pet_files(&dir, "pet-a").unwrap();
        assert!(!pet_file_path(&dir, "pet-a", "png").unwrap().exists());
        assert!(!pet_file_path(&dir, "pet-a", "gif").unwrap().exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn deleting_an_unsafe_id_does_nothing() {
        let dir = temp_dir();
        assert!(delete_pet_files(&dir, "../settings").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn data_url_uses_gif_mime_only_for_gifs() {
        let dir = temp_dir();
        fs::create_dir_all(pets_dir(&dir)).unwrap();
        fs::write(pet_file_path(&dir, "pet-a", "gif").unwrap(), b"GIF").unwrap();
        fs::write(pet_file_path(&dir, "pet-a", "png").unwrap(), b"PNG").unwrap();
        assert!(image_data_url(&dir, "pet-a", "gif").unwrap().starts_with("data:image/gif;base64,"));
        assert!(image_data_url(&dir, "pet-a", "png").unwrap().starts_with("data:image/png;base64,"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
