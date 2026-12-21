//! The Risk sizes table (Settings › Agents & models › Risk sizes): how risky an item is, a fact about
//! the item, so one table for every workspace (spec: Approval levels per workspace › Model).
//! The levels read it to size an act ([`super::levels`]).

use super::{Engine, EngineError};
use crate::permission_items::{Kind, RiskSizes, Size, SizeRow};
use ts_rs::TS;

/// The most rows the Risk sizes table may have.
pub const MAX_SIZE_ROWS: usize = 500;

impl Engine {
    /// The Risk sizes table the person has: the one they edited, else Papote's. A store that
    /// cannot be read gives Papote's rows: for what a screen shows only. What gates an act reads
    /// [`Engine::risk_sizes_checked`].
    pub async fn risk_sizes(&self) -> RiskSizes {
        self.risk_sizes_checked()
            .await
            .unwrap_or_else(|_| RiskSizes::shipped())
    }

    /// The Risk sizes table the person has, as [`Engine::risk_sizes`]; a store that cannot be
    /// read is an error, so a turn does not run on a table the person did not choose.
    ///
    /// # Errors
    /// [`EngineError`] from the store.
    pub async fn risk_sizes_checked(&self) -> Result<RiskSizes, EngineError> {
        Ok(self
            .levels
            .risk_sizes()
            .await?
            .unwrap_or_else(RiskSizes::shipped))
    }

    /// The table as Settings shows it: the person's rows, Papote's rows to compare them with,
    /// and the sizes the added plugins declare for their own tools.
    pub async fn risk_sizes_view(&self) -> RiskSizesView {
        let sizes = self.risk_sizes().await;
        let mut declared = Vec::new();
        for manifest in &self.ports.plugins.found().valid {
            for (tool, size) in &manifest.tool_sizes {
                declared.push(DeclaredSize {
                    plugin: manifest.id.as_str().to_owned(),
                    tool: tool.clone(),
                    size: *size,
                });
            }
        }
        declared.sort_by(|a, b| (&a.plugin, &a.tool).cmp(&(&b.plugin, &b.tool)));
        RiskSizesView {
            rows: sizes.rows().to_vec(),
            shipped: RiskSizes::shipped().rows().to_vec(),
            declared,
        }
    }

    /// [`Engine::save_risk_sizes`], the security settings held by the caller.
    pub(super) async fn save_risk_sizes_held(
        &self,
        rows: Vec<SizeRow>,
    ) -> Result<RiskSizesView, EngineError> {
        if rows.len() > MAX_SIZE_ROWS {
            return Err(EngineError::Invalid(format!(
                "the Risk sizes table has at most {MAX_SIZE_ROWS} rows"
            )));
        }
        let mut table = RiskSizes::empty();
        for row in rows {
            if row.item.kind() == Kind::PluginGrant {
                return Err(EngineError::Invalid(format!(
                    "{} has no row of its own: a grant takes the size of what it wraps",
                    row.item
                )));
            }
            if table.rows().iter().any(|r| r.item == row.item) {
                return Err(EngineError::Invalid(format!(
                    "{} is in the table twice",
                    row.item
                )));
            }
            table.set(row.item, row.size);
        }
        self.levels.save_risk_sizes(Some(&table)).await?;
        Ok(self.risk_sizes_view().await)
    }

    /// [`Engine::reset_risk_sizes`], the security settings held by the caller.
    pub(super) async fn reset_risk_sizes_held(&self) -> Result<RiskSizesView, EngineError> {
        self.levels.save_risk_sizes(None).await?;
        Ok(self.risk_sizes_view().await)
    }
}

/// The Risk sizes table as Settings › Agents & models › Risk sizes shows it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RiskSizesView {
    /// The person's rows (Papote's, as edited), in order.
    pub rows: Vec<SizeRow>,
    /// Papote's own rows, so the shell shows which were changed and offers **Reset**.
    pub shipped: Vec<SizeRow>,
    /// The sizes the plugins declare for their own tools, read only.
    pub declared: Vec<DeclaredSize>,
}

/// A size a plugin's manifest declares for one of its tools.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DeclaredSize {
    /// The plugin's id.
    pub plugin: String,
    /// The bare tool name.
    pub tool: String,
    /// The size its manifest declares.
    pub size: Size,
}
