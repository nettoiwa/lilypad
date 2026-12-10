use crate::{document::Picture, markdown};
use image::{DynamicImage, ImageFormat, ImageReader, RgbaImage};
use std::{
    collections::HashMap, fs, io::{self, Cursor, Write as _},
    path::Path, sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique() -> String {
    let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    format!("{time:x}-{:x}-{:x}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed))
}

pub fn clipboard() -> Option<DynamicImage> {
    let data = arboard::Clipboard::new().ok()?.get_image().ok()?;
    let width = u32::try_from(data.width).ok()?;
    let height = u32::try_from(data.height).ok()?;
    RgbaImage::from_raw(width, height, data.bytes.into_owned()).map(DynamicImage::ImageRgba8)
}

pub fn load(path: &Path) -> image::ImageResult<DynamicImage> {
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    reader.limits(limits);
    reader.decode()
}

pub fn picture_image(picture: &Picture, document: Option<&Path>, pending: &HashMap<String, Vec<u8>>) -> Option<DynamicImage> {
    pending.get(&picture.path).and_then(|bytes| image::load_from_memory(bytes).ok())
        .or_else(|| {
            let source = picture.local_path(document?.parent()?)?;
            load(&source).ok()
        })
}

pub fn store(image: DynamicImage, alt: String, document: Option<&Path>,
             pending: &mut HashMap<String, Vec<u8>>) -> Result<Picture, String> {
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).map_err(|error| error.to_string())?;
    let path = format!("_assets/image-{}.png", unique());
    let bytes = png.into_inner();
    if let Some(base) = document.and_then(Path::parent) {
        store_file(&base.join(&path), &bytes).map_err(|error| error.to_string())?;
    } else {
        pending.insert(path.clone(), bytes);
    }
    Ok(Picture { alt, path, width: None, title: None })
}

fn store_file(path: &Path, image: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => {
            if let Err(error) = file.write_all(image) {
                drop(file);
                let _ = fs::remove_file(path);
                return Err(error);
            }
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && fs::read(path)? == image => {}
        Err(error) => return Err(error),
    }
    Ok(())
}

pub fn save(path: &Path, text: &str, old: Option<&Path>, pending: &HashMap<String, Vec<u8>>) -> io::Result<()> {
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let old_base = old.and_then(Path::parent);
    for (name, data) in pending {
        // Keep images available to the native undo history after the first Save As.
        store_file(&base.join(name), data)?;
    }
    if let Some(old_base) = old_base.filter(|old_base| *old_base != base) {
        let source_folder = old_base.join("_assets");
        if source_folder.is_dir() {
            for entry in source_folder.read_dir()? {
                let entry = entry?;
                if entry.file_type()?.is_file() && entry.file_name().to_string_lossy().starts_with("image-") {
                    store_file(&base.join("_assets").join(entry.file_name()), &fs::read(entry.path())?)?;
                }
            }
        }
        for line in text.lines() {
            for (index, _) in line.match_indices("![") {
                if let Some((alt, target, _)) = markdown::reference(&line[index + 1..]) {
                    let picture = markdown::picture(alt, target);
                    let relative = Path::new(&picture.path);
                    if !relative.is_absolute() && relative.components().all(|c| {
                        matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir)
                    }) && let Some(source) = picture.local_path(old_base).filter(|path| path.is_file()) {
                        let relative = source.strip_prefix(old_base).unwrap_or(relative);
                        store_file(&base.join(relative), &fs::read(&source)?)?;
                    }
                }
            }
        }
    }
    let temp = base.join(format!(".lilypad-{}.tmp", unique()));
    let result = (|| {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() { let _ = fs::remove_file(&temp); }
    result
}
