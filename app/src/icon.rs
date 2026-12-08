//! OpenDerive's app icon: a sleepy frosted-white blob in a mortarboard on an ice-blue tile.
//! The master is `assets/icon/OpenDerive.svg` (drawn by `design/icon/make.py`); the 1024 px
//! render `assets/icon.png` is built into the program and resized for every other size.

const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

pub fn rgba(size: u32) -> Vec<u8> {
    match image::load_from_memory(ICON_PNG) {
        Ok(img) => img.resize_exact(size, size, image::imageops::FilterType::Lanczos3).to_rgba8().into_raw(),
        Err(_) => vec![0; (size * size * 4) as usize],
    }
}

pub fn icon_data(size: u32) -> eframe::egui::IconData {
    eframe::egui::IconData { rgba: rgba(size), width: size, height: size }
}

pub fn save_png(path: &std::path::Path, size: u32) -> Result<(), String> {
    let img = image::RgbaImage::from_raw(size, size, rgba(size)).ok_or("bad icon buffer")?;
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    img.save(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_icon_decodes_at_every_size() {
        for s in [16, 32, 256, 1024] {
            let px = super::rgba(s);
            assert_eq!(px.len(), (s * s * 4) as usize);
            assert!(px.iter().skip(3).step_by(4).any(|&a| a > 0), "icon at {s}px is empty");
        }
    }
}
