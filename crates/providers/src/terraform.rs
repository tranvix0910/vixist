//! Terraform: .terraform dirs and the plugin cache.

use vixist_core::Provider;

pub struct Terraform;

impl Provider for Terraform {
    fn id(&self) -> &'static str {
        "terraform"
    }

    fn display_name(&self) -> &'static str {
        "Terraform"
    }
}
