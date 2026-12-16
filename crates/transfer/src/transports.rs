//! Modular extension registry for future non-QUIC-LAN transports.
//! Active peer transfers use QUIC over mutual TLS (`nexrelay/share/1`).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FutureTransportKind {
    Bluetooth,
    WifiDirect,
    UsbAdb,
    EncryptedCrossNetwork,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FutureTransportDescriptor {
    pub kind: FutureTransportKind,
    pub name: &'static str,
    pub requires_opt_in: bool,
    pub active: bool,
    pub note: &'static str,
}

pub trait AuxiliaryTransport: Send + Sync {
    fn descriptor(&self) -> FutureTransportDescriptor;
}

pub struct StubBluetoothTransport;
impl AuxiliaryTransport for StubBluetoothTransport {
    fn descriptor(&self) -> FutureTransportDescriptor {
        FutureTransportDescriptor {
            kind: FutureTransportKind::Bluetooth,
            name: "Bluetooth RFCOMM / L2CAP fallback",
            requires_opt_in: false,
            active: false,
            note: "Extension point only; local Wi-Fi / hotspot QUIC is active.",
        }
    }
}

pub struct StubWifiDirectTransport;
impl AuxiliaryTransport for StubWifiDirectTransport {
    fn descriptor(&self) -> FutureTransportDescriptor {
        FutureTransportDescriptor {
            kind: FutureTransportKind::WifiDirect,
            name: "Wi-Fi Direct (P2P)",
            requires_opt_in: false,
            active: false,
            note: "Extension point only; hotspot / LAN QUIC is active.",
        }
    }
}

pub struct StubUsbTransport;
impl AuxiliaryTransport for StubUsbTransport {
    fn descriptor(&self) -> FutureTransportDescriptor {
        FutureTransportDescriptor {
            kind: FutureTransportKind::UsbAdb,
            name: "USB / tethered ADB forward",
            requires_opt_in: false,
            active: false,
            note: "Extension point only; USB NDIS/RNDIS tethering works over local IP today.",
        }
    }
}

pub struct StubCrossNetworkTransport;
impl AuxiliaryTransport for StubCrossNetworkTransport {
    fn descriptor(&self) -> FutureTransportDescriptor {
        FutureTransportDescriptor {
            kind: FutureTransportKind::EncryptedCrossNetwork,
            name: "Opt-in encrypted cross-network relay",
            requires_opt_in: true,
            active: false,
            note: "Off by default; extension point preserving mTLS peer trust when enabled.",
        }
    }
}

pub fn registered_future_transports() -> Vec<FutureTransportDescriptor> {
    let adapters: [&dyn AuxiliaryTransport; 4] = [
        &StubBluetoothTransport,
        &StubWifiDirectTransport,
        &StubUsbTransport,
        &StubCrossNetworkTransport,
    ];
    adapters.iter().map(|a| a.descriptor()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn future_transports_stay_separate_from_active_quic() {
        let list = registered_future_transports();
        assert_eq!(list.len(), 4);
        assert!(list.iter().all(|d| !d.active));
        let cross = list
            .iter()
            .find(|d| d.kind == FutureTransportKind::EncryptedCrossNetwork)
            .unwrap();
        assert!(cross.requires_opt_in);
    }
}
