//! Persistent choices for native windows.

use std::{collections::BTreeMap, fs, io, path::Path};

use serde::{Deserialize, Serialize};

use super::chart::model::Drawing;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Line,
    #[default]
    Candle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SideTab {
    #[default]
    Book,
    Trades,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndicatorChoice {
    pub id: String,
    pub period: usize,
    pub on: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ChartPrefs {
    pub interval: u32,
    pub modes: BTreeMap<u32, Mode>,
    pub tab: SideTab,
    pub book_step: usize,
    pub bars: f64,
    pub indicators: Vec<IndicatorChoice>,
    pub drawings: BTreeMap<String, Vec<Drawing>>,
}

impl Default for ChartPrefs {
    fn default() -> Self {
        Self {
            interval: 60,
            modes: BTreeMap::new(),
            tab: SideTab::Book,
            book_step: 0,
            bars: 60.0,
            indicators: Vec::new(),
            drawings: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UiPrefs {
    pub chart: ChartPrefs,
}

impl UiPrefs {
    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let parent = path.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "missing parent directory")
        })?;
        fs::create_dir_all(parent)?;
        let temp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec(self).map_err(io::Error::other)?;
        fs::write(&temp, bytes)?;
        if let Err(error) = fs::rename(&temp, path) {
            let _ = fs::remove_file(temp);
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn a_saved_level_reopens_on_the_exact_side_of_a_trigger() {
        // Prices obtained by inverting the pointer are not always
        // representable in a small fixed number of decimal places.
        for i in 0..257 {
            let position = f64::from(i) / 256.;
            let price = 0.000_000_000_031 * (position * 35.).exp();
            let mark = Drawing::Level { id: "limit".into(), price };
            let json = serde_json::to_vec(&mark).unwrap();
            let restored: Drawing = serde_json::from_slice(&json).unwrap();
            assert_eq!(mark, restored);
        }
    }

    #[test]
    fn round_trip_and_invalid_files() {
        let dir = std::env::temp_dir().join(format!(
            "candlewick-prefs-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        let path = dir.join("ui.json");
        assert_eq!(UiPrefs::load(&path).unwrap().chart.interval, 60);
        let mut prefs = UiPrefs::default();
        prefs.chart.interval = 300;
        prefs.chart.modes.insert(300, Mode::Line);
        prefs
            .chart
            .drawings
            .insert("pair".into(), vec![Drawing::Level { id: "a".into(), price: 42.0 }]);
        prefs.save(&path).unwrap();
        let loaded = UiPrefs::load(&path).unwrap();
        assert_eq!(loaded.chart.interval, 300);
        assert_eq!(loaded.chart.modes.get(&300), Some(&Mode::Line));
        assert_eq!(loaded.chart.drawings["pair"], prefs.chart.drawings["pair"]);
        let value = serde_json::to_value(&prefs).unwrap();
        assert_eq!(value["chart"]["interval"], 300);
        assert!(value["chart"].get("view").is_none());
        fs::write(&path, br#"{"chart":{"interval":900,"drawings":{"x":[{"kind":"level","id":"before","price":2.75}]}}}"#).unwrap();
        let old = UiPrefs::load(&path).unwrap();
        assert_eq!(old.chart.interval, 900);
        assert_eq!(old.chart.bars, 60.);
        assert_eq!(old.chart.drawings["x"][0].id(), "before");
        fs::write(&path, b"{").unwrap();
        assert_eq!(UiPrefs::load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::remove_dir_all(dir).unwrap();
    }
}
