//! Visual comparison policies shared by project rules and Storybook parameters.
use std::collections::BTreeMap;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Storybook {
    pub references: BTreeMap<String, String>,
    pub compare_to_previous: BTreeMap<String, bool>,
    pub comparison: Comparison,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct Comparison {
    pub design: Policy,
    pub previous: Policy,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Policy {
    #[cfg_attr(test, schemars(with = "bool"))]
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub ignore_antialiasing: Option<bool>,
    /// Per-pixel OKLab HyAB distance. Zero disables filtering.
    #[cfg_attr(test, schemars(with = "f64", range(min = 0, max = 1)))]
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub colour_threshold: Option<f64>,
    /// Maximum percentage of all pixels still different after filtering.
    #[cfg_attr(test, schemars(with = "f64", range(min = 0, max = 100)))]
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub max_diff_percent: Option<f64>,
}

// Omitted fields inherit. Explicit null is a configuration error.
fn present<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

impl Policy {
    fn merge(&mut self, other: Self) {
        self.ignore_antialiasing = other.ignore_antialiasing.or(self.ignore_antialiasing);
        self.colour_threshold = other.colour_threshold.or(self.colour_threshold);
        self.max_diff_percent = other.max_diff_percent.or(self.max_diff_percent);
    }
}

impl Comparison {
    pub fn validate(&self) -> Result<()> {
        for p in [self.design, self.previous] {
            ensure!(
                (0.0..=1.0).contains(&p.colour_threshold.unwrap_or_default()),
                "colourThreshold must be in 0..=1"
            );
            ensure!(
                (0.0..=100.0).contains(&p.max_diff_percent.unwrap_or_default()),
                "maxDiffPercent must be in 0..=100"
            );
        }
        Ok(())
    }
}

impl Storybook {
    pub fn merge(&mut self, other: &Self) {
        self.references.extend(other.references.clone());
        self.compare_to_previous.extend(other.compare_to_previous.clone());
        self.comparison.design.merge(other.comparison.design);
        self.comparison.previous.merge(other.comparison.previous);
    }
}
