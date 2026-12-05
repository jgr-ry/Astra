//! Apple's Bluetooth LE advertisements around the PC (AirPods and Beats
//! announce their battery and lid in them: `astra_core::airpods`).
//!
//! Windows: `BluetoothLEAdvertisementWatcher` in passive mode (it only
//! listens: nothing is sent, nothing is paired or connected), handing over
//! the manufacturer data of company 0x004C with the signal and the address.
//! What is not Apple's is dropped in the callback, unread. Dropping the
//! watch stops the scan.
//!
//! Elsewhere (Linux): nothing yet (BlueZ could do it; not wired up).

/// One Apple advertisement.
#[derive(Debug, Clone)]
pub struct AppleAd {
    /// The signal, in dBm (−40 close, −90 far).
    pub rssi: i16,
    /// The advertiser's address (Apple devices rotate it every few minutes).
    pub address: u64,
    /// Apple's manufacturer data, without the company id.
    pub data: Vec<u8>,
}

/// The scan while it lives.
pub struct BleWatch {
    #[cfg(windows)]
    _inner: imp::Watch,
}

/// Starts listening; None when this PC has no Bluetooth LE (or it is off, or
/// on Linux).
pub fn watch_apple(on_ad: impl Fn(AppleAd) + Send + Sync + 'static) -> Option<BleWatch> {
    #[cfg(windows)]
    {
        imp::watch(Box::new(on_ad)).map(|w| BleWatch { _inner: w })
    }
    #[cfg(not(windows))]
    {
        let _ = on_ad;
        None
    }
}

#[cfg(windows)]
mod imp {
    use windows::Devices::Bluetooth::Advertisement::{
        BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher, BluetoothLEScanningMode,
    };
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::Streams::DataReader;

    use super::AppleAd;

    const APPLE: u16 = 0x004C;
    /// Apple's manufacturer data is a few dozen bytes; more is not theirs.
    const MAX_DATA: u32 = 255;

    pub struct Watch {
        watcher: BluetoothLEAdvertisementWatcher,
        token: i64,
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            let _ = self.watcher.Stop();
            let _ = self.watcher.RemoveReceived(self.token);
        }
    }

    fn apple_data(args: &BluetoothLEAdvertisementReceivedEventArgs) -> windows::core::Result<Option<Vec<u8>>> {
        let list = args.Advertisement()?.ManufacturerData()?;
        for item in list {
            if item.CompanyId()? != APPLE {
                continue;
            }
            let buf = item.Data()?;
            let len = buf.Length()?;
            if len == 0 || len > MAX_DATA {
                continue;
            }
            let reader = DataReader::FromBuffer(&buf)?;
            let mut bytes = vec![0u8; len as usize];
            reader.ReadBytes(&mut bytes)?;
            return Ok(Some(bytes));
        }
        Ok(None)
    }

    pub fn watch(on_ad: Box<dyn Fn(AppleAd) + Send + Sync>) -> Option<Watch> {
        let watcher = BluetoothLEAdvertisementWatcher::new().ok()?;
        // Passive: listen only, never ask devices for more (no scan requests).
        let _ = watcher.SetScanningMode(BluetoothLEScanningMode::Passive);
        let handler = TypedEventHandler::<BluetoothLEAdvertisementWatcher, BluetoothLEAdvertisementReceivedEventArgs>::new(
            move |_, args| {
                let Some(args) = args.as_ref() else { return Ok(()) };
                if let Ok(Some(data)) = apple_data(args) {
                    let rssi = args.RawSignalStrengthInDBm().unwrap_or(i16::MIN);
                    let address = args.BluetoothAddress().unwrap_or(0);
                    on_ad(AppleAd { rssi, address, data });
                }
                Ok(())
            },
        );
        let token = watcher.Received(&handler).ok()?;
        if let Err(e) = watcher.Start() {
            tracing::info!(target: "bluetooth", error = %e, "no Bluetooth LE scan (off, or no adapter)");
            let _ = watcher.RemoveReceived(token);
            return None;
        }
        tracing::info!(target: "bluetooth", "listening to Apple's Bluetooth LE advertisements (passive)");
        Some(Watch { watcher, token })
    }
}
