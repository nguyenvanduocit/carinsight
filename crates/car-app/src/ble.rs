//! CoreBluetooth central for the one NEXAS adapter: the first found is remembered and no other is ever connected.
//! It keeps a pending connection after every drop so iOS reconnects whenever the adapter powers on, and turns
//! notifications into [`BleEvent`]s. All CoreBluetooth calls run on one serial dispatch queue.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, Message, define_class, msg_send};
use objc2_core_bluetooth::{
    CBCentralManager, CBCentralManagerDelegate, CBCharacteristic, CBCharacteristicWriteType,
    CBManagerState, CBPeripheral, CBPeripheralDelegate, CBService, CBUUID,
};
use objc2_foundation::{
    NSArray, NSData, NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSString, NSUUID,
};

const SERVICE: &str = match option_env!("CARINSIGHT_BLE_SERVICE") {
    Some(v) if !v.is_empty() => v,
    _ => "FFF0",
};
const NOTIFY: &str = match option_env!("CARINSIGHT_BLE_NOTIFY") {
    Some(v) if !v.is_empty() => v,
    _ => "FFF1",
};
const WRITE: &str = match option_env!("CARINSIGHT_BLE_WRITE") {
    Some(v) if !v.is_empty() => v,
    _ => "FFF2",
};
const NAME_PREFIX: &str = match option_env!("CARINSIGHT_BLE_NAME_PREFIX") {
    Some(v) if !v.is_empty() => v,
    _ => "NEXAS",
};
#[cfg(target_os = "ios")]
const RESTORE_ID: &str = "dev.carinsight.central";

#[derive(Debug)]
pub enum BleEvent {
    Status(String),
    Connected,
    Data(Vec<u8>),
    Disconnected,
    /// The app is closing (sent by `main`, not by CoreBluetooth): put the adapter back as found, then answer on the
    /// sender.
    Shutdown(Sender<()>),
}

struct Ivars {
    events: Sender<BleEvent>,
    /// UUID of the one adapter this app uses: the first NEXAS found, then the only one ever connected.
    remember: PathBuf,
    central: RefCell<Option<Retained<CBCentralManager>>>,
    peripheral: RefCell<Option<Retained<CBPeripheral>>>,
    write: RefCell<Option<Retained<CBCharacteristic>>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the delegate methods match CoreBluetooth's signatures.
    #[unsafe(super(NSObject))]
    #[name = "CarInsightBle"]
    #[ivars = Ivars]
    struct Ble;

    unsafe impl NSObjectProtocol for Ble {}

    unsafe impl CBCentralManagerDelegate for Ble {
        #[unsafe(method(centralManagerDidUpdateState:))]
        fn did_update_state(&self, central: &CBCentralManager) {
            let state = unsafe { central.state() };
            if state == CBManagerState::PoweredOn {
                self.find(central);
            } else {
                self.send(BleEvent::Status(format!("Bluetooth state {}", state.0)));
            }
        }

        #[unsafe(method(centralManager:willRestoreState:))]
        fn will_restore(
            &self,
            _central: &CBCentralManager,
            dict: &NSDictionary<NSString, AnyObject>,
        ) {
            let key = unsafe { objc2_core_bluetooth::CBCentralManagerRestoredStatePeripheralsKey };
            if let Some(list) = dict.objectForKey(key) {
                // SAFETY: CoreBluetooth documents this key's value as an NSArray of CBPeripheral.
                let list: Retained<NSArray<CBPeripheral>> =
                    unsafe { Retained::cast_unchecked(list) };
                if let Some(p) = list.firstObject() {
                    unsafe { p.setDelegate(Some(ProtocolObject::from_ref(self))) };
                    *self.ivars().peripheral.borrow_mut() = Some(p);
                }
            }
        }

        #[unsafe(method(centralManager:didDiscoverPeripheral:advertisementData:RSSI:))]
        fn did_discover(
            &self,
            central: &CBCentralManager,
            peripheral: &CBPeripheral,
            _adv: &NSDictionary<NSString, AnyObject>,
            _rssi: &NSNumber,
        ) {
            let name = unsafe { peripheral.name() }
                .map(|n| n.to_string())
                .unwrap_or_default();
            let uuid = unsafe { peripheral.identifier().UUIDString() }.to_string();
            if !name.starts_with(NAME_PREFIX)
                || self
                    .remembered()
                    .is_some_and(|ours| !ours.eq_ignore_ascii_case(&uuid))
            {
                return;
            }
            unsafe { central.stopScan() };
            let _ = std::fs::write(&self.ivars().remember, &uuid);
            self.send(BleEvent::Status(format!("found {name}")));
            self.connect(central, peripheral);
        }

        #[unsafe(method(centralManager:didConnectPeripheral:))]
        fn did_connect(&self, _central: &CBCentralManager, peripheral: &CBPeripheral) {
            self.send(BleEvent::Status("connected, discovering".into()));
            unsafe {
                peripheral.setDelegate(Some(ProtocolObject::from_ref(self)));
                peripheral.discoverServices(Some(&uuids(&[SERVICE])));
            }
        }

        #[unsafe(method(centralManager:didFailToConnectPeripheral:error:))]
        fn did_fail(
            &self,
            central: &CBCentralManager,
            peripheral: &CBPeripheral,
            _error: Option<&NSError>,
        ) {
            self.connect(central, peripheral);
        }

        #[unsafe(method(centralManager:didDisconnectPeripheral:error:))]
        fn did_disconnect(
            &self,
            central: &CBCentralManager,
            peripheral: &CBPeripheral,
            _error: Option<&NSError>,
        ) {
            *self.ivars().write.borrow_mut() = None;
            self.send(BleEvent::Disconnected);
            // A pending connect never times out: iOS completes it when the adapter is back.
            self.connect(central, peripheral);
        }
    }

    unsafe impl CBPeripheralDelegate for Ble {
        #[unsafe(method(peripheral:didDiscoverServices:))]
        fn did_discover_services(&self, peripheral: &CBPeripheral, _error: Option<&NSError>) {
            for service in unsafe { peripheral.services() }
                .iter()
                .flat_map(|s| s.to_vec())
            {
                unsafe {
                    peripheral.discoverCharacteristics_forService(
                        Some(&uuids(&[NOTIFY, WRITE])),
                        &service,
                    )
                };
            }
        }

        #[unsafe(method(peripheral:didDiscoverCharacteristicsForService:error:))]
        fn did_discover_chars(
            &self,
            peripheral: &CBPeripheral,
            service: &CBService,
            _error: Option<&NSError>,
        ) {
            for ch in unsafe { service.characteristics() }
                .iter()
                .flat_map(|c| c.to_vec())
            {
                let id = unsafe { ch.UUID().UUIDString() }.to_string();
                if id.eq_ignore_ascii_case(NOTIFY) {
                    unsafe { peripheral.setNotifyValue_forCharacteristic(true, &ch) };
                } else if id.eq_ignore_ascii_case(WRITE) {
                    *self.ivars().write.borrow_mut() = Some(ch);
                }
            }
            if self.ivars().write.borrow().is_some() {
                self.send(BleEvent::Connected);
            }
        }

        #[unsafe(method(peripheral:didUpdateValueForCharacteristic:error:))]
        fn did_update_value(
            &self,
            _peripheral: &CBPeripheral,
            ch: &CBCharacteristic,
            _error: Option<&NSError>,
        ) {
            if let Some(data) = unsafe { ch.value() } {
                self.send(BleEvent::Data(data.to_vec()));
            }
        }
    }
);

impl Ble {
    fn new(ivars: Ivars) -> Retained<Self> {
        let this = Self::alloc().set_ivars(ivars);
        unsafe { msg_send![super(this), init] }
    }

    fn send(&self, e: BleEvent) {
        let _ = self.ivars().events.send(e);
    }

    /// Our adapter's UUID, once one has been found.
    fn remembered(&self) -> Option<String> {
        std::fs::read_to_string(&self.ivars().remember)
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    }

    /// The remembered adapter if CoreBluetooth still knows it, otherwise a scan for the service.
    fn find(&self, central: &CBCentralManager) {
        // Bound first: the borrow must end before `connect` borrows mutably.
        let restored = self.ivars().peripheral.borrow().clone();
        if let Some(p) = restored {
            self.connect(central, &p);
            return;
        }
        let remembered = self
            .remembered()
            .and_then(|s| NSUUID::from_string(&NSString::from_str(&s)));
        if let Some(id) = remembered {
            let known = unsafe {
                central.retrievePeripheralsWithIdentifiers(&NSArray::from_retained_slice(&[id]))
            };
            if let Some(p) = known.firstObject() {
                self.send(BleEvent::Status("connecting to remembered adapter".into()));
                self.connect(central, &p);
                return;
            }
        }
        self.send(BleEvent::Status("scanning".into()));
        unsafe { central.scanForPeripheralsWithServices_options(Some(&uuids(&[SERVICE])), None) };
    }

    fn connect(&self, central: &CBCentralManager, peripheral: &CBPeripheral) {
        *self.ivars().peripheral.borrow_mut() = Some(peripheral.retain());
        unsafe { central.connectPeripheral_options(peripheral, None) };
    }

    fn write(&self, bytes: &[u8]) {
        let p = self.ivars().peripheral.borrow().clone();
        let ch = self.ivars().write.borrow().clone();
        if let (Some(p), Some(ch)) = (p, ch) {
            let data = NSData::with_bytes(bytes);
            unsafe {
                p.writeValue_forCharacteristic_type(
                    &data,
                    &ch,
                    CBCharacteristicWriteType::WithResponse,
                )
            };
        }
    }
}

fn uuids(ids: &[&str]) -> Retained<NSArray<CBUUID>> {
    let list: Vec<Retained<CBUUID>> = ids
        .iter()
        .map(|s| unsafe { CBUUID::UUIDWithString(&NSString::from_str(s)) })
        .collect();
    NSArray::from_retained_slice(&list)
}

/// The delegate lives on `queue`; every call into it is dispatched there.
struct OnQueue(Retained<Ble>);
// SAFETY: the wrapped object is only touched inside closures run on its own serial queue.
unsafe impl Send for OnQueue {}

/// Handle the logger uses to write to the adapter.
pub struct BleHandle {
    queue: DispatchRetained<DispatchQueue>,
    ble: Retained<Ble>,
}

// SAFETY: `ble` is only used through `queue` (see `OnQueue`).
unsafe impl Send for BleHandle {}

impl BleHandle {
    pub fn write(&self, bytes: Vec<u8>) {
        let target = OnQueue(self.ble.clone());
        self.queue.exec_async(move || {
            let target = target;
            target.0.write(&bytes);
        });
    }
}

/// Creates the central. On iOS it carries a restoration identifier, so iOS relaunches the app for the adapter.
pub fn start(events: Sender<BleEvent>, data_dir: PathBuf) -> BleHandle {
    let queue = DispatchQueue::new("dev.carinsight.ble", None);
    let ble = Ble::new(Ivars {
        events,
        remember: data_dir.join("adapter-id.txt"),
        central: RefCell::new(None),
        peripheral: RefCell::new(None),
        write: RefCell::new(None),
    });
    #[cfg(target_os = "ios")]
    let options: Option<Retained<NSDictionary<NSString, AnyObject>>> = {
        let key = unsafe { objc2_core_bluetooth::CBCentralManagerOptionRestoreIdentifierKey };
        let value = NSString::from_str(RESTORE_ID);
        Some(NSDictionary::from_slices(&[key], &[value.as_ref()]))
    };
    #[cfg(not(target_os = "ios"))]
    let options: Option<Retained<NSDictionary<NSString, AnyObject>>> = None;
    let central = unsafe {
        CBCentralManager::initWithDelegate_queue_options(
            CBCentralManager::alloc(),
            Some(ProtocolObject::from_ref(&*ble)),
            Some(&queue),
            options.as_deref(),
        )
    };
    *ble.ivars().central.borrow_mut() = Some(central);
    BleHandle { queue, ble }
}
