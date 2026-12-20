//! Paket akar workspace. Hanya menampung uji arsitektur di `tests/architecture.rs`.

// Dependensi dev dipakai oleh target uji, bukan oleh pustaka ini.
#[cfg(test)]
use proptest as _;
#[cfg(test)]
use serde_json as _;
