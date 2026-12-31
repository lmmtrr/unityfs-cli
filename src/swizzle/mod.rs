//! Converts platform-specific (tiled / "swizzled") texture layouts into the
//! linear row-major layout expected by the texture decoders.
//!
//! To support a new platform, add a submodule exposing
//! `fn unswizzle(&TextureLayout) -> Result<Option<Vec<u8>>, String>` and
//! dispatch to it from [`unswizzle`] using the platform's Unity `BuildTarget` value.

mod switch;

/// Unity `BuildTarget` values, as stored in `SerializedFile::target_platform`.
mod build_target {
    pub const SWITCH: i32 = 38;
}

pub struct TextureLayout<'a> {
    pub width: usize,
    pub height: usize,
    pub format: i32,
    pub data: &'a [u8],
    pub platform_blob: &'a [u8],
}

/// Returns `Ok(None)` when the data is already linear, `Ok(Some(_))` with the
/// unswizzled data, or `Err` when the data is swizzled in an unsupported way.
pub fn unswizzle(target_platform: i32, texture: &TextureLayout) -> Result<Option<Vec<u8>>, String> {
    match target_platform {
        build_target::SWITCH => switch::unswizzle(texture),
        _ => Ok(None),
    }
}

/// (block width, block height, bytes per block) for a Unity `TextureFormat`.
fn block_layout(format: i32) -> Option<(usize, usize, usize)> {
    Some(match format {
        1 | 63 => (1, 1, 1),
        2 | 7 | 9 | 13 | 15 | 62 => (1, 1, 2),
        4 | 5 | 14 | 16 | 18 => (1, 1, 4),
        17 | 19 => (1, 1, 8),
        20 => (1, 1, 16),
        10 | 26 | 34 | 41 | 42 | 45 | 46 | 60 | 61 => (4, 4, 8),
        11 | 12 | 24 | 25 | 27 | 43 | 44 | 47 | 48 | 54 | 66 => (4, 4, 16),
        49 | 55 | 67 => (5, 5, 16),
        50 | 56 | 68 => (6, 6, 16),
        51 | 57 | 69 => (8, 8, 16),
        52 | 58 | 70 => (10, 10, 16),
        53 | 59 | 71 => (12, 12, 16),
        _ => return None,
    })
}
