use rs162::{
    decode::mmsi::MmsiInfo,
    prelude::{NavigationStatus, ShipType},
};
use std::collections::{BTreeMap, HashMap};

use crate::{
    diagnostics::SharedDiagnostics,
    status::{BiasTee, SourceEvent, SourceId, SourceStats, SourceStatus},
};

#[derive(Debug, Clone)]
pub struct VesselState {
    pub mmsi: String,
    pub mmsi_info: Option<MmsiInfo>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub callsign: Option<String>,
    pub ship_name: Option<String>,
    pub ship_type: Option<ShipType>,
    pub to_bow: Option<u16>,
    pub to_stern: Option<u16>,
    pub to_port: Option<u8>,
    pub to_starboard: Option<u8>,
    pub destination: Option<String>,
    pub speed: Option<f32>,
    pub turn: Option<f32>,
    pub course: Option<f32>,
    pub heading: Option<u16>,
    pub status: Option<NavigationStatus>,
    pub last_update: f64,
    pub count: usize,
}

impl VesselState {
    pub fn new(mmsi: u32, mmsi_info: MmsiInfo) -> Self {
        Self {
            mmsi: format!("{:09}", mmsi),
            mmsi_info: Some(mmsi_info),
            latitude: None,
            longitude: None,
            callsign: None,
            ship_name: None,
            ship_type: None,
            to_bow: None,
            to_stern: None,
            to_port: None,
            to_starboard: None,
            destination: None,
            speed: None,
            turn: None,
            course: None,
            heading: None,
            status: None,
            last_update: 0.0,
            count: 0,
        }
    }

    pub fn dimensions_str(&self) -> String {
        if let (Some(bow), Some(stern), Some(port), Some(stbd)) =
            (self.to_bow, self.to_stern, self.to_port, self.to_starboard)
        {
            let length = bow + stern;
            let width = port + stbd;
            if length > 0 || width > 0 {
                return format!("{}x{}", length, width);
            }
        }
        "".to_string()
    }
}

#[derive(Debug, Default, Clone)]
pub struct AppState {
    vessels: HashMap<String, VesselState>,
    pub scroll_offset: usize,
    pub show_sources: bool,
    pub show_errors: bool,
    pub error_scroll: usize,
    pub diagnostics: SharedDiagnostics,
    source_statuses: BTreeMap<SourceId, SourceEvent>,
    source_stats: BTreeMap<SourceId, SourceStats>,
    /// Asking which receiver should have its bias tee switched
    pub choosing_bias_tee: bool,
    bias_tees: BTreeMap<SourceId, BiasTee>,
}

impl AppState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update_vessel(&mut self, mmsi: u32, mmsi_info: MmsiInfo) -> &mut VesselState {
        let mmsi_str = format!("{:09}", mmsi);
        let vessel = self
            .vessels
            .entry(mmsi_str)
            .or_insert_with(|| VesselState::new(mmsi, mmsi_info));
        vessel.count += 1;
        vessel
    }

    pub fn get_vessels(&self) -> Vec<&VesselState> {
        let mut vessels: Vec<_> = self.vessels.values().collect();
        vessels.sort_by_key(|v| v.mmsi.clone());
        vessels
    }

    pub fn vessel_count(&self) -> usize {
        self.vessels.len()
    }

    pub fn set_source_status(&mut self, status: SourceEvent) {
        self.source_statuses.insert(status.source_id(), status);
    }

    pub fn set_source_stats(&mut self, stats: SourceStats) {
        self.source_stats.insert(stats.source_id, stats);
    }

    #[cfg_attr(not(any(feature = "rtlsdr", feature = "airspy")), allow(dead_code))]
    pub fn set_bias_tee(&mut self, source_id: SourceId, bias_tee: BiasTee) {
        self.bias_tees.insert(source_id, bias_tee);
    }

    /// Whether the bias tee of a source is on, if it can be switched
    pub fn bias_tee(&self, event: &SourceEvent) -> Option<bool> {
        self.bias_tees.get(&event.source_id()).map(BiasTee::is_on)
    }

    pub fn has_bias_tee(&self) -> bool {
        !self.bias_tees.is_empty()
    }

    /// Switch the bias tee of the n-th receiver that has one, from 1
    pub fn toggle_bias_tee(&mut self, number: usize) {
        let Some(index) = number.checked_sub(1) else {
            return;
        };
        if let Some(bias_tee) = self.bias_tees.values().nth(index) {
            bias_tee.set(!bias_tee.is_on());
            self.choosing_bias_tee = false;
        }
    }

    /// Statistics of an I/Q source while it is connected
    pub fn source_stats(&self, event: &SourceEvent) -> Option<&SourceStats> {
        matches!(event.status(), SourceStatus::Connected)
            .then(|| self.source_stats.get(&event.source_id()))?
    }

    pub fn source_statuses(&self) -> impl Iterator<Item = &SourceEvent> {
        self.source_statuses.values()
    }

    pub fn scroll_up(&mut self) {
        if self.show_errors {
            self.error_scroll = self.error_scroll.saturating_sub(1);
        } else {
            self.scroll_offset = self.scroll_offset.saturating_sub(1);
        }
    }

    pub fn scroll_down(&mut self, max_visible: usize) {
        if self.show_errors {
            let max_scroll = crate::diagnostics::snapshot(&self.diagnostics)
                .events
                .len()
                .saturating_sub(1);
            self.error_scroll = self.error_scroll.saturating_add(1).min(max_scroll);
        } else {
            let max_scroll = self.vessel_count().saturating_sub(max_visible);
            if self.scroll_offset < max_scroll {
                self.scroll_offset += 1;
            }
        }
    }

    pub fn scroll_to_top(&mut self) {
        if self.show_errors {
            self.error_scroll = 0;
        } else {
            self.scroll_offset = 0;
        }
    }
}
