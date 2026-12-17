//! Xcode (DerivedData, archives, simulators) and CocoaPods.

use vixist_core::Provider;

pub struct Xcode;

impl Provider for Xcode {
    fn id(&self) -> &'static str {
        "xcode"
    }

    fn display_name(&self) -> &'static str {
        "Xcode"
    }
}
