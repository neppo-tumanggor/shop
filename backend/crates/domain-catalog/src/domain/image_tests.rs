//! Uji gambar murni dan aturan lampiran (SPEC-011 TC-130, TC-131 sisi unit; P9, P10, P11).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_possible_truncation
)] // Kode uji.

use std::collections::{HashMap, HashSet};

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::{ExtendedColorType, ImageEncoder, RgbImage, RgbaImage};
use proptest::prelude::*;
use shared_kernel::ImageId;

use super::image::{
    ImageError, ImageRef, ImageType, MAX_IMAGES, ProductImage, StagedImage, inspect_image,
    normalize_alt, plan_images, process_image,
};

fn rgb(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([(x % 251) as u8, (y % 241) as u8, ((x + y) % 239) as u8])
    })
}

fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let image = rgb(width, height);
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 90)
        .write_image(image.as_raw(), width, height, ExtendedColorType::Rgb8)
        .unwrap();
    out
}

fn png_rgba(width: u32, height: u32) -> Vec<u8> {
    let image = RgbaImage::from_fn(width, height, |x, y| {
        image::Rgba([(x % 251) as u8, (y % 241) as u8, 7, 128])
    });
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(image.as_raw(), width, height, ExtendedColorType::Rgba8)
        .unwrap();
    out
}

fn png_rgb(width: u32, height: u32) -> Vec<u8> {
    let image = rgb(width, height);
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(image.as_raw(), width, height, ExtendedColorType::Rgb8)
        .unwrap();
    out
}

fn webp(width: u32, height: u32) -> Vec<u8> {
    let image = rgb(width, height);
    let mut out = Vec::new();
    WebPEncoder::new_lossless(&mut out)
        .write_image(image.as_raw(), width, height, ExtendedColorType::Rgb8)
        .unwrap();
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Menyisipkan satu chunk PNG tepat sesudah IHDR.
fn png_with_chunk(png: &[u8], kind: [u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = Vec::new();
    chunk.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    chunk.extend_from_slice(&body);
    chunk.extend_from_slice(&crc32(&body).to_be_bytes());
    let split = 8 + 25; // tanda tangan + IHDR (4 + 4 + 13 + 4)
    [&png[..split], &chunk, &png[split..]].concat()
}

/// PNG yang hanya berisi tanda tangan dan IHDR dengan dimensi besar (bom dekompresi).
fn png_header_only(width: u32, height: u32) -> Vec<u8> {
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut body = b"IHDR".to_vec();
    body.extend_from_slice(&ihdr);
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    out.extend_from_slice(&13_u32.to_be_bytes());
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
    // Satu chunk IDAT berisi sampah: cukup agar pendekode membaca header dimensi.
    let idat = [b"IDAT".as_slice(), &[0x78, 0x9C, 0x00, 0x00]].concat();
    out.extend_from_slice(&4_u32.to_be_bytes());
    out.extend_from_slice(&idat);
    out.extend_from_slice(&crc32(&idat).to_be_bytes());
    out
}

/// Menyisipkan segmen JPEG sesudah SOI.
fn jpeg_with_segment(jpeg: &[u8], marker: u8, payload: &[u8]) -> Vec<u8> {
    let mut seg = vec![0xFF, marker];
    seg.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    seg.extend_from_slice(payload);
    [&jpeg[..2], &seg, &jpeg[2..]].concat()
}

/// APP1 EXIF dengan satu entri orientasi.
fn exif_orientation(orientation: u16) -> Vec<u8> {
    let mut payload = b"Exif\0\0".to_vec();
    payload.extend_from_slice(&[0x49, 0x49, 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00]);
    payload.extend_from_slice(&[0x01, 0x00]);
    payload.extend_from_slice(&[0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00]);
    payload.extend_from_slice(&orientation.to_le_bytes());
    payload.extend_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    payload
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn no_metadata_markers(bytes: &[u8]) -> bool {
    !(contains(bytes, b"Exif")
        || contains(bytes, b"GPS")
        || contains(bytes, b"ICC_PROFILE")
        || contains(bytes, b"http://ns.adobe.com")
        || contains(bytes, b"tEXt")
        || contains(bytes, b"iTXt")
        || contains(bytes, b"iCCP")
        || contains(bytes, b"RAHASIA"))
}

#[test]
fn types_come_from_content_and_dimensions_from_header() {
    for (bytes, kind, alpha) in [
        (jpeg(40, 30), ImageType::Jpeg, false),
        (png_rgb(40, 30), ImageType::Png, false),
        (png_rgba(40, 30), ImageType::Png, true),
        (webp(40, 30), ImageType::Webp, false),
    ] {
        let info = inspect_image(&bytes).unwrap();
        assert_eq!(
            (info.kind, info.width, info.height, info.has_alpha),
            (kind, 40, 30, alpha)
        );
    }
    assert_eq!(ImageType::Jpeg.content_type(), "image/jpeg");
    assert_eq!(ImageType::Png.ext(), "png");
    assert_eq!(
        ImageType::from_content_type("image/png"),
        Some(ImageType::Png)
    );
    assert_eq!(ImageType::from_content_type("image/gif"), None);
    assert_eq!(ImageType::Webp.ext(), "webp");
    assert_eq!(ImageType::Webp.content_type(), "image/webp");
}

#[test]
fn process_outputs_jpeg_for_opaque_and_png_for_alpha() {
    for (input, kind) in [
        (jpeg(50, 40), ImageType::Jpeg),
        (png_rgb(50, 40), ImageType::Jpeg),
        (webp(50, 40), ImageType::Jpeg),
        (png_rgba(50, 40), ImageType::Png),
    ] {
        let out = process_image(&input).unwrap();
        assert_eq!((out.kind, out.width, out.height), (kind, 50, 40));
        assert_eq!(inspect_image(&out.bytes).unwrap().kind, kind);
    }
}

#[test]
fn large_images_are_shrunk_but_small_ones_never_grow() {
    let out = process_image(&jpeg(3000, 1500)).unwrap();
    assert_eq!((out.width, out.height), (2000, 1000));
    let tall = process_image(&png_rgb(1000, 3000)).unwrap();
    assert_eq!((tall.width, tall.height), (667, 2000));
    let small = process_image(&jpeg(10, 10)).unwrap();
    assert_eq!((small.width, small.height), (10, 10));
    let exact = process_image(&jpeg(2000, 100)).unwrap();
    assert_eq!((exact.width, exact.height), (2000, 100));
    let thin = process_image(&png_rgb(4000, 2)).unwrap();
    assert_eq!((thin.width, thin.height), (2000, 1));
}

#[test]
fn metadata_is_dropped_and_exif_orientation_is_applied() {
    let base = jpeg(60, 30);
    let dirty = jpeg_with_segment(&base, 0xE1, &exif_orientation(6));
    let dirty = jpeg_with_segment(&dirty, 0xFE, b"RAHASIA komentar lokasi GPS");
    let dirty = jpeg_with_segment(&dirty, 0xE2, b"ICC_PROFILE\0\x01\x01fake");
    let dirty = jpeg_with_segment(
        &dirty,
        0xE1,
        b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta GPS/>",
    );
    assert!(contains(&dirty, b"Exif") && contains(&dirty, b"RAHASIA"));
    let out = process_image(&dirty).unwrap();
    assert!(no_metadata_markers(&out.bytes), "metadata masih ada");
    // Orientasi 6 (putar 90 derajat) menukar lebar dan tinggi.
    assert_eq!((out.width, out.height), (30, 60));
    let info = inspect_image(&out.bytes).unwrap();
    assert_eq!((info.width, info.height), (30, 60));
    // Tanpa EXIF, ukuran tetap.
    let plain = process_image(&base).unwrap();
    assert_eq!((plain.width, plain.height), (60, 30));
}

#[test]
fn png_text_and_profile_chunks_are_dropped() {
    let mut png = png_rgb(20, 20);
    png = png_with_chunk(&png, *b"tEXt", b"Comment\0RAHASIA GPS -6.2 106.8");
    png = png_with_chunk(&png, *b"iTXt", b"XML:com.adobe.xmp\0\0\0\0\0<x:xmpmeta/>");
    assert!(contains(&png, b"RAHASIA"));
    let out = process_image(&png).unwrap();
    assert!(no_metadata_markers(&out.bytes));
    let alpha = png_with_chunk(&png_rgba(20, 20), *b"tEXt", b"Author\0RAHASIA");
    let out = process_image(&alpha).unwrap();
    assert_eq!(out.kind, ImageType::Png);
    assert!(no_metadata_markers(&out.bytes));
}

#[test]
fn hostile_corpus_is_rejected_without_panic() {
    let valid = jpeg(32, 32);
    let svg =
        br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#.to_vec();
    let gif = [b"GIF89a".as_slice(), &[1, 0, 1, 0, 0, 0, 0, 0x3B]].concat();
    let php_as_jpg = b"<?php system($_GET['c']); ?>".to_vec();
    let html = b"<html><script>alert(1)</script></html>".to_vec();
    let elf = [0x7F, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0].to_vec();
    let mut truncated = valid.clone();
    truncated.truncate(valid.len() / 2);
    let mut jpeg_header_only = valid.clone();
    jpeg_header_only.truncate(30);
    for (label, bytes, expected) in [
        ("svg", svg, ImageError::Unsupported),
        ("gif", gif, ImageError::Unsupported),
        ("php", php_as_jpg, ImageError::Unsupported),
        ("html", html, ImageError::Unsupported),
        ("elf", elf, ImageError::Unsupported),
        ("kosong", Vec::new(), ImageError::Unsupported),
        ("satu byte", vec![0xFF], ImageError::Unsupported),
        (
            "bom 60000x60000",
            png_header_only(60_000, 60_000),
            ImageError::TooLarge,
        ),
        (
            "4001 lebar",
            png_header_only(4001, 10),
            ImageError::TooLarge,
        ),
        ("12,1 MP", png_header_only(4000, 3026), ImageError::TooLarge),
    ] {
        assert_eq!(inspect_image(&bytes), Err(expected), "{label}");
        assert_eq!(process_image(&bytes).unwrap_err(), expected, "{label}");
    }
    assert!(process_image(&truncated).is_err(), "jpeg terpotong");
    assert!(
        process_image(&jpeg_header_only).is_err(),
        "jpeg tinggal header"
    );
    // Header PNG sah tanpa data piksel.
    assert_eq!(
        process_image(&png_header_only(100, 100)).unwrap_err(),
        ImageError::Corrupt
    );
    // Polyglot: gambar sah dengan data tambahan tetap menghasilkan gambar bersih.
    let polyglot = [valid.clone(), b"<?php echo 1; ?> RAHASIA".to_vec()].concat();
    if let Ok(out) = process_image(&polyglot) {
        assert!(no_metadata_markers(&out.bytes) && !contains(&out.bytes, b"<?php"));
    }
    // Batas tepat diterima: 4000 x 3000 = 12 MP dari header.
    assert!(inspect_image(&png_header_only(4000, 3000)).is_ok());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// P9: gambar sah apa pun keluar bersih, tidak membesar, dan bertipe sesuai transparansi.
    #[test]
    fn p9_valid_images_come_out_clean(
        width in 1_u32..120, height in 1_u32..120,
        kind in 0_u8..4, tail in proptest::collection::vec(any::<u8>(), 0..16),
    ) {
        let input = match kind {
            0 => jpeg_with_segment(&jpeg(width, height), 0xE1, &exif_orientation(1)),
            1 => png_with_chunk(&png_rgb(width, height), *b"tEXt", b"k\0RAHASIA"),
            2 => png_rgba(width, height),
            _ => webp(width, height),
        };
        let _ = tail;
        let out = process_image(&input).unwrap();
        prop_assert!(out.width.max(out.height) <= 2000);
        prop_assert!(out.width <= width.max(height) && out.height <= width.max(height));
        prop_assert!(no_metadata_markers(&out.bytes));
        prop_assert_eq!(out.kind == ImageType::Png, kind == 2);
    }

    /// P10: byte acak tidak pernah menyebabkan panik, dan berkas non-gambar selalu ditolak.
    #[test]
    fn p10_random_bytes_are_rejected_without_panic(bytes in proptest::collection::vec(any::<u8>(), 0..300)) {
        let result = process_image(&bytes);
        prop_assert!(result.is_err());
        prop_assert_eq!(inspect_image(&bytes).is_err(), true);
    }

    /// P10: byte awal gambar sah diikuti sampah tetap tidak panik (Ok atau Err).
    #[test]
    fn p10_mangled_images_never_panic(cut in 0_usize..400, flip in 0_usize..400, kind in 0_u8..3) {
        let mut bytes = match kind { 0 => jpeg(40, 40), 1 => png_rgba(40, 40), _ => webp(40, 40) };
        let at = flip % bytes.len();
        bytes[at] ^= 0xFF;
        bytes.truncate(bytes.len().saturating_sub(cut % bytes.len()));
        let _ = process_image(&bytes);
    }
}

#[test]
fn alt_rules() {
    assert_eq!(
        normalize_alt("  foto depan ").unwrap(),
        Some("foto depan".to_owned())
    );
    assert_eq!(normalize_alt("   ").unwrap(), None);
    assert_eq!(normalize_alt(&"a".repeat(125)).unwrap().unwrap().len(), 125);
    assert_eq!(normalize_alt(&"a".repeat(126)), Err("TOO_LONG"));
    assert_eq!(normalize_alt("a\u{7}b"), Err("INVALID_CHARS"));
    assert_eq!(normalize_alt("a\nb"), Err("INVALID_CHARS"));
}

fn staged(id: ImageId) -> StagedImage {
    StagedImage {
        id,
        kind: ImageType::Jpeg,
        width: 10,
        height: 20,
    }
}

fn refs(ids: &[ImageId]) -> Vec<ImageRef> {
    ids.iter()
        .map(|id| ImageRef { id: *id, alt: None })
        .collect()
}

#[test]
fn plan_images_rules() {
    let ids: Vec<ImageId> = (0..12).map(|_| ImageId::new()).collect();
    let staged_map: HashMap<ImageId, StagedImage> =
        ids.iter().map(|id| (*id, staged(*id))).collect();
    let none = HashSet::new();
    let out = plan_images(&refs(&ids[..3]), &[], &staged_map, &none).unwrap();
    assert_eq!(
        out.iter().map(|i| (i.id, i.position)).collect::<Vec<_>>(),
        [(ids[0], 0), (ids[1], 1), (ids[2], 2)]
    );
    assert_eq!(
        (out[0].width, out[0].height, out[0].kind),
        (10, 20, ImageType::Jpeg)
    );
    assert_eq!(
        plan_images(&[], &[], &staged_map, &none).unwrap(),
        Vec::<ProductImage>::new()
    );
    assert!(plan_images(&refs(&ids[..MAX_IMAGES]), &[], &staged_map, &none).is_ok());
    let errors = plan_images(&refs(&ids[..11]), &[], &staged_map, &none).unwrap_err();
    assert_eq!(
        (errors[0].path.as_str(), errors[0].code),
        ("images", "TOO_MANY")
    );
    let dup = plan_images(&refs(&[ids[0], ids[0]]), &[], &staged_map, &none).unwrap_err();
    assert_eq!(
        (dup[0].path.as_str(), dup[0].code),
        ("images[1].id", "DUPLICATE")
    );
    let ghost = plan_images(&refs(&[ImageId::new()]), &[], &staged_map, &none).unwrap_err();
    assert_eq!(ghost[0].code, "NOT_FOUND");
    let taken: HashSet<ImageId> = [ids[0]].into();
    let elsewhere = plan_images(&refs(&[ids[0]]), &[], &staged_map, &taken).unwrap_err();
    assert_eq!(elsewhere[0].code, "TAKEN");
    // Gambar milik produk sendiri dipertahankan walau tidak lagi Staged.
    let own = [ProductImage {
        id: ids[5],
        alt: Some("lama".into()),
        position: 0,
        width: 7,
        height: 8,
        kind: ImageType::Png,
    }];
    let kept = plan_images(&refs(&[ids[5]]), &own, &HashMap::new(), &none).unwrap();
    assert_eq!(
        (kept[0].width, kept[0].kind, kept[0].alt.clone()),
        (7, ImageType::Png, None)
    );
    let bad_alt = vec![ImageRef {
        id: ids[0],
        alt: Some("a".repeat(126)),
    }];
    assert_eq!(
        plan_images(&bad_alt, &[], &staged_map, &none).unwrap_err()[0].path,
        "images[0].alt"
    );
}

proptest! {
    /// P11: setiap gambar paling banyak terlampir ke satu produk, dan produk tak pernah > 10.
    #[test]
    fn p11_attachments_are_exclusive_and_bounded(
        picks in proptest::collection::vec(proptest::collection::vec(0_usize..14, 0..13), 1..5),
    ) {
        let ids: Vec<ImageId> = (0..12).map(|_| ImageId::new()).collect();
        let mut attached: Vec<Vec<ProductImage>> = vec![Vec::new(); picks.len()];
        for (target, pick) in picks.iter().enumerate() {
            let wanted: Vec<ImageId> = pick.iter().map(|i| ids.get(*i).copied().unwrap_or_else(ImageId::new)).collect();
            let elsewhere: HashSet<ImageId> = attached.iter().enumerate()
                .filter(|(i, _)| *i != target).flat_map(|(_, v)| v.iter().map(|im| im.id)).collect();
            let used: HashSet<ImageId> = elsewhere.iter().copied().chain(attached[target].iter().map(|im| im.id)).collect();
            let staged_map: HashMap<ImageId, StagedImage> = ids.iter().filter(|id| !used.contains(id)).map(|id| (*id, staged(*id))).collect();
            let result = plan_images(&refs(&wanted), &attached[target], &staged_map, &elsewhere);
            let distinct = wanted.iter().collect::<HashSet<_>>().len() == wanted.len();
            let known = wanted.iter().all(|id| ids.contains(id));
            let clash = wanted.iter().any(|id| elsewhere.contains(id));
            let expect = distinct && known && !clash && wanted.len() <= MAX_IMAGES;
            prop_assert_eq!(result.is_ok(), expect);
            if let Ok(list) = result {
                attached[target] = list;
            }
        }
        let all: Vec<ImageId> = attached.iter().flatten().map(|im| im.id).collect();
        prop_assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
        prop_assert!(attached.iter().all(|v| v.len() <= MAX_IMAGES));
    }
}

#[test]
fn constants_and_content_types_are_exact() {
    assert_eq!(super::image::MAX_UPLOAD_BYTES, 5_242_880);
    for kind in [ImageType::Jpeg, ImageType::Png, ImageType::Webp] {
        assert_eq!(
            ImageType::from_content_type(kind.content_type()),
            Some(kind)
        );
    }
    assert_eq!(ImageType::from_content_type("image/gif"), None);
}

#[test]
fn input_dimension_limits_are_inclusive_and_checked_per_side() {
    // Tepat di batas: 4.000 sisi dan 12 juta piksel diterima.
    assert!(inspect_image(&png_header_only(4000, 3000)).is_ok());
    assert!(inspect_image(&png_header_only(3000, 4000)).is_ok());
    // Satu sisi melewati batas walau jumlah piksel kecil.
    assert_eq!(
        inspect_image(&png_header_only(4001, 10)),
        Err(ImageError::TooLarge)
    );
    assert_eq!(
        inspect_image(&png_header_only(10, 4001)),
        Err(ImageError::TooLarge)
    );
    // Piksel melewati 12 juta walau tiap sisi di bawah batas.
    assert_eq!(
        inspect_image(&png_header_only(4000, 3001)),
        Err(ImageError::TooLarge)
    );
}
