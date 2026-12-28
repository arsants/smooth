//! The local feed written by WirelessBattery Windows Style.
use crate::util::{now, reg_text};
use smooth_core::device_battery::{parse, Reading};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

pub fn read() -> Option<Vec<Reading>> {
    let json = reg_text(HKEY_CURRENT_USER, r"Software\WirelessBattery", "BatterySnapshotV1")?;
    parse(&json, now())
}
