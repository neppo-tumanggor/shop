//! Gambar murni: pemeriksaan, pemrosesan ulang, dan aturan lampiran (SPEC-011 R6, R7).
//!
//! Byte masuk, byte keluar: tanpa berkas, jaringan, atau basis data. Tipe ditentukan dari isi
//! (bukan nama berkas atau `Content-Type`), dimensi dibaca dari header sebelum mendekode, dan
//! keluaran selalu hasil sandi ulang sehingga seluruh metadata hilang.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits,
};
use shared_kernel::ImageId;
use unicode_normalization::UnicodeNormalization;

use super::product::PathError;

/// Ukuran berkas unggahan maksimum (byte).
pub const MAX_UPLOAD_BYTES: usize = 5 * 1024 * 1024;
/// Sisi terpanjang masukan maksimum (piksel).
pub const MAX_INPUT_SIDE: u32 = 4000;
/// Jumlah piksel masukan maksimum.
pub const MAX_INPUT_PIXELS: u64 = 12_000_000;
/// Sisi terpanjang keluaran maksimum (piksel).
pub const MAX_OUTPUT_SIDE: u32 = 2000;
/// Kualitas JPEG keluaran.
pub const JPEG_QUALITY: u8 = 85;
/// Jumlah gambar maksimum per produk.
pub const MAX_IMAGES: usize = 10;
/// Panjang maksimum teks alternatif (titik kode).
pub const ALT_MAX: usize = 125;
/// Batas alokasi pendekode (byte), sabuk kedua selain batas dimensi.
const MAX_ALLOC: u64 = 256 * 1024 * 1024;

/// Tipe gambar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageType {
    /// JPEG.
    Jpeg,
    /// PNG.
    Png,
    /// `WebP` (hanya masukan; keluaran selalu JPEG atau PNG).
    Webp,
}

impl ImageType {
    /// Nilai `Content-Type`.
    #[must_use]
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
        }
    }

    /// Ekstensi berkas tanpa titik.
    #[must_use]
    pub const fn ext(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
        }
    }

    /// Dari nilai `Content-Type` tersimpan.
    #[must_use]
    pub fn from_content_type(text: &str) -> Option<Self> {
        match text {
            "image/jpeg" => Some(Self::Jpeg),
            "image/png" => Some(Self::Png),
            "image/webp" => Some(Self::Webp),
            _ => None,
        }
    }

    fn format(self) -> ImageFormat {
        match self {
            Self::Jpeg => ImageFormat::Jpeg,
            Self::Png => ImageFormat::Png,
            Self::Webp => ImageFormat::WebP,
        }
    }
}

/// Alasan gambar ditolak; semuanya berakhir sebagai `IMAGE_INVALID` (422).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ImageError {
    /// Bukan JPEG, PNG, atau `WebP` menurut isi berkas.
    #[error("tipe gambar tidak didukung")]
    Unsupported,
    /// Rusak, terpotong, atau tidak dapat didekode.
    #[error("gambar rusak")]
    Corrupt,
    /// Melebihi 4.000 piksel per sisi atau 12 juta piksel.
    #[error("dimensi gambar melebihi batas")]
    TooLarge,
}

/// Hasil pemeriksaan header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageInfo {
    /// Tipe menurut isi.
    pub kind: ImageType,
    /// Lebar (piksel).
    pub width: u32,
    /// Tinggi (piksel).
    pub height: u32,
    /// Punya kanal transparansi.
    pub has_alpha: bool,
}

/// Hasil pemrosesan ulang, siap disimpan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessedImage {
    /// Byte gambar (JPEG atau PNG, tanpa metadata).
    pub bytes: Vec<u8>,
    /// Lebar akhir.
    pub width: u32,
    /// Tinggi akhir.
    pub height: u32,
    /// Tipe keluaran (`Jpeg` atau `Png`).
    pub kind: ImageType,
}

/// Menentukan tipe dari byte awal (tanda tangan berkas).
fn sniff(bytes: &[u8]) -> Option<ImageType> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(ImageType::Jpeg)
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(ImageType::Png)
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(ImageType::Webp)
    } else {
        None
    }
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_INPUT_SIDE);
    limits.max_image_height = Some(MAX_INPUT_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    limits
}

/// Memeriksa tipe dan dimensi dari header tanpa mendekode piksel (Requirement 6.1 sampai 6.3).
///
/// # Errors
///
/// [`ImageError::Unsupported`] bila bukan JPEG, PNG, atau `WebP`; [`ImageError::Corrupt`] bila
/// header rusak; [`ImageError::TooLarge`] bila lebih dari 4.000 piksel per sisi atau 12 juta piksel.
pub fn inspect_image(bytes: &[u8]) -> Result<ImageInfo, ImageError> {
    let kind = sniff(bytes).ok_or(ImageError::Unsupported)?;
    let decoder = ImageReader::with_format(Cursor::new(bytes), kind.format())
        .into_decoder()
        .map_err(|_| ImageError::Corrupt)?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 {
        return Err(ImageError::Corrupt);
    }
    if width > MAX_INPUT_SIDE
        || height > MAX_INPUT_SIDE
        || u64::from(width) * u64::from(height) > MAX_INPUT_PIXELS
    {
        return Err(ImageError::TooLarge);
    }
    Ok(ImageInfo {
        kind,
        width,
        height,
        has_alpha: decoder.color_type().has_alpha(),
    })
}

/// Mendekode, menerapkan orientasi EXIF, mengecilkan sisi terpanjang ke paling banyak 2.000 piksel
/// (tanpa membesarkan), lalu menyandikan ulang: JPEG kualitas 85 bila tanpa transparansi, PNG bila
/// ada. Seluruh metadata (EXIF, GPS, profil warna, komentar) hilang (Requirement 6.4, 6.5).
///
/// # Errors
///
/// Sama dengan [`inspect_image`]; [`ImageError::Corrupt`] juga bila piksel tidak dapat didekode.
pub fn process_image(bytes: &[u8]) -> Result<ProcessedImage, ImageError> {
    let info = inspect_image(bytes)?;
    let mut decoder = ImageReader::with_format(Cursor::new(bytes), info.kind.format())
        .into_decoder()
        .map_err(|_| ImageError::Corrupt)?;
    decoder
        .set_limits(limits())
        .map_err(|_| ImageError::TooLarge)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|_| ImageError::Corrupt)?;
    picture.apply_orientation(orientation);
    if picture.width().max(picture.height()) > MAX_OUTPUT_SIDE {
        picture = picture.resize(MAX_OUTPUT_SIDE, MAX_OUTPUT_SIDE, FilterType::Lanczos3);
    }
    let (width, height) = (picture.width(), picture.height());
    let mut out = Vec::new();
    let kind = if info.has_alpha {
        let rgba = picture.to_rgba8();
        PngEncoder::new(&mut out)
            .write_image(rgba.as_raw(), width, height, ExtendedColorType::Rgba8)
            .map_err(|_| ImageError::Corrupt)?;
        ImageType::Png
    } else {
        let rgb = picture.to_rgb8();
        JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
            .write_image(rgb.as_raw(), width, height, ExtendedColorType::Rgb8)
            .map_err(|_| ImageError::Corrupt)?;
        ImageType::Jpeg
    };
    Ok(ProcessedImage {
        bytes: out,
        width,
        height,
        kind,
    })
}

/// Gambar yang sudah diunggah tetapi belum dilampirkan ke produk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StagedImage {
    /// Id gambar.
    pub id: ImageId,
    /// Tipe tersimpan.
    pub kind: ImageType,
    /// Lebar.
    pub width: u32,
    /// Tinggi.
    pub height: u32,
}

/// Gambar yang terlampir ke produk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductImage {
    /// Id gambar.
    pub id: ImageId,
    /// Teks alternatif.
    pub alt: Option<String>,
    /// Urutan `0..n`; 0 adalah gambar utama.
    pub position: i32,
    /// Lebar.
    pub width: u32,
    /// Tinggi.
    pub height: u32,
    /// Tipe tersimpan.
    pub kind: ImageType,
}

/// Referensi gambar dalam permintaan: id dan teks alternatif opsional.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRef {
    /// Id gambar (`Staged_Image` atau gambar produk ini).
    pub id: ImageId,
    /// Teks alternatif.
    pub alt: Option<String>,
}

/// Memangkas, menormalkan NFC, dan memeriksa teks alternatif; kosong menjadi `None`.
///
/// # Errors
///
/// Kode `TOO_LONG` (lebih dari 125 titik kode) atau `INVALID_CHARS` (karakter kontrol).
pub fn normalize_alt(raw: &str) -> Result<Option<String>, &'static str> {
    let text: String = raw.trim().nfc().collect();
    if text.chars().count() > ALT_MAX {
        Err("TOO_LONG")
    } else if text.chars().any(char::is_control) {
        Err("INVALID_CHARS")
    } else {
        Ok((!text.is_empty()).then_some(text))
    }
}

/// Menyusun daftar gambar akhir dari `refs` (Requirement 7.1 sampai 7.4): paling banyak 10, tanpa
/// id ganda, tiap id harus `Staged_Image` (`staged`) atau sudah terlampir ke produk ini (`own`) dan
/// bukan milik produk lain (`elsewhere`); `position` diisi 0, 1, 2, … menurut urutan daftar.
///
/// # Errors
///
/// Semua [`PathError`] pada kolom `images` atau `images[i].id` / `images[i].alt`.
#[allow(clippy::implicit_hasher)] // Himpunan kecil; API sederhana lebih berharga.
pub fn plan_images(
    refs: &[ImageRef],
    own: &[ProductImage],
    staged: &HashMap<ImageId, StagedImage>,
    elsewhere: &HashSet<ImageId>,
) -> Result<Vec<ProductImage>, Vec<PathError>> {
    let mut errors = Vec::new();
    if refs.len() > MAX_IMAGES {
        errors.push(PathError::new("images", "TOO_MANY"));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(refs.len());
    for (index, image_ref) in refs.iter().enumerate() {
        let alt = match image_ref.alt.as_deref().map(normalize_alt).transpose() {
            Ok(alt) => alt.flatten(),
            Err(code) => {
                errors.push(PathError::new(format!("images[{index}].alt"), code));
                None
            }
        };
        if !seen.insert(image_ref.id) {
            errors.push(PathError::new(format!("images[{index}].id"), "DUPLICATE"));
            continue;
        }
        let owned = own.iter().find(|image| image.id == image_ref.id);
        let (width, height, kind) = if let Some(image) = owned {
            (image.width, image.height, image.kind)
        } else if elsewhere.contains(&image_ref.id) {
            errors.push(PathError::new(format!("images[{index}].id"), "TAKEN"));
            continue;
        } else if let Some(image) = staged.get(&image_ref.id) {
            (image.width, image.height, image.kind)
        } else {
            errors.push(PathError::new(format!("images[{index}].id"), "NOT_FOUND"));
            continue;
        };
        out.push(ProductImage {
            id: image_ref.id,
            alt,
            position: i32::try_from(index).unwrap_or(i32::MAX),
            width,
            height,
            kind,
        });
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}
