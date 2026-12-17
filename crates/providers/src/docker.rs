//! Docker: images, volumes and build cache.

use vixist_core::Provider;

pub struct Docker;

impl Provider for Docker {
    fn id(&self) -> &'static str {
        "docker"
    }

    fn display_name(&self) -> &'static str {
        "Docker"
    }
}
