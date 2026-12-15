//! The product's name and version: the one place they are set. Whether OpenMTM2 and OpenMetalCrush share one
//! name at 1.0.0 is still open, so nothing else spells the name out.

/// The name shown to the player.
pub const NAME: &str = "OpenMetalCrush";

/// Our personal Custom Patch version; the upstream engine and Cargo version remain 0.7.5.
/// This label is intentionally local to custom-patch/2.61, not the public release branch.
pub const VERSION: &str = "2.61";

/// The watermark, as OpenMTM2 shows "OpenMTM2 v0.7.5" (`src/app/version.js`).
pub fn watermark() -> String {
    format!("{NAME} v{VERSION}")
}
