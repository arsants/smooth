//! Readings published by WirelessBattery Windows Style.
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Headset,
    Mouse,
    Keyboard,
    Gamepad,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Reading {
    pub name: String,
    pub kind: Kind,
    pub percent: Option<u8>,
    pub level: String,
    pub via: String,
    pub charging: bool,
    pub asleep: bool,
    pub details: String,
}

#[derive(Deserialize)]
struct Snapshot {
    updated_at: i64,
    devices: Vec<Reading>,
}

/// A full poll normally runs every minute. Allow time for slower devices to answer.
const MAX_AGE: i64 = 180;

pub fn parse(json: &str, now: i64) -> Option<Vec<Reading>> {
    let Snapshot { updated_at, mut devices } = serde_json::from_str(json).ok()?;
    if !(0..=MAX_AGE).contains(&now.saturating_sub(updated_at)) {
        return None;
    }
    devices.retain(|d| !d.name.trim().is_empty());
    for d in &mut devices {
        d.percent = d.percent.filter(|p| *p <= 100);
    }
    Some(devices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_fresh_empty_data_from_an_unavailable_feed() {
        let empty = r#"{"updated_at":1000,"devices":[]}"#;
        assert_eq!(parse(empty, 1180), Some(vec![]));
        assert_eq!(parse(empty, 1181), None);
        assert_eq!(parse(empty, 999), None);
        assert_eq!(parse(r#"{"updated_at":1000}"#, 1000), None);
    }

    #[test]
    fn preserves_device_details_and_distinguishes_empty_batteries_from_unknown_levels() {
        let raw = r#"{"updated_at":1000,"devices":[
            {"name":"Наушники \"AirPods\"","kind":"headset","percent":0,"charging":true,"details":"L 0%, R 5%, Case 70%"},
            {"name":"Mouse","kind":"mouse","percent":null,"level":"Low","asleep":true,"via":"2.4 GHz receiver"},
            {"name":"Future device","kind":"future","percent":101}
        ]}"#;
        let devices = parse(raw, 1000).unwrap();
        assert_eq!(devices[0].name, "Наушники \"AirPods\"");
        assert_eq!(devices[0].percent, Some(0));
        assert!(devices[0].charging);
        assert_eq!(devices[0].details, "L 0%, R 5%, Case 70%");
        assert_eq!(devices[1].percent, None);
        assert_eq!(devices[1].level, "Low");
        assert!(devices[1].asleep);
        assert_eq!((devices[2].kind, devices[2].percent), (Kind::Other, None));
    }
}
