//! Python: .venv / __pycache__, pip cache and uv cache.

use vixist_core::Provider;

pub struct Python;

impl Provider for Python {
    fn id(&self) -> &'static str {
        "python"
    }

    fn display_name(&self) -> &'static str {
        "Python"
    }
}
