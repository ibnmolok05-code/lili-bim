//! The pinned shared kernel.
//!
//! This crate holds no code of its own. It exists so the workspace carries one pinned revision of
//! `lili-geom` (the root `Cargo.toml`, and `docs/kernel-link.md`) and so a test proves that revision
//! builds here and does the thing every app in the family needs: sweep a drawn profile into a solid
//! and measure it. When LiliBIM starts using the kernel for real, its own kernel module replaces
//! this crate.

/// The kernel revision this workspace is pinned to, as the root `Cargo.toml` records it.
pub const KERNEL_REV: &str = "fde1459ab7703a85c67d237f392a9407dcc66a75";
