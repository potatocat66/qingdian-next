//! 屏幕找图：8 倍金字塔粗筛 + 局部精修 + 多尺度（1.0 / 0.95 / 1.05）。
//!
//! 纯算法，不依赖平台；输入为 RGBA 像素缓冲。

#[derive(Debug, Clone)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    /// RGBA，行优先，长度 = width * height * 4。
    pub data: Vec<u8>,
}

impl Image {
    pub fn from_rgba(width: usize, height: usize, data: Vec<u8>) -> Self {
        assert_eq!(data.len(), width * height * 4, "RGBA 缓冲尺寸不匹配");
        Self { width, height, data }
    }

    #[inline]
    fn rgb(&self, x: usize, y: usize) -> [u8; 3] {
        let index = (y * self.width + x) * 4;
        [self.data[index], self.data[index + 1], self.data[index + 2]]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MatchResult {
    pub x: i32,
    pub y: i32,
    pub score: f64,
}

const PYRAMID: usize = 8;
const REFINE_RADIUS: i32 = 16;
const SCALES: [f64; 3] = [1.0, 0.95, 1.05];

/// 在屏幕（可指定区域）里查找模板，返回最佳匹配。
pub fn find_image(
    screen: &Image,
    region: Option<(i32, i32, i32, i32)>,
    template: &Image,
    threshold: f64,
) -> Option<MatchResult> {
    let (rx, ry, rw, rh) = region.unwrap_or((0, 0, screen.width as i32, screen.height as i32));
    if rw <= 0 || rh <= 0 {
        return None;
    }
    let x0 = rx.max(0) as usize;
    let y0 = ry.max(0) as usize;
    let x1 = (rx + rw).min(screen.width as i32).max(0) as usize;
    let y1 = (ry + rh).min(screen.height as i32).max(0) as usize;
    if x1 - x0 < template.width || y1 - y0 < template.height {
        return None;
    }

    let mut best: Option<MatchResult> = None;
    for scale in SCALES {
        let scaled = resize_nearest(template, scale);
        if scaled.width > x1 - x0 || scaled.height > y1 - y0 {
            continue;
        }
        if let Some(found) = search_with_pyramid(screen, x0, y0, x1, y1, &scaled) {
            let improved = match best {
                Some(current) => found.score > current.score,
                None => true,
            };
            if improved {
                best = Some(found);
            }
            if found.score >= 0.995 {
                break; // 1:1 完美命中后不再尝试其它尺度
            }
        }
    }

    let found = best?;
    if found.score >= threshold {
        Some(found)
    } else {
        None
    }
}

fn search_with_pyramid(
    screen: &Image,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    template: &Image,
) -> Option<MatchResult> {
    // 粗筛：双方缩小 8 倍
    let region = crop(screen, x0, y0, x1 - x0, y1 - y0);
    let small_screen = downscale(&region, PYRAMID);
    let small_template = downscale(template, PYRAMID);

    let mut coarse: Option<(usize, usize, f64)> = None;
    if small_template.width > 0
        && small_template.height > 0
        && small_screen.width >= small_template.width
        && small_screen.height >= small_template.height
    {
        let max_x = small_screen.width - small_template.width;
        let max_y = small_screen.height - small_template.height;
        let step = ((small_template.width * small_template.height) / 4000).max(1);
        for y in (0..=max_y).step_by(step) {
            for x in (0..=max_x).step_by(step) {
                let score = similarity(&small_screen, &small_template, x, y, 2);
                if coarse.map(|c| score > c.2).unwrap_or(true) {
                    coarse = Some((x, y, score));
                }
            }
        }
    }

    // 精修：在粗筛位置附近做全分辨率搜索
    let base_x = coarse.map(|c| (c.0 * PYRAMID) as i32).unwrap_or(0);
    let base_y = coarse.map(|c| (c.1 * PYRAMID) as i32).unwrap_or(0);
    let max_x = (x1 - x0 - template.width) as i32;
    let max_y = (y1 - y0 - template.height) as i32;
    let mut best: Option<MatchResult> = None;

    for y in (base_y - REFINE_RADIUS).max(0)..=(base_y + REFINE_RADIUS).min(max_y) {
        for x in (base_x - REFINE_RADIUS).max(0)..=(base_x + REFINE_RADIUS).min(max_x) {
            let score = similarity(&region, template, x as usize, y as usize, 1);
            if best.map(|b| score > b.score).unwrap_or(true) {
                best = Some(MatchResult {
                    x: x0 as i32 + x + template.width as i32 / 2,
                    y: y0 as i32 + y + template.height as i32 / 2,
                    score,
                });
            }
        }
    }
    best
}

/// 归一化相似度：1 - 平均绝对差 / 255。
fn similarity(screen: &Image, template: &Image, x: usize, y: usize, sample: usize) -> f64 {
    let mut total: u64 = 0;
    let mut count: u64 = 0;
    let step = sample.max(1);
    let mut ty = 0;
    while ty < template.height {
        let mut tx = 0;
        while tx < template.width {
            let a = screen.rgb(x + tx, y + ty);
            let b = template.rgb(tx, ty);
            total += (a[0] as i32 - b[0] as i32).unsigned_abs() as u64
                + (a[1] as i32 - b[1] as i32).unsigned_abs() as u64
                + (a[2] as i32 - b[2] as i32).unsigned_abs() as u64;
            count += 3;
            tx += step;
        }
        ty += step;
    }
    1.0 - (total as f64 / count as f64) / 255.0
}

fn crop(image: &Image, x: usize, y: usize, width: usize, height: usize) -> Image {
    let mut data = Vec::with_capacity(width * height * 4);
    for row in 0..height {
        let start = ((y + row) * image.width + x) * 4;
        data.extend_from_slice(&image.data[start..start + width * 4]);
    }
    Image::from_rgba(width, height, data)
}

/// 盒式下采样（factor 倍）。
pub fn downscale(image: &Image, factor: usize) -> Image {
    if factor <= 1 {
        return image.clone();
    }
    let width = image.width / factor;
    let height = image.height / factor;
    if width == 0 || height == 0 {
        return Image::from_rgba(0, 0, Vec::new());
    }
    let mut data = vec![0u8; width * height * 4];
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0u32; 3];
            for by in 0..factor {
                for bx in 0..factor {
                    let pixel = image.rgb(x * factor + bx, y * factor + by);
                    for channel in 0..3 {
                        sum[channel] += pixel[channel] as u32;
                    }
                }
            }
            let count = (factor * factor) as u32;
            let index = (y * width + x) * 4;
            for channel in 0..3 {
                data[index + channel] = (sum[channel] / count) as u8;
            }
            data[index + 3] = 255;
        }
    }
    Image::from_rgba(width, height, data)
}

/// 最近邻缩放（用于多尺度模板）。
pub fn resize_nearest(image: &Image, scale: f64) -> Image {
    if (scale - 1.0).abs() < 1e-9 {
        return image.clone();
    }
    let width = ((image.width as f64 * scale).round() as usize).max(1);
    let height = ((image.height as f64 * scale).round() as usize).max(1);
    let mut data = vec![0u8; width * height * 4];
    for y in 0..height {
        let sy = ((y as f64 / scale) as usize).min(image.height - 1);
        for x in 0..width {
            let sx = ((x as f64 / scale) as usize).min(image.width - 1);
            let src = (sy * image.width + sx) * 4;
            let dst = (y * width + x) * 4;
            data[dst..dst + 4].copy_from_slice(&image.data[src..src + 4]);
        }
    }
    Image::from_rgba(width, height, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: usize, height: usize, rgb: [u8; 3]) -> Image {
        let mut data = Vec::with_capacity(width * height * 4);
        for _ in 0..width * height {
            data.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
        Image::from_rgba(width, height, data)
    }

    fn pattern(width: usize, height: usize) -> Image {
        let mut image = solid(width, height, [20, 20, 20]);
        for y in 0..height {
            for x in 0..width {
                let index = (y * width + x) * 4;
                if (x + y) % 3 == 0 {
                    image.data[index] = 220;
                    image.data[index + 1] = 30;
                    image.data[index + 2] = 30;
                }
            }
        }
        image
    }

    fn paste(screen: &mut Image, template: &Image, x: usize, y: usize) {
        for ty in 0..template.height {
            for tx in 0..template.width {
                let src = (ty * template.width + tx) * 4;
                let dst = ((y + ty) * screen.width + x + tx) * 4;
                screen.data[dst..dst + 4].copy_from_slice(&template.data[src..src + 4]);
            }
        }
    }

    #[test]
    fn finds_embedded_template() {
        let template = pattern(12, 10);
        let mut screen = solid(80, 60, [200, 200, 200]);
        paste(&mut screen, &template, 30, 20);
        let found = find_image(&screen, None, &template, 0.9).expect("应当找到");
        assert_eq!(found.x, 30 + 6);
        assert_eq!(found.y, 20 + 5);
        assert!(found.score > 0.99);
    }

    #[test]
    fn respects_region() {
        let template = pattern(12, 10);
        let mut screen = solid(80, 60, [200, 200, 200]);
        paste(&mut screen, &template, 40, 30);
        assert!(find_image(&screen, Some((0, 0, 30, 30)), &template, 0.9).is_none());
        assert!(find_image(&screen, Some((35, 25, 40, 30)), &template, 0.9).is_some());
    }

    #[test]
    fn reports_no_match() {
        let template = pattern(12, 10);
        let screen = solid(80, 60, [200, 200, 200]);
        assert!(find_image(&screen, None, &template, 0.9).is_none());
    }

    #[test]
    fn downscale_averages() {
        let image = solid(8, 8, [100, 50, 10]);
        let small = downscale(&image, 4);
        assert_eq!((small.width, small.height), (2, 2));
        assert_eq!(small.rgb(0, 0), [100, 50, 10]);
    }

    #[test]
    fn resize_scales_both_ways() {
        let image = pattern(10, 8);
        assert_eq!(resize_nearest(&image, 1.05).width, 11);
        let larger = resize_nearest(&image, 2.0);
        assert_eq!((larger.width, larger.height), (20, 16));
    }
}
