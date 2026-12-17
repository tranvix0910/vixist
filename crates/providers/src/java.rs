//! Java: Maven (~/.m2) and Gradle caches, project build outputs.

use vixist_core::Provider;

pub struct Java;

impl Provider for Java {
    fn id(&self) -> &'static str {
        "java"
    }

    fn display_name(&self) -> &'static str {
        "Java"
    }
}
